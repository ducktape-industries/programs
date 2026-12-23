//! The rules: a frame kept under the account it acted as, its counts by program and by the hour of
//! each day, and the pages read back. Every frame, and every frame by signing key, is the node's to
//! list.
use std::collections::BTreeMap;

use ::program::abi::open::Open;
use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, code, hook};
use programs_contract::renames::ReadRenames as _;

use programs_contract::renames::Renames;
use store::{Item, Map, Mentions, PageRequest, PageResponse};

use crate::{Day, Frame, Used};

pub(crate) const ACTED: Map<(AccountNumber, u64, u32), Frame> = Map::new("a/");
pub(crate) const USED: Map<(AccountNumber, ProgramId), u64> = Map::new("u/");
pub(crate) const NAMING: Mentions<(AccountNumber, ProgramId)> = Mentions::new("n/", "named-walk");
pub(crate) const DAYS: Map<(AccountNumber, u64), Day> = Map::new("d/");
pub(crate) const COUNTED_FROM: Item<u64> = Item::new("counted-from");
pub(crate) const COUNTED: Item<Option<Vec<u8>>> = Item::new("counted");

const HOUR: u64 = 3_600_000;
const HOURS: u64 = 24;

fn newest_first(frame: &Frame) -> (u64, u32) {
    (u64::MAX - frame.height, u32::MAX - frame.position)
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
    let (height, position) = newest_first(&frame);
    ACTED.put(ctx, &(account, height, position), &frame);
    let used = (account, frame.target);
    let frames = USED.get(ctx, &used)?.unwrap_or(0);
    if frames == 0 {
        NAMING.note(ctx, &used.1, &used);
    }
    USED.put(ctx, &used, &(frames + 1));
    if COUNTED_FROM.get(ctx)?.is_none() {
        COUNTED_FROM.put(ctx, &frame_height);
    }
    let (day, hour) = hour_of(time);
    let mut hours = [0; 24];
    hours[hour] = 1;
    add(ctx, account, day, &hours)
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

pub(crate) fn count_days(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let done = count_days_page(ctx, limit)?;
    ctx.set_return_data(::program::abi::encode(&done));
    Ok(())
}

pub(crate) fn count_days_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    let reached = COUNTED.get(ctx)?;
    let done = matches!(reached, Some(None));
    if done {
        return Ok(true);
    }
    let counted_from = match COUNTED_FROM.get(ctx)? {
        Some(height) => height,
        None => {
            let this_block_on = ctx.env().height;
            COUNTED_FROM.put(ctx, &this_block_on);
            this_block_on
        }
    };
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
    Ok(batch.next.is_none())
}

pub(crate) fn init(ctx: &ExecCtx) -> Result<(), Error> {
    NAMING.walk(ctx, &USED, u64::MAX, |(_, program), _| {
        Ok(vec![program.clone()])
    })?;
    Ok(())
}

pub(crate) fn index_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    NAMING.walk(ctx, &USED, limit, |(_, program), _| {
        Ok(vec![program.clone()])
    })
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let answered = index_page(ctx, limit)?;
    ctx.set_return_data(::program::abi::encode(&answered));
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<(AccountNumber, ProgramId)>,
    last: Option<(AccountNumber, ProgramId)>,
) -> Result<(), Error> {
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let renamed = Renames::of(from, to);
    for used in NAMING.naming(ctx, from)? {
        follow(ctx, &renamed, Some(used.clone()), Some(used.clone()))?;
        NAMING.forget(ctx, from, &used);
    }
    Ok(())
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<(AccountNumber, ProgramId)>,
    last: Option<(AccountNumber, ProgramId)>,
) -> Result<(), Error> {
    let mut range = USED.prefix_of(&());
    if let Some(first) = first {
        range.start = USED.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([USED.key(&last), vec![0]].concat());
    }
    for ((account, program), frames) in USED.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        let moved = (account, to.clone());
        USED.remove(ctx, &(account, program));
        let counted_since = USED.get(ctx, &moved)?.unwrap_or(0);
        NAMING.note(ctx, to, &moved);
        USED.put(ctx, &moved, &(counted_since + frames));
    }
    Ok(())
}

pub(crate) fn unkept(what: &str) -> Error {
    Error::new(
        code::UNSUPPORTED,
        format!(
            "activity no longer keeps {what}: the node lists every frame in its blocks (chain.blocks, /v1/blocks) and by signing key (/v1/activity)"
        ),
    )
}

pub(crate) fn acted(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Frame>, Error> {
    Ok(ACTED.range_of(ctx, &account, page)?.map(|(_, frame)| frame))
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
    Ok(USED
        .range(ctx, page)?
        .map(|((account, program), frames)| Used {
            account,
            program,
            frames,
        }))
}
