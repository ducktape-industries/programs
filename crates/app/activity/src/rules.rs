//! The rules: a frame kept under the account it acted as, its count by program, and the pages read
//! back. Every frame, and every frame by signing key, is the node's to list.

use ::program::{AccountNumber, Error, ExecCtx, ProgramId, QueryCtx, code, hook};
use programs_contract::renames::ReadRenames as _;

use programs_contract::renames::Renames;
use store::{Map, Mentions, PageRequest, PageResponse};

use crate::{Frame, Used};

pub(crate) const ACTED: Map<(AccountNumber, u64, u32), Frame> = Map::new("a/");
pub(crate) const USED: Map<(AccountNumber, ProgramId), u64> = Map::new("u/");
pub(crate) const NAMING: Mentions<(AccountNumber, ProgramId)> = Mentions::new("n/", "named-walk");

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
    let (height, position) = newest_first(&frame);
    ACTED.put(ctx, &(account, height, position), &frame);
    let used = (account, frame.target);
    let frames = USED.get(ctx, &used)?.unwrap_or(0);
    if frames == 0 {
        NAMING.note(ctx, &used.1, &used);
    }
    USED.put(ctx, &used, &(frames + 1));
    Ok(())
}

pub(crate) fn init(ctx: &ExecCtx) -> Result<(), Error> {
    NAMING.walk(ctx, &USED, u64::MAX, |(_, program), _| {
        Ok(vec![program.clone()])
    })?;
    Ok(())
}

pub(crate) fn index(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    let done = NAMING.walk(ctx, &USED, limit, |(_, program), _| {
        Ok(vec![program.clone()])
    })?;
    ctx.set_return_data(::program::abi::encode(&done));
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

pub(crate) fn used(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Used>, Error> {
    Ok(USED
        .range(ctx, page)?
        .map(|((account, program), frames)| Used {
            account,
            program,
            frames,
        }))
}
