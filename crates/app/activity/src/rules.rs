//! The rules: a frame kept under the account it acted as, its counts by program (under the first id
//! it had, read as the one it runs under now) and by the hour of each day, and the pages read back.
//! Every frame, and every frame by signing key, is the node's to list.
use std::collections::BTreeMap;

use ::program::abi::open::Open;
use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, code, hook};
use store::{Item, Map, PageRequest, PageResponse, Renamed};

use crate::{Day, Frame, Sent, Used};

pub(crate) const ACTED: Map<(AccountNumber, u64, u32), Frame> =
    Map::packed("a/", "acted/").brought_by("frames in packs");
pub(crate) const USED: Map<(AccountNumber, ProgramId), u64> = Map::new("u/");
pub(crate) const NAMES: Renamed = Renamed::new("program-name/");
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
    let used = (account, NAMES.stored(ctx, &frame.target)?);
    let frames = USED.get(ctx, &used)?.unwrap_or(0);
    USED.put(ctx, &used, &(frames + 1));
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

pub(crate) fn sent(
    ctx: &QueryCtx,
    account: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Open<Sent>>, Error> {
    let frames = acted(ctx, account, page)?;
    Ok(frames.map(|frame| {
        Open::of(&Sent {
            height: frame.height,
            position: frame.position,
            time: frame.time,
            program: frame.target,
            applied: frame.applied,
        })
    }))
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
