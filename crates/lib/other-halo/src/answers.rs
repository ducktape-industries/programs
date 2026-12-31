//! What the program answers whoever asks the role, and a halo.
use std::collections::BTreeMap;
use std::ops::Bound;

use abi::BlobId;
use abi::carrier::halo::{Answer, Held, Listed, Read};
use abi::open::Later;
use halo_role::{
    ApprovedCommand, Call, Computer, Lane, Lent, MAX_PAGE, Node, Open, Permitted, PlacementId,
    Reply, Share, Which, Working,
};
use program::{Error, QueryCtx, Range, invalid, unexpected_reply};

use crate::Query;
use crate::rows::{
    COMPUTERS, FOUND_THROUGH, GRANTS, LANES, MEETS, OWNED, PROGRAMS, SLOTS, WORKS_AT, stands,
};

type Page<T, After> = (Vec<T>, Option<After>);

pub(crate) fn whoever_asks(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Lane { name } => Reply::Lane(LANES.get(ctx, &name)?),
        Query::Node { key } => Reply::Node(COMPUTERS.get(ctx, &key)?.map(|listed| Node {
            key,
            owner: listed.owner,
            asks: listed.asks,
            since: listed.since,
        })),
        Query::Coordinators => Reply::Coordinators(MEETS.get(ctx)?.unwrap_or_default()),
        Query::OpensByLink => Reply::OpensByLink(FOUND_THROUGH.get(ctx)?.unwrap_or_default()),
        Query::Commands { node, after, limit } => {
            let (commands, next) = commands(ctx, &node, after, limit)?;
            Reply::Commands {
                height: ctx.env().height,
                commands,
                next,
            }
        }
        Query::Slots {
            program,
            node: Some(node),
            taking,
            ..
        } => Reply::Slots {
            slots: slots(ctx, &program, vec![node], taking)?,
            next: None,
        },
        Query::Slots {
            program,
            node: None,
            taking,
            after,
            limit,
        } => {
            let of = WORKS_AT.prefix_of(&program);
            let from = after.map(|key| WORKS_AT.key(&(program.clone(), key)));
            let at = WORKS_AT.scan(ctx, page_of(of, from, limit))?;
            let (computers, next) = cut(at.into_iter().map(|(_, key)| key), limit);
            Reply::Slots {
                slots: slots(ctx, &program, computers, taking)?,
                next,
            }
        }
        Query::Permits { programs, node } => {
            no_more_than_a_page(programs.len())?;
            Reply::Permits(permits(ctx, programs, node)?)
        }
        Query::Computers {
            which,
            after,
            limit,
        } => {
            let (computers, next) = computers(ctx, which, after, limit)?;
            Reply::Computers { computers, next }
        }
    })
}

pub(crate) fn a_halo(ctx: &QueryCtx, read: Read) -> Result<Answer, Error> {
    Ok(match read {
        Read::Lanes => {
            let lanes = LANES.all(ctx)?.into_iter().map(|(_, lane)| lane);
            let mut lanes: Vec<Lane> = lanes.collect();
            lanes.sort_by_key(|lane| lane.id);
            Answer::Lanes(lanes)
        }
        Read::Node { key } => Answer::Node(COMPUTERS.get(ctx, &key)?.map(|listed| Listed {
            owner: listed.owner,
            asks: listed.asks,
        })),
        Read::Coordinators => Answer::Coordinators(MEETS.get(ctx)?.unwrap_or_default()),
        Read::Held { node, after, limit } => {
            let (slots, next) = held(ctx, node, after, limit)?;
            Answer::Held { slots, next }
        }
        Read::Runs { key } => {
            Answer::Runs(COMPUTERS.get(ctx, &key)?.and_then(|listed| listed.runs))
        }
        other => return Err(program::carrier_unasked(&other)),
    })
}

fn size(limit: Option<u32>) -> usize {
    limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE) as usize
}

/// One row more than a page holds, which says whether another follows.
fn page_of(of: Range, after: Option<Vec<u8>>, limit: Option<u32>) -> Range {
    let of = of.limit(size(limit) as u64 + 1);
    match after {
        Some(after) => of.after(after),
        None => of,
    }
}

fn cut<T: Clone>(rows: impl Iterator<Item = T>, limit: Option<u32>) -> Page<T, T> {
    let mut rows: Vec<T> = rows.collect();
    let goes_on = rows.len() > size(limit);
    rows.truncate(size(limit));
    let next = rows.last().filter(|_| goes_on).cloned();
    (rows, next)
}

fn no_more_than_a_page(named: usize) -> Result<(), Error> {
    match named > MAX_PAGE as usize {
        true => Err(invalid(format!(
            "one query answers of {MAX_PAGE} at most, not {named}"
        ))),
        false => Ok(()),
    }
}

fn held(
    ctx: &QueryCtx,
    node: Vec<u8>,
    after: Option<PlacementId>,
    limit: Option<u32>,
) -> Result<Page<Held, PlacementId>, Error> {
    let from = after.map(|id| SLOTS.key(&(node.clone(), id)));
    let rows = SLOTS.scan(ctx, page_of(SLOTS.prefix_of(&node), from, limit))?;
    let (slots, next) = cut(rows.into_iter().map(|(_, slot)| slot), limit);
    let mut held = Vec::with_capacity(slots.len());
    for slot in slots {
        let grants = GRANTS.get(ctx, &slot.program)?.unwrap_or_default();
        held.push(Held {
            id: slot.id,
            slot: Open::of(&slot),
            grants: Open::of(&grants),
        });
    }
    Ok((held, next.map(|slot| slot.id)))
}

type Named = (String, String);

fn commands(
    ctx: &QueryCtx,
    node: &Vec<u8>,
    after: Option<Named>,
    limit: Option<u32>,
) -> Result<Page<Open<ApprovedCommand>, Named>, Error> {
    let apps = COMPUTERS.get(ctx, node)?.map(|listed| listed.apps);
    let mut commands = BTreeMap::new();
    for (program, app) in apps.unwrap_or_default() {
        for (name, approval) in app.commands {
            commands.insert((program.clone(), name), approval);
        }
    }
    let from = after.map_or(Bound::Unbounded, Bound::Excluded);
    let rest = commands.range((from, Bound::Unbounded));
    let approved = rest.map(|((program, name), approval)| ApprovedCommand {
        program: program.clone(),
        name: name.clone(),
        command: approval.command.clone(),
        by: approval.by,
        at: approval.at,
        reaches: Later(None),
    });
    let (page, next) = cut(approved, limit);
    let next = next.map(|last| (last.program, last.name));
    Ok((page.iter().map(Open::of).collect(), next))
}

pub(crate) fn live_code(ctx: &QueryCtx, program: &str) -> Result<Option<BlobId>, Error> {
    let programs = ctx.env().role(abi::role::PROGRAMS)?.clone();
    let asked = programs_role::Query::Program(program.to_owned());
    match ctx.query(programs.clone(), &asked)? {
        programs_role::Reply::Program { entry, .. } => Ok(entry.map(|entry| entry.code)),
        other => Err(unexpected_reply(&programs, "Program", &other)),
    }
}

/// Those of `computers` that run `program` now and take the call.
fn slots(
    ctx: &QueryCtx,
    program: &str,
    computers: Vec<Vec<u8>>,
    taking: Option<Call>,
) -> Result<Vec<Open<Working>>, Error> {
    let Some(code) = live_code(ctx, program)? else {
        return Ok(Vec::new());
    };
    let mut slots = Vec::new();
    for key in computers {
        let stands = stands(ctx, &key)?;
        let Some((work, grants)) = stands.runs(program) else {
            continue;
        };
        let terms = work.terms(&key);
        let is_unable = work.cannot.as_ref() == Some(&code);
        let takes = taking
            .as_ref()
            .is_none_or(|call| terms.takes(&call.labels, call.caller));
        if takes & !is_unable {
            let slot = work.slot(&key, program);
            let placement = slot.placed(code, grants.to_vec());
            slots.push(Open::of(&Working { placement, terms }));
        }
    }
    Ok(slots)
}

/// What the vote lets each of `programs` do, with what each does on `node`.
fn permits(
    ctx: &QueryCtx,
    programs: Vec<String>,
    node: Option<Vec<u8>>,
) -> Result<Vec<Option<Open<Permitted>>>, Error> {
    let there = match node {
        Some(node) => COMPUTERS.get(ctx, &node)?,
        None => None,
    };
    let mut each = Vec::with_capacity(programs.len());
    for program in programs {
        let permits = PROGRAMS.get(ctx, &program)?;
        each.push(permits.map(|permits| {
            let there = there.as_ref();
            let does = there.map(|there| there.named_by_a_place(&program, &permits));
            Open::of(&Permitted {
                grants: permits.grants,
                optional: permits.optional,
                does: does.unwrap_or_default(),
                placed: there.is_some_and(|there| there.work(&program).is_some()),
                given: Later(None),
            })
        }));
    }
    Ok(each)
}

fn computers(
    ctx: &QueryCtx,
    which: Which,
    after: Option<Vec<u8>>,
    limit: Option<u32>,
) -> Result<Page<Open<Computer>, Vec<u8>>, Error> {
    let keys = match which {
        Which::Keys(mut keys) => {
            no_more_than_a_page(keys.len())?;
            keys.sort();
            keys.dedup();
            keys.retain(|key| after.as_ref().is_none_or(|after| key > after));
            keys
        }
        Which::Of(owner) => {
            let from = after.map(|key| OWNED.key(&(owner, key)));
            let owned = OWNED.scan(ctx, page_of(OWNED.prefix_of(&owner), from, limit))?;
            owned.into_iter().map(|(_, key)| key).collect()
        }
        Which::All => {
            let from = after.map(|key| COMPUTERS.key(&key));
            let every = page_of(Range::prefix(COMPUTERS.prefix()), from, limit);
            let every = COMPUTERS.scan(ctx, every)?;
            every.into_iter().map(|(key, _)| key).collect()
        }
    };
    let (keys, next) = cut(keys.into_iter(), limit);
    let mut computers = Vec::with_capacity(keys.len());
    for key in keys {
        let Some(listed) = COMPUTERS.get(ctx, &key)? else {
            continue;
        };
        computers.push(Open::of(&Computer {
            key,
            owner: listed.owner,
            since: listed.since,
            beside: None,
            runs: listed.runs,
            lent: Open::of(&Lent {
                share: Open::of(&Share::default()),
                most: None,
                anyone: Later(false),
            }),
        }));
    }
    Ok((computers, next))
}
