//! The rules: a frame kept under the account it acted as, its counts by program (under the first id
//! it had, read as the one it runs under now) and by the hour of each day, and the pages read back.
//! Every frame, and every frame by signing key, is the node's to list.
use std::collections::{BTreeMap, BTreeSet};

use ::program::abi::open::Open;
use ::program::abi::role;
use ::program::{
    AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, corrupt, hook, unexpected_reply,
    wrong_state,
};
use store::{Indexed, Item, Map, Name, PageRequest, PageResponse, Renamed, Set};

use crate::{Day, Frame, Sent, Used};

pub(crate) const ACTED: Map<(AccountNumber, u64, u32), Frame> =
    Map::packed("a/", "acted/").brought_by("frames in packs");
pub(crate) const USED: Map<(AccountNumber, ProgramId), u64> = Map::new("u/");
pub(crate) const SENT_TO: Set<(AccountNumber, ProgramId, u64, u32)> =
    Set::packed("to/", "sent-to/");
pub(crate) const NOTED: Indexed = Indexed::new("sent-to-noted");
pub(crate) const LISTED: Item<()> = Item::new("sent-to-listed");
pub(crate) const NAMES: Renamed = Renamed::new("program-name/");
pub(crate) const DAYS: Map<(AccountNumber, u64), Day> = Map::new("d/");
pub(crate) const COUNTED_FROM: Item<u64> = Item::new("counted-from");
pub(crate) const COUNTED: Item<Option<Vec<u8>>> = Item::new("counted");

const HOUR: u64 = 3_600_000;
const HOURS: u64 = 24;

fn newest_first(height: u64, position: u32) -> (u64, u32) {
    (u64::MAX - height, u32::MAX - position)
}

pub(crate) fn keep(ctx: &ExecCtx, record: hook::Record) -> Result<(), Error> {
    let Some(account) = record.account else {
        return Ok(());
    };
    let frame = Frame {
        height: record.height,
        position: record.position,
        time: ctx.env().time,
        signer: record.signer,
        target: record.target,
        applied: record.applied,
    };
    let (frame_height, time) = (frame.height, frame.time);
    let (height, position) = newest_first(frame.height, frame.position);
    ACTED.put(ctx, &(account, height, position), &frame);
    let first_id = NAMES.stored(ctx, &frame.target)?;
    SENT_TO.insert(ctx, &(account, first_id.clone(), height, position));
    count(ctx, (account, first_id), 1)?;
    let counted_from = match COUNTED_FROM.get(ctx)? {
        Some(height) => height,
        None => {
            COUNTED_FROM.put(ctx, &frame_height);
            frame_height
        }
    };
    let the_walk_counts_it = frame_height < counted_from;
    if the_walk_counts_it {
        return Ok(());
    }
    let (day, hour) = hour_of(time);
    let mut hours = [0; 24];
    hours[hour] = 1;
    add(ctx, account, day, &hours)
}

fn count(ctx: &ExecCtx, used: (AccountNumber, ProgramId), more: u64) -> Result<(), Error> {
    let frames = USED.get(ctx, &used)?.unwrap_or(0);
    USED.put(ctx, &used, &(frames + more));
    Ok(())
}

fn hour_of(time: u64) -> (u64, usize) {
    let hour = time / HOUR;
    (hour / HOURS, (hour % HOURS) as usize)
}

fn add(ctx: &ExecCtx, account: AccountNumber, day: u64, hours: &[u32; 24]) -> Result<(), Error> {
    let key = (account, u64::MAX - day);
    let mut kept = DAYS.get(ctx, &key)?.unwrap_or(Day {
        day,
        hours: [0; 24],
    });
    for (held, more) in kept.hours.iter_mut().zip(hours) {
        *held += more;
    }
    DAYS.put(ctx, &key, &kept);
    Ok(())
}

pub(crate) fn count_days_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let reached = COUNTED.get(ctx)?;
    let done = matches!(reached, Some(None));
    if done {
        return Ok(true);
    }
    let height = ctx.env().height;
    let counted_from = match COUNTED_FROM.get(ctx)? {
        Some(from) => from,
        None => {
            let next_block_on = height + 1;
            COUNTED_FROM.put(ctx, &next_block_on);
            next_block_on
        }
    };
    let this_block_may_bring_more = height < counted_from;
    if this_block_may_bring_more {
        return Ok(false);
    }
    let batch = ACTED.batch(ctx, reached.flatten().as_deref(), limit.max(1))?;
    let mut counted: BTreeMap<(AccountNumber, u64), [u32; 24]> = BTreeMap::new();
    let earlier = (batch.rows.iter()).filter(|(_, frame)| frame.height < counted_from);
    for ((account, ..), frame) in earlier {
        let (day, hour) = hour_of(frame.time);
        counted.entry((*account, day)).or_default()[hour] += 1;
    }
    for ((account, day), hours) in counted {
        add(ctx, account, day, &hours)?;
    }
    COUNTED.put(ctx, &batch.next);
    let done = batch.next.is_none();
    if done {
        COUNTED_FROM.remove(ctx);
    }
    Ok(done)
}

pub(crate) fn count_under_first_ids_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let is_first_page = after.is_none();
    if is_first_page {
        follow_every_rename(ctx)?;
    }
    let batch = USED.batch(ctx, after.as_deref(), limit)?;
    for ((account, program), frames) in batch.rows {
        let first_id = NAMES.stored(ctx, &program)?;
        let is_a_later_id = first_id != program;
        if is_a_later_id {
            USED.remove(ctx, &(account, program));
            count(ctx, (account, first_id), frames)?;
        }
    }
    Ok(batch.next)
}

fn follow_every_rename(ctx: &ExecCtx) -> Result<(), Error> {
    let env = ctx.env();
    let programs = env.role(role::PROGRAMS)?.clone();
    let asked = programs_contract::Query::Renames(env.height);
    let landed_in_order = match ctx.query(&programs, &asked)? {
        programs_contract::Reply::Renames(renames) => renames,
        other => return Err(unexpected_reply(&programs, "Renames", &other)),
    };
    let mut newest_before: BTreeMap<ProgramId, ProgramId> = BTreeMap::new();
    for (before, now) in landed_in_order {
        if let Some(earlier) = newest_before.insert(now, before.clone()) {
            NAMES.follow(ctx, &earlier, &before)?;
        }
    }
    for (now, before) in newest_before {
        NAMES.follow(ctx, &before, &now)?;
    }
    Ok(())
}

pub(crate) fn note_sent_to_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let mut first_ids = BTreeMap::new();
    let mut places = BTreeSet::new();
    let whole = NOTED.page(ctx, &ACTED, limit, |(account, height, position), frame| {
        let first_id = match first_ids.get(&frame.target) {
            Some(first_id) => ProgramId::clone(first_id),
            None => {
                let first_id = NAMES.stored(ctx, &frame.target)?;
                first_ids.insert(frame.target, first_id.clone());
                first_id
            }
        };
        places.insert((account, first_id, height, position));
        Ok(())
    })?;
    SENT_TO.insert_all(ctx, &places);
    Ok(whole)
}

pub(crate) fn list_under_first_ids_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let mut later_ids: BTreeMap<ProgramId, Vec<ProgramId>> = BTreeMap::new();
    for (id, name) in NAMES.names().all(ctx)? {
        if let Name::StoredAs(first_id) = name {
            later_ids.entry(first_id).or_default().push(id);
        }
    }
    let counts = USED.batch(ctx, after.as_deref(), limit)?;
    let mut done_through = after;
    let mut left = limit;
    for ((account, first_id), _) in counts.rows {
        for later_id in later_ids.get(&first_id).into_iter().flatten() {
            let under_it = SENT_TO.prefix_of(&(account, later_id.clone()));
            let places = SENT_TO.scan(ctx, under_it.limit(left))?;
            for place in &places {
                SENT_TO.remove(ctx, place);
            }
            left -= places.len() as u64;
            let under_the_first: Vec<_> = (places.into_iter())
                .map(|(account, _, height, position)| (account, first_id.clone(), height, position))
                .collect();
            SENT_TO.insert_all(ctx, &under_the_first);
            let more_may_be_under_it = left == 0;
            if more_may_be_under_it {
                return Ok(Some(done_through.unwrap_or_default()));
            }
        }
        done_through = Some(USED.key(&(account, first_id)));
    }
    if counts.next.is_none() {
        LISTED.put(ctx, &());
    }
    Ok(counts.next)
}

pub(crate) fn acted(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Frame>, Error> {
    Ok(ACTED.range_of(ctx, &account, page)?.map(|(_, frame)| frame))
}

pub(crate) fn sent(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Sent>>, Error> {
    Ok(acted(ctx, account, page)?.map(without_key))
}

pub(crate) fn sent_to(
    ctx: &QueryCtx,
    account: AccountNumber,
    program: &ProgramId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Sent>>, Error> {
    let some_are_not_listed_yet = LISTED.get(ctx)?.is_none();
    if some_are_not_listed_yet {
        return Err(wrong_state(
            "What each account sent each program before this version is still being listed, which \
             an upgrade does once: ask again in a while",
        ));
    }
    let first_id = NAMES.stored(ctx, program)?;
    let places = SENT_TO.range_of(ctx, &(account, first_id), page)?;
    places.try_map(|(account, _, height, position)| {
        let at = (account, height, position);
        let frame = ACTED.get(ctx, &at)?.ok_or_else(|| {
            let named = ACTED.key(&at);
            corrupt(
                ACTED.prefix(),
                &named,
                "a frame listed by program is not kept",
            )
        })?;
        Ok(without_key(frame))
    })
}

pub(crate) fn sent_at(
    ctx: &QueryCtx,
    account: AccountNumber,
    height: u64,
    position: u32,
) -> Result<Option<Open<Sent>>, Error> {
    let (height, position) = newest_first(height, position);
    Ok(ACTED
        .get(ctx, &(account, height, position))?
        .map(without_key))
}

fn without_key(frame: Frame) -> Open<Sent> {
    Open::of(&Sent {
        height: frame.height,
        position: frame.position,
        time: frame.time,
        program: frame.target,
        applied: frame.applied,
    })
}

pub(crate) fn days(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Day>>, Error> {
    let days = DAYS.range_of(ctx, &account, page)?;
    Ok(days.map(|(_, day)| Open::of(&day)))
}

pub(crate) fn used(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Used>, Error> {
    USED.range(ctx, page)?.try_map(|row| counted(ctx, row))
}

pub(crate) fn used_by(ctx: &QueryCtx, accounts: &[AccountNumber]) -> Result<Vec<Used>, Error> {
    let mut shown = Vec::new();
    for account in accounts {
        for row in USED.scan(ctx, USED.prefix_of(account))? {
            shown.push(counted(ctx, row)?);
        }
    }
    Ok(shown)
}

fn counted(
    ctx: &QueryCtx,
    ((account, program), frames): ((AccountNumber, ProgramId), u64),
) -> Result<Used, Error> {
    Ok(Used {
        account,
        program: NAMES.now(ctx, &program)?,
        frames,
    })
}
