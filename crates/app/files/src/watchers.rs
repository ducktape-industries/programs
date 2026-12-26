//! What files announces at the subscriptions role: each commit once, at the duck:// paths of
//! the paths it names, those it leaves to open first, to those who read them and none in a sealed
//! personal folder, which is what ends a wait there. A watch kept from before is told until dropped.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, Principal, QueryCtx, Reply, invalid};
use store::ends::WaitEnd;
use subscriptions_contract::Op;

use crate::SnapshotRow;
use crate::commit::ReadBy;
use crate::paths::change_path;
use crate::state::WATCHERS;

pub(crate) fn watch(ctx: &ExecCtx, deliver: Vec<u8>) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    if !deliver.is_empty() {
        return Err(invalid(
            "files takes no new watch: subscribe at the subscriptions role to a path's duck:// path; an empty deliver drops a watch kept from before",
        ));
    }
    WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn drop_kept(ctx: &ExecCtx) -> Result<(), Error> {
    let program = ctx.env().sending_program()?;
    WATCHERS.remove(ctx, &program);
    Ok(())
}

pub(crate) fn tell(ctx: &ExecCtx, row: &SnapshotRow) -> Result<(), Error> {
    for (program, deliver) in WATCHERS.all(ctx)? {
        let told = [deliver, abi::encode(row)].concat();
        ctx.emit_raw(program, told, Reply::Wanted);
    }
    Ok(())
}

pub(crate) fn announce(
    ctx: &ExecCtx,
    row: &SnapshotRow,
    named: &BTreeSet<Vec<String>>,
    left_to_open: &BTreeSet<Vec<String>>,
    read_by: ReadBy,
) -> Result<(), Error> {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let readers = match read_by {
        ReadBy::PersonalFolder(_) => return Ok(()),
        ReadBy::Anyone | ReadBy::Only(_) if left_to_open.is_empty() => Some(Vec::new()),
        ReadBy::Only(readers) => Some(readers),
        ReadBy::Anyone => None,
    };
    let by = match &row.author {
        Principal::Account(account) => Some(*account),
        _ => None,
    };
    let path = |segments: &Vec<String>| {
        let tail: Vec<&str> = segments.iter().map(String::as_str).collect();
        ducklink::path(&ctx.env().program, &tail)
    };
    let the_rest = named.difference(left_to_open);
    let addresses: Vec<String> = left_to_open
        .iter()
        .chain(the_rest)
        .filter_map(path)
        .collect();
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
    let announce = match readers {
        Some(readers) => Op::AnnounceTo { announced, readers },
        None => Op::Announce(announced),
    };
    ctx.emit(subscriptions, &announce, Reply::Wanted);
    Ok(())
}

pub(crate) fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let told = match path {
        [] => true,
        _ => match change_path(&format!("/{}", path.join("/"))) {
            Ok(segments) => !crate::sealed::is_personal(ctx, &segments)?,
            Err(_) => false,
        },
    };
    Ok(told.then_some(WaitEnd::Comes))
}

pub(crate) fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
    let (from, to) = (from.to_owned(), to.to_owned());
    if let Some(deliver) = WATCHERS.get(ctx, &from)? {
        WATCHERS.remove(ctx, &from);
        WATCHERS.put(ctx, &to, &deliver);
    }
    Ok(())
}
