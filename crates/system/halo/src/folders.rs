//! The folder a program keeps its files in on a computer, for as long as no slot of it stands there. A
//! slot says which one it is itself (`Slot::folder`, else the one called what its program is). Taken off, it
//! leaves the name here, and the program's next slot there takes it up again. So a program finds what it kept
//! on a computer, also where it was called something else as it first came there.
use ::program::{Error, ExecCtx};
use halo_contract::tables::GRANTS;
use store::Map;

use crate::{MAX_PAGE, Slot};

/// By program and node, as the computer called the folder.
pub(crate) const LEFT: Map<(String, Vec<u8>), String> = Map::new("folders-left/");

pub(crate) fn leave(ctx: &ExecCtx, slot: Slot) {
    let folder = slot.folder.unwrap_or_else(|| slot.program.clone());
    LEFT.put(ctx, &(slot.program, slot.node), &folder);
}

/// The folder a new slot of `program` names: the one it left there, and none where that is called what the
/// program is or where it never was there.
pub(crate) fn taken_up(ctx: &ExecCtx, node: &[u8], program: &str) -> Result<Option<String>, Error> {
    let row = (program.to_owned(), node.to_vec());
    let left = LEFT.get(ctx, &row)?;
    LEFT.remove(ctx, &row);
    Ok(left.filter(|folder| folder != program))
}

/// The computer left the list. Only a program with a grants row left one there.
pub(crate) fn forget(ctx: &ExecCtx, node: &[u8]) -> Result<(), Error> {
    for (program, _) in GRANTS.all(ctx)? {
        LEFT.remove(ctx, &(program, node.to_vec()));
    }
    Ok(())
}

/// The vote took the program's row off, so whatever runs under that name later is led to no folder of it.
pub(crate) fn ends(ctx: &ExecCtx, program: &String) -> Result<(), Error> {
    for (row, _) in LEFT.scan(ctx, LEFT.prefix_of(program))? {
        LEFT.remove(ctx, &row);
    }
    Ok(())
}

/// One page of the folders left under the id a program had moves to the one it has now. Whether more is
/// left.
pub(crate) fn follow(ctx: &ExecCtx, from: &String, to: &str) -> Result<bool, Error> {
    let page = u64::from(MAX_PAGE);
    let left = LEFT.scan(ctx, LEFT.prefix_of(from).limit(page))?;
    let more = left.len() as u64 == page;
    for ((_, node), _) in left {
        follow_there(ctx, from, to, &node)?;
    }
    Ok(more)
}

pub(crate) fn follow_there(ctx: &ExecCtx, from: &str, to: &str, node: &[u8]) -> Result<(), Error> {
    let row = (from.to_owned(), node.to_vec());
    if let Some(folder) = LEFT.get(ctx, &row)? {
        LEFT.remove(ctx, &row);
        LEFT.put(ctx, &(to.to_owned(), row.1), &folder);
    }
    Ok(())
}
