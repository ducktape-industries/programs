//! The blobs a run put, held for as long as the folder it kept to stands in files. A folder removed
//! tells nobody below it, so each run's end looks at two kept folders, one more than it can add, and
//! lets go of what a folder no longer there held.
use ::program::{Error, ExecCtx, QueryCtx};
use store::{Item, PageRequest, Set};

use crate::Output;

pub(crate) const FOLDERS: Set<String> = Set::new("kept/");
pub(crate) const LOOKED_AT: Item<Vec<u8>> = Item::new("kept-looked-at");

const LOOKED_AT_A_RUN: u64 = 2;

fn lines_of(folder: &str) -> Vec<u8> {
    [b"kept/".to_vec(), abi::encode(&folder)].concat()
}

pub(crate) fn hold(ctx: &ExecCtx, folder: &str, outputs: &[Output]) -> Result<(), Error> {
    for output in outputs {
        let line = [lines_of(folder), abi::encode(&output.path)].concat();
        ctx.blob_hold_on(output.blob, line)?;
    }
    if !outputs.is_empty() {
        FOLDERS.insert(ctx, &folder.to_owned());
    }
    Ok(())
}

pub(crate) fn let_go_of_removed(ctx: &ExecCtx) -> Result<(), Error> {
    let after = LOOKED_AT.get(ctx)?;
    let looked = FOLDERS.range(ctx, &PageRequest::resume(after, LOOKED_AT_A_RUN))?;
    for folder in &looked.items {
        if removed(ctx, folder) {
            ctx.blob_release_lines(lines_of(folder));
            FOLDERS.remove(ctx, folder);
        }
    }
    match looked.next {
        Some(next) => LOOKED_AT.put(ctx, &next),
        None => LOOKED_AT.remove(ctx),
    }
    Ok(())
}

fn removed(ctx: &QueryCtx, folder: &str) -> bool {
    let asked = files_contract::Query::Entries {
        paths: vec![folder.to_owned()],
    };
    let answer = ctx.query_raw(files_contract::PROGRAM, abi::encode(&asked));
    let stands = answer.ok().and_then(|answer| abi::decode(&answer).ok());
    matches!(stands, Some(files_contract::Reply::Entries(entries)) if entries == [None])
}
