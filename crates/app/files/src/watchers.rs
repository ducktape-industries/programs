//! What files announces at the subscriptions role: each commit once, at the duck:// paths of
//! the paths it names, outside a sealed personal folder; a watch kept from before is only dropped.
use ::program::{Error, ExecCtx, Principal, ProgramId, Reply, invalid};
use programs_contract::renames::ReadRenames as _;
use programs_contract::renames::Renames;

use crate::SnapshotRow;
use crate::state::WATCHERS;

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    if !deliver.is_empty() {
        return Err(invalid(
            "files tells no watcher: subscribe at the subscriptions role to a path's duck:// path; an empty deliver only drops a watch kept from before",
        ));
    }
    WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn announce(
    ctx: &ExecCtx,
    row: &SnapshotRow,
    named: &std::collections::BTreeSet<Vec<String>>,
    personal: Option<&str>,
) -> Result<(), Error> {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    if personal.is_some() {
        return Ok(());
    }
    let by = match &row.author {
        Principal::Account(account) => Some(*account),
        _ => None,
    };
    let path = |segments: &Vec<String>| {
        let tail: Vec<&str> = segments.iter().map(String::as_str).collect();
        ducklink::path(&ctx.env().program, &tail)
    };
    let addresses: Vec<String> = named.iter().filter_map(path).collect();
    if addresses.is_empty() {
        return Ok(());
    }
    let announced = subscriptions_contract::Announced {
        addresses,
        kind: "changed".to_owned(),
        by,
        text: format!("files commit {}: {}", row.seq, row.message),
        settles: true,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(row),
    };
    let announce = subscriptions_contract::Op::Announce(announced);
    ctx.emit(subscriptions, &announce, Reply::Wanted);
    Ok(())
}

pub(crate) fn migrate(
    ctx: &ExecCtx,
    height: u64,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    follow(ctx, &ctx.renames(height)?, first, last)
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let only = Some(from.to_owned());
    follow(ctx, &Renames::of(from, to), only.clone(), only)
}

fn follow(
    ctx: &ExecCtx,
    renamed: &Renames,
    first: Option<ProgramId>,
    last: Option<ProgramId>,
) -> Result<(), Error> {
    let mut range = WATCHERS.prefix_of(&());
    if let Some(first) = first {
        range.start = WATCHERS.key(&first);
    }
    if let Some(last) = last {
        range.end = Some([WATCHERS.key(&last), vec![0]].concat());
    }
    for (program, deliver) in WATCHERS.scan(ctx, range)? {
        let Some(to) = renamed.moved(&program) else {
            continue;
        };
        WATCHERS.remove(ctx, &program);
        if !WATCHERS.has(ctx, to) {
            WATCHERS.put(ctx, to, &deliver);
        }
    }
    Ok(())
}
