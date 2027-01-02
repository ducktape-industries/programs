//! What a run left, taken in over several blocks where it is many files: its node sends them in
//! parts (`KeptPart`), each once the one before it is in, and the last with how the run ended
//! (`KeptFiles`). The run remembers its last snapshot and any refusal until it ends or is handed back.
use ::program::{BlobId, Ctx, Error, ExecCtx, QueryCtx, unauthorized, wrong_state};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use files_trait::{Change, Commit};
use store::Map;

use crate::{KeptFile, Run, handed_here, run_of, within};

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PartsIn {
    pub last: Option<BlobId>,
    pub refused: Option<String>,
}

pub const PARTS_IN: Map<u64, PartsIn> = Map::new("parts_in/");

pub(crate) async fn keep(
    ctx: &Ctx,
    id: u64,
    assigned: u64,
    files: Vec<KeptFile>,
) -> Result<(), Error> {
    let call = handed_here(ctx, id)?;
    if call.assigned != assigned {
        return Err(wrong_state(format!(
            "run {id} was handed out again since block {assigned}, and what it leaves is what that attempt sends"
        )));
    }
    let mut parts = PARTS_IN.get(ctx, &id)?.unwrap_or_default();
    if parts.refused.is_some() {
        return Ok(());
    }
    let run = run_of(&call.ask)?;
    match committed(ctx, id, &run, parts.last, &files, "part of what it left").await {
        Ok(snapshot) => parts.last = snapshot,
        Err(refused) => parts.refused = Some(refused.message),
    }
    PARTS_IN.put(ctx, &id, &parts);
    Ok(())
}

/// Commits files a run left to the folder it keeps to, as compute itself.
pub(crate) async fn committed(
    ctx: &Ctx,
    id: u64,
    run: &Run,
    last: Option<BlobId>,
    files: &[KeptFile],
    what: &str,
) -> Result<Option<BlobId>, Error> {
    if let Some(last) = last {
        still_in(ctx, &run.keep, last)?;
    }
    if files.is_empty() {
        return Ok(last);
    }
    let outside = files.iter().find(|file| !within(&run.keep, &file.path));
    if let Some(file) = outside {
        return Err(unauthorized(format!(
            "{} is outside {}, the folder run {id} keeps to",
            file.path, run.keep
        )));
    }
    let commit = Commit {
        base: files_trait::resolved(ctx, None)?,
        message: format!("compute run {id}: {what}"),
        changes: puts(files),
    };
    let made = files_trait::commit(ctx, commit).await?;
    Ok(Some(made.id()))
}

fn still_in(ctx: &QueryCtx, folder: &str, last: BlobId) -> Result<(), Error> {
    let asked = files_trait::Query::Changed {
        path: folder.to_owned(),
    };
    let changed = ::program::within::ask::<files_trait::Op>(ctx, &asked)?;
    let same = files_trait::Reply::Changed(Some(files_trait::Snapshot::named(last)));
    if changed != same {
        return Err(wrong_state(format!(
            "{folder} changed between two parts of the run"
        )));
    }
    Ok(())
}

pub(crate) fn puts(files: &[KeptFile]) -> Vec<Change> {
    let put = |file: &KeptFile| Change::Put {
        path: file.path.clone(),
        exec: file.exec,
        meta: Default::default(),
        size: file.size,
        blobs: file.chunks.clone(),
    };
    files.iter().map(put).collect()
}

/// Ends the attempt on a requeue or a close without its node's last part.
pub(crate) fn left_in(ctx: &ExecCtx, id: u64) -> &'static str {
    let parts = PARTS_IN.get(ctx, &id).ok().flatten();
    let Some(parts) = parts else {
        return "";
    };
    PARTS_IN.remove(ctx, &id);
    match parts.last {
        Some(_) => "; part of what it left was already written and is not taken out",
        None => "",
    }
}
