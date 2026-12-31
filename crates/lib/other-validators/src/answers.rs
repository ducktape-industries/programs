//! What the council answers: the kernel and the nodes, which run the network by it, and whoever asks the
//! role.
use std::cmp::Reverse;
use std::collections::BTreeMap;

use abi::carrier::valset as node;
use abi::kernel::validators::{self as kernel, BLOCK_TIME_MS, LIMITS};
use program::{Error, QueryCtx};
use validators_role::protocol::{Activation, START};
use validators_role::web::WEB;
use validators_role::{
    Computer, Later, Member, NextBlockTime, NextLimits, Open, PageRequest, PageResponse, PageRows,
    Query, Reply, Request, Role, Seating, Settings, VoteStands, Voter, Waiting, WhichComputers,
    WhichVotes,
};

use crate::motions::{self, VOTES, Vote};
use crate::seats::{self, MEMBERS, come, council, runs_by, signers};

fn members(ctx: &QueryCtx) -> Result<Vec<Member>, Error> {
    let members = MEMBERS.all(ctx)?.into_iter();
    let members = members.map(|(key, member)| Member {
        key,
        address: member.address,
        halo: member.halo,
    });
    Ok(members.collect())
}

/// The kernel seats an epoch by what it reads as the one before closes, so it is told what comes.
pub fn the_kernel(ctx: &QueryCtx, read: kernel::Read) -> Result<kernel::Reply, Error> {
    Ok(match read {
        kernel::Read::Validators => kernel::Reply::Validators(come(ctx)?),
        kernel::Read::Members => kernel::Reply::Members(members(ctx)?),
        kernel::Read::Settings => {
            let runs_by = runs_by(ctx)?;
            let limits = (LIMITS.to_owned(), abi::encode(runs_by.limits.then()));
            let block_time = runs_by.block_time.then().map(|millis| {
                let millis = abi::encode(&millis);
                (BLOCK_TIME_MS.to_owned(), millis)
            });
            let told: BTreeMap<_, _> = block_time.into_iter().chain([limits]).collect();
            kernel::Reply::Settings(told)
        }
        other => {
            let read = abi::kernel::Read::Validators(other);
            return Err(program::kernel_unasked(&read));
        }
    })
}

pub fn a_node(ctx: &QueryCtx, read: node::Read) -> Result<node::Answer, Error> {
    Ok(match read {
        node::Read::Members => node::Answer::Members(members(ctx)?),
        node::Read::Validators => node::Answer::Validators(council(ctx)?),
        node::Read::QueryPolicy => node::Answer::QueryPolicy(runs_by(ctx)?.queries),
        node::Read::HaloCleared => {
            let mut members = members(ctx)?;
            members.retain(|member| member.halo.is_empty());
            node::Answer::HaloCleared(members.into_iter().map(|member| member.key).collect())
        }
        node::Read::Speaking => {
            let speaking = MEMBERS.all(ctx)?.into_iter();
            let speaking = speaking.map(|(key, member)| (key, member.speaks));
            node::Answer::Speaking(speaking.filter(|(_, speaks)| !speaks.is_empty()).collect())
        }
        node::Read::Runs { key } => {
            let member = MEMBERS.get(ctx, &key)?;
            node::Answer::Runs(member.and_then(|member| member.runs))
        }
        other => {
            let read = abi::carrier::Read::Valset(other);
            return Err(program::carrier_unasked(&read));
        }
    })
}

pub fn whoever_asks(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Computers { of, page } => Reply::Computers(computers(ctx, of, &page)?),
        Query::Voters => {
            let mut voters = Vec::new();
            for key in council(ctx)? {
                let computer = motions::account_of(ctx, &key)?;
                voters.push(Open::of(&Voter {
                    key,
                    computer,
                    votes: computer,
                }));
            }
            Reply::Voters(voters)
        }
        Query::Votes { of, page } => {
            let listing = page.listing(ctx, PageRequest::scope_of(&of))?;
            let page = listing.slice(&votes(ctx, &of)?)?;
            Reply::Votes {
                needed: motions::needed(ctx)? as u64,
                page: page.try_map(|vote| Ok(Open::of(&stands(ctx, vote)?)))?,
            }
        }
        Query::Settings { at_height } => Reply::Settings(Open::of(&settings(ctx, at_height)?)),
        Query::Decisions => Reply::Decisions(0),
        Query::Core { .. } => Reply::Core(None),
        Query::Turns => Reply::Turns(None),
        Query::ProtocolAt { height } => Reply::ProtocolAt(protocol(ctx, height)?),
        Query::Decision { motion } => {
            let vote = VOTES.get(ctx, &motions::id_of(ctx, &motion))?;
            let came = vote.and_then(|vote| vote.came);
            Reply::Decision(came.map(|(_, came)| came.decision))
        }
        Query::Waiting { page } => {
            let mut votes = votes(ctx, &WhichVotes::Open)?;
            votes.retain(|vote| !vote.voters.is_empty());
            let listing = page.listing(ctx, PageRequest::scope_of(&"waiting"))?;
            Reply::Waiting {
                needed: motions::needed(ctx)? as u64,
                page: listing.slice(&votes)?.map(|vote| {
                    Open::of(&Waiting {
                        motion: Open::of(&vote.motion),
                        voters: vote.voters,
                        from: Later(None),
                    })
                }),
            }
        }
    })
}

fn computers(
    ctx: &QueryCtx,
    of: WhichComputers,
    page: &PageRequest,
) -> Result<PageRows<Open<Computer>>, Error> {
    let signers = signers(ctx)?;
    let council = council(ctx)?;
    let listing = page.listing(ctx, PageRequest::scope_of(&of))?;
    let is_known = |key: &Vec<u8>| signers.contains(key) || MEMBERS.has(ctx, key);
    let mut keys: Vec<Vec<u8>> = match of {
        WhichComputers::All => {
            let members = MEMBERS.all(ctx)?.into_iter().map(|(key, _)| key);
            members.chain(signers.iter().cloned()).collect()
        }
        WhichComputers::Validators => council.clone(),
        WhichComputers::Epoch => signers.clone(),
        WhichComputers::These(keys) => keys.into_iter().filter(is_known).collect(),
    };
    keys.sort();
    keys.dedup();
    let page: PageResponse<Vec<u8>> = listing.reply(keys.into_iter().map(|key| (key.clone(), key)));
    let page = page.try_map(|key| {
        let member = MEMBERS.get(ctx, &key)?;
        let role = member.as_ref().map(|_| match council.contains(&key) {
            true => Role::Validator,
            false => Role::Resident,
        });
        let member = member.unwrap_or_default();
        let runs = member.runs.as_ref().and_then(Open::read);
        let seating = (role == Some(Role::Resident)).then(|| Seating {
            refused: seats::seated(ctx, &key)
                .err()
                .map(|refused| refused.message),
            caught_up: runs.and_then(|runs| runs.caught_up.0),
            awaited: None,
        });
        Ok(Open::of(&Computer {
            signs: signers.contains(&key),
            key,
            role,
            address: member.address,
            halo: member.halo,
            speaks: member.speaks,
            runs: member.runs,
            seating: seating.as_ref().map(Open::of),
        }))
    });
    Ok(page?.into())
}

fn votes(ctx: &QueryCtx, of: &WhichVotes) -> Result<Vec<Vote>, Error> {
    let votes = VOTES.all(ctx)?.into_iter();
    Ok(match of {
        WhichVotes::Open => votes.map(|(_, vote)| vote).filter(Vote::is_open).collect(),
        WhichVotes::Passed => {
            let mut passed: Vec<Vote> = votes.map(|(_, vote)| vote).collect();
            passed.retain(|vote| vote.came.is_some());
            passed.sort_by_key(|vote| Reverse(vote.came.as_ref().map(|(turn, _)| *turn)));
            passed
        }
        WhichVotes::These(ids) => {
            let these = votes.filter(|(id, _)| ids.contains(id));
            these.map(|(_, vote)| vote).collect()
        }
    })
}

fn stands(ctx: &QueryCtx, vote: Vote) -> Result<VoteStands, Error> {
    let waits_on = match vote.asked {
        Some(_) => motions::waits_on(ctx, &vote)?,
        None => Vec::new(),
    };
    let council = council(ctx)?;
    let voters = vote.voters.into_iter();
    Ok(VoteStands {
        id: motions::id_of(ctx, &vote.motion),
        motion: Some(Open::of(&vote.motion)),
        voters: voters.filter(|voter| council.contains(voter)).collect(),
        from: None,
        asked: vote.asked.map(|asked| Request {
            by: asked.by,
            note: asked.note,
            waits_on,
            declined: asked.declined,
        }),
        passed: vote.came.map(|(_, came)| came),
    })
}

fn protocol(ctx: &QueryCtx, height: u64) -> Result<Option<Activation>, Error> {
    let first = START.get(ctx)?.and_then(|start| start.first());
    Ok(first.filter(|first| first.from <= height))
}

fn settings(ctx: &QueryCtx, at_height: Option<u64>) -> Result<Settings, Error> {
    let now = ctx.env().height;
    let runs_by = runs_by(ctx)?;
    let next_limits = runs_by.limits.coming(now);
    let next_block_time = runs_by.block_time.coming(now);
    Ok(Settings {
        queries: runs_by.queries,
        limits: *runs_by.limits.at(now),
        next_limits: next_limits.map(|(from, limits)| NextLimits {
            limits: *limits,
            from: *from,
        }),
        block_time: *runs_by.block_time.at(now),
        next_block_time: next_block_time.and_then(|(from, millis)| {
            let from = *from;
            millis.map(|millis| NextBlockTime { millis, from })
        }),
        start: START.get(ctx)?,
        web: WEB.get(ctx)?,
        protocol: protocol(ctx, at_height.unwrap_or(now))?,
        core: None,
        turns: None,
        decisions: None,
        ended: Later(None),
    })
}
