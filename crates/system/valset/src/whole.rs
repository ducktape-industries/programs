//! What everybody asks of the validators role in one question each: the computers, who votes for them, the
//! votes and what the network runs by.
use std::collections::BTreeSet;

use ::program::{Error, QueryCtx};
use valset_contract::{
    Computer, Later, Motion, NextBlockTime, NextLimits, Open, PageRequest, PageResponse, PageRows,
    PassedVote, Request, Role, Settings, VoteStands, Voter, WhichComputers, WhichVotes,
};

use crate::asked::ASKED;
use crate::passed::{self, IN_ORDER, PASSED};
use crate::rules::{self, DECIDED, HALOLESS, MEMBERS, Moving, RUNS, Stood, VOTES};
use crate::schedule::{self, Schedule};
use crate::stands::{Stands, can_pass, stands};
use crate::voters::seats;
use crate::{Limits, links, seating};

pub(crate) fn computers(
    ctx: &QueryCtx,
    of: &WhichComputers,
    page: &PageRequest,
) -> Result<PageRows<Open<Computer>>, Error> {
    let stood = rules::stood(ctx)?;
    let keys: BTreeSet<Vec<u8>> = match of {
        WhichComputers::All => {
            let members = rules::memberships(ctx)?
                .into_iter()
                .map(|member| member.key);
            let signers = stood.iter().flat_map(|stood| stood.validators.clone());
            members.chain(signers).collect()
        }
        WhichComputers::Validators => rules::validators(ctx)?.into_iter().collect(),
        WhichComputers::Epoch => rules::epoch_validators(ctx)?.into_iter().collect(),
        WhichComputers::These(keys) => keys.iter().cloned().collect(),
    };
    let listing = page.listing(ctx, PageRequest::scope_of(&("computers", of)))?;
    let page = listing.reply(keys.into_iter().map(|key| (key.clone(), key)));
    let found = page.try_map(|key| computer(ctx, stood.as_ref(), key))?;
    let found = found.filter_map(|computer| computer);
    Ok(found.map(|computer| Open::of(&computer)).into())
}

/// None for a key that is no member's and signs nothing.
fn computer(
    ctx: &QueryCtx,
    stood: Option<&Stood>,
    key: Vec<u8>,
) -> Result<Option<Computer>, Error> {
    let member = MEMBERS.get(ctx, &key)?;
    let role = member.as_ref().map(|member| member.role);
    let signs = match stood {
        Some(stood) => stood.validators.contains(&key),
        None => role == Some(Role::Validator),
    };
    let is_none = role.is_none() && !signs;
    if is_none {
        return Ok(None);
    }
    let is_met_by_its_key = HALOLESS.has(ctx, &key);
    let halo = member.as_ref().filter(|_| !is_met_by_its_key);
    Ok(Some(Computer {
        role,
        signs,
        halo: halo.map_or(String::new(), |member| member.halo.clone()),
        address: member.and_then(|member| member.address),
        speaks: rules::speaks(ctx, &key)?,
        runs: RUNS.get(ctx, &key)?,
        seating: seating::seating(ctx, &key)?.map(|seating| Open::of(&seating)),
        key,
    }))
}

pub(crate) fn voters(ctx: &QueryCtx) -> Result<Vec<Open<Voter>>, Error> {
    let keys = rules::validators(ctx)?;
    let seats = seats(ctx, &keys)?;
    let voters = keys.into_iter().zip(seats).map(|(key, seat)| {
        Open::of(&Voter {
            key,
            computer: seat.as_ref().map(|seat| seat.holder),
            votes: seat.and_then(|seat| seat.voter),
        })
    });
    Ok(voters.collect())
}

/// What each vote is judged by.
struct Now {
    validators: Vec<Vec<u8>>,
    schedule: Schedule,
}

/// How a vote stands that can still pass.
#[derive(Default)]
struct StillOpen {
    voters: Vec<Vec<u8>>,
    from: Option<u64>,
    asked: Option<Request>,
}

pub(crate) fn votes(
    ctx: &QueryCtx,
    of: &WhichVotes,
    page: &PageRequest,
) -> Result<(u64, PageResponse<Open<VoteStands>>), Error> {
    let now = Now {
        validators: rules::validators(ctx)?,
        schedule: Schedule::read(ctx)?,
    };
    let listing = || page.listing(ctx, PageRequest::scope_of(&("votes", of)));
    let found = match of {
        WhichVotes::Open => listing()?
            .each([(0u8, Only::Voted), (1, Only::Asked)], |_, only, page| {
                open_votes(ctx, &now, only, page)
            })?,
        WhichVotes::Passed => IN_ORDER.range(ctx, page)?.try_map(|(_, id)| {
            let motion = PASSED.get(ctx, &id)?.map(|kept| kept.motion);
            vote(ctx, &now, id, motion)
        })?,
        WhichVotes::These(ids) => listing()?.slice(ids)?.try_map(|id| {
            let motion = match links::open(ctx, &id)? {
                Some(motion) => Some(Open::of(&motion)),
                None => PASSED.get(ctx, &id)?.map(|kept| kept.motion),
            };
            vote(ctx, &now, id, motion)
        })?,
    };
    let needed = rules::quorum(now.validators.len()) as u64;
    let found = found.filter_map(|vote| vote);
    Ok((needed, found.map(|vote| Open::of(&vote))))
}

/// The open votes stand in two tables, and one that has a vote is told from the first.
enum Only {
    Voted,
    Asked,
}

fn open_votes(
    ctx: &QueryCtx,
    now: &Now,
    only: Only,
    page: &PageRequest,
) -> Result<PageResponse<Option<VoteStands>>, Error> {
    let motions = match only {
        Only::Voted => {
            let motion = |record: &[u8], _, _| Some(Some(Open::carried(record.to_vec())));
            rules::waiting(ctx, page, motion)?.1
        }
        Only::Asked => ASKED.range(ctx, page)?.map(|(_, asked)| {
            let has_a_vote = VOTES.has(ctx, &asked.motion.bytes().to_vec());
            Some(asked.motion).filter(|_| !has_a_vote)
        }),
    };
    motions.try_map(|motion: Option<Open<Motion>>| match motion {
        Some(motion) => {
            let id = ctx.sha256(motion.bytes()).to_vec();
            vote(ctx, now, id, Some(motion))
        }
        None => Ok(None),
    })
}

/// None for one that neither passed nor can pass.
fn vote(
    ctx: &QueryCtx,
    now: &Now,
    id: Vec<u8>,
    motion: Option<Open<Motion>>,
) -> Result<Option<VoteStands>, Error> {
    let passed = came(ctx, &id)?;
    let open = match motion.as_ref() {
        Some(motion) => still_open(ctx, now, &id, motion)?,
        None => None,
    };
    if passed.is_none() && open.is_none() {
        return Ok(None);
    }
    let StillOpen {
        voters,
        from,
        asked,
    } = open.unwrap_or_default();
    Ok(Some(VoteStands {
        id,
        motion,
        voters,
        from,
        asked,
        passed,
    }))
}

fn still_open(
    ctx: &QueryCtx,
    now: &Now,
    id: &Vec<u8>,
    motion: &Open<Motion>,
) -> Result<Option<StillOpen>, Error> {
    let record = motion.bytes().to_vec();
    let Some(motion) = motion.read() else {
        return Ok(None);
    };
    let cast = VOTES.get(ctx, &record)?;
    let asked = ASKED.get(ctx, id)?;
    let is_open = match (&cast, &asked) {
        (Some(_), _) => can_pass(ctx, &now.schedule, &motion).is_ok(),
        (None, Some(_)) => !matches!(stands(ctx, &motion)?, Stands::Over(_)),
        (None, None) => false,
    };
    if !is_open {
        return Ok(None);
    }
    let cast = cast.unwrap_or_default();
    let (voters, from) = rules::still_counted(ctx, &now.validators, &record, cast)?;
    let asked = asked.map(|asked| Request {
        by: asked.by,
        note: asked.note,
        waits_on: asked.waits_on,
        declined: asked.declined,
    });
    Ok(Some(StillOpen {
        voters,
        from,
        asked,
    }))
}

fn came(ctx: &QueryCtx, id: &Vec<u8>) -> Result<Option<PassedVote>, Error> {
    if let Some(passed) = passed::passed(ctx, id)? {
        return Ok(Some(PassedVote {
            asked_by: passed.asked_by,
            at: Some(passed.at),
            decision: passed.decision,
            answered: passed.answered,
            left_out: passed.left_out,
        }));
    }
    Ok(DECIDED.get(ctx, id)?.map(|decision| PassedVote {
        asked_by: None,
        at: None,
        answered: decision.height,
        decision,
        left_out: Vec::new(),
    }))
}

pub(crate) fn limits(ctx: &QueryCtx) -> Result<(Option<Limits>, Option<NextLimits>), Error> {
    let Moving { now, next } = rules::spending(ctx)?;
    Ok((now, next.map(|(limits, from)| NextLimits { limits, from })))
}

pub(crate) fn block_time(ctx: &QueryCtx) -> Result<(Option<u64>, Option<NextBlockTime>), Error> {
    let Moving { now, next } = rules::block_time(ctx)?;
    let next = next.and_then(|(millis, from)| Some((millis?, from)));
    Ok((
        now,
        next.map(|(millis, from)| NextBlockTime { millis, from }),
    ))
}

pub(crate) fn settings(ctx: &QueryCtx, at_height: Option<u64>) -> Result<Settings, Error> {
    let height = at_height.unwrap_or(ctx.env().height);
    let protocol = schedule::in_force(ctx, height)?;
    let core = match protocol {
        Some(protocol) => crate::protocol::CORES.get(ctx, &protocol.version)?,
        None => None,
    };
    let (limits, next_limits) = limits(ctx)?;
    let (block_time, next_block_time) = block_time(ctx)?;
    let turns = crate::protocol::TURNS.get(ctx)?;
    Ok(Settings {
        queries: rules::query_policy(ctx)?,
        limits,
        next_limits,
        block_time,
        next_block_time,
        start: crate::protocol::START.get(ctx)?,
        web: crate::web::WEB.get(ctx)?,
        protocol,
        core,
        turns: turns.map(|turns| Open::of(&turns)),
        decisions: Some(schedule::decisions(ctx)?),
        ended: Later(crate::ended::ended(ctx)?.map(|ended| Open::of(&ended))),
    })
}
