//! What the network uses of this computer, told compute as this halo counts it: as a run starts where none
//! ran, as each ends, and while any goes on `TOLD_EVERY` blocks after the last word. Compute's own row of
//! this computer is all that carries that on: each write of it is waited on from there, and the word that
//! is due is said only where nothing was since. A row that lists no run ends it.
use abi::open::{Later, Open};
use abi::role::halo::{
    self, FollowAsk, HALO_COUNTED, HaloCounted, PROCESS_TAKES, ProcessAsk, QUERY_AT, QueryAt,
};
use compute::{ComputerUse, InUse, Op, PageRequest, Query, Reply, RunInUse, TOLD_EVERY, USES};
use program::kernel::error_from;
use program::{Ctx, Error, code, unexpected_reply};

use crate::{process, ran, submit};

const FOLLOWED: u32 = 4;

pub(crate) fn followed(program: &str, node: &[u8]) -> FollowAsk {
    FollowAsk {
        id: FOLLOWED,
        program: program.to_owned(),
        prefixes: vec![USES.key(&node.to_vec())],
    }
}

pub(crate) fn moved(event: &halo::Event) -> bool {
    halo_queue::followed_read(event, FOLLOWED)
}

/// Runs were handed here, and compute's row says that none went on.
pub(crate) async fn begins(ctx: &Ctx, node: &Vec<u8>) -> Result<(), Error> {
    let told = USES.row_of(ctx, &ctx.env().program, node)?;
    match told.is_some_and(|told| !told.runs.is_empty()) {
        true => Ok(()),
        false => says(ctx, node).await.map(drop),
    }
}

/// A run is over here, and what it held is free again.
pub(crate) async fn left(ctx: &Ctx, node: &Vec<u8>) -> Result<(), Error> {
    match says(ctx, node).await? {
        true => Ok(()),
        false => says_what_is_free(ctx).await,
    }
}

/// Compute's row of this computer was written, or read as this code was loaded.
pub(crate) async fn goes_on(ctx: &Ctx, node: Vec<u8>) -> Result<(), Error> {
    let Some(told) = USES.row_of(ctx, &ctx.env().program, &node)? else {
        return Ok(());
    };
    if told.runs.is_empty() {
        return Ok(());
    }
    let then = said_by(ctx, told.at + TOLD_EVERY, node.clone()).await?;
    match then.is_some_and(|then| then.at == told.at) {
        true => says(ctx, &node).await.map(drop),
        false => Ok(()),
    }
}

/// The last word of this computer by the block at that height, once the network is there.
async fn said_by(ctx: &Ctx, height: u64, node: Vec<u8>) -> Result<Option<ComputerUse>, Error> {
    let program = ctx.env().program.clone();
    let page = PageRequest {
        after: None,
        limit: Some(1),
    };
    let node = Some(node);
    let ask = QueryAt {
        height,
        program: program.clone(),
        query: abi::encode(&Query::Uses { node, page }),
    };
    let answer = ctx.call_raw(QUERY_AT, abi::encode(&ask)).await?;
    match abi::decode(&answer).map_err(error_from)? {
        Reply::Uses(uses) => Ok(uses.items.first().and_then(Open::read)),
        other => Err(unexpected_reply(&program, "Uses", &other)),
    }
}

/// Says what is in use, and answers whether this halo counts that.
async fn says(ctx: &Ctx, node: &Vec<u8>) -> Result<bool, Error> {
    let takes = ctx.call_raw(PROCESS_TAKES, Vec::new()).await?;
    let takes: Vec<u8> = abi::decode(&takes).map_err(error_from)?;
    let asks = abi::encode(&ProcessAsk::Used);
    if !takes.contains(&asks[0]) {
        return Ok(false);
    }
    let last = USES.row_of(ctx, &ctx.env().program, node)?;
    let after = last.map(|last| last.at);
    let used: Open<halo::InUse> = process(ctx, &ProcessAsk::Used).await?;
    if let Some(used) = used.read() {
        let used = Open::of(&said(used, after));
        submit(ctx, &Op::Uses { used }).await?;
    }
    Ok(true)
}

fn said(used: halo::InUse, after: Option<u64>) -> InUse {
    let runs = used.runs.iter().filter_map(Open::read).filter_map(run);
    InUse {
        cpu_us: used.cpu_us,
        memory: used.memory,
        files_read: used.files_read,
        disk: used.disk,
        disk_room: used.disk_room,
        disk_free: used.disk_free,
        runs: runs.map(|run| Open::of(&run)).collect(),
        after: Later(after),
    }
}

fn run(used: halo::RunInUse) -> Option<RunInUse> {
    let (id, assigned) = ran::run_named(&used.name)?;
    Some(RunInUse {
        id,
        assigned,
        cpu_us: used.cpu_us,
        memory: used.memory,
        files_read: used.files_read,
        memory_most: used.memory_most,
        ran_out_of_memory: used.ran_out_of_memory,
    })
}

async fn says_what_is_free(ctx: &Ctx) -> Result<(), Error> {
    let counted = match ctx.call_raw(HALO_COUNTED, Vec::new()).await {
        Err(older) if older.code == code::UNSUPPORTED => return Ok(()),
        counted => counted?,
    };
    let counted: Open<HaloCounted> = abi::decode(&counted).map_err(error_from)?;
    match counted.read().and_then(|counted| counted.disk_free) {
        Some(free) => submit(ctx, &Op::DiskFree { free }).await,
        None => Ok(()),
    }
}
