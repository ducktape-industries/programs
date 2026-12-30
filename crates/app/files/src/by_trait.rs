//! What files does for the other programs of its network through the `files` trait, by the same
//! functions that answer its own ops and queries.
use ::program::implements::Called;
use ::program::within::read;
use ::program::{BlobId, Error, ExecCtx, Need, QueryCtx};
use files_trait::{Commit, Contents, Held, Left, Piece, Snapshot, Stood, Which};
use store::{PageRequest, PageResponse};

use crate::commit::{ReadBy, commit};
use crate::program::Files;
use crate::sealed::WRAP;
use crate::{AccountNumber, Change, Content, EntryInfo, Op, Query, queries};

fn own(change: files_trait::Change) -> Change {
    match change {
        files_trait::Change::Put {
            path,
            exec,
            meta,
            size,
            blobs: chunks,
        } => Change::Put {
            path,
            exec,
            meta,
            content: Content::Chunks { size, chunks },
        },
        files_trait::Change::Remove { path } => Change::Remove { path },
    }
}

pub(crate) fn needs(called: &Called) -> Result<Vec<Need>, Error> {
    if called.of != files_trait::NAME {
        return Ok(Vec::new());
    }
    let files_trait::Op::Commit(asked) = read::<files_trait::Op, _>(called)?;
    let changes: Vec<Change> = asked.changes.into_iter().map(own).collect();
    Ok(crate::commit::needs(&changes))
}

impl files_trait::Files for Files {
    fn commit(ctx: &ExecCtx, asked: Commit) -> Result<BlobId, Error> {
        let Commit {
            base,
            message,
            changes,
        } = asked;
        let changes: Vec<Change> = changes.into_iter().map(own).collect();
        crate::sealed::plain(ctx, &changes)?;
        let base = base.map(Snapshot::id);
        commit(ctx, ctx.sender()?, base, message, changes, ReadBy::Anyone)
    }

    fn stat(ctx: &QueryCtx, path: &str, at: Option<Snapshot>) -> Result<Stood, Error> {
        let at = at.map(Snapshot::id);
        let (snapshot, entry) = queries::stat(ctx, path, at.as_ref())?;
        let snapshot = snapshot.map(Snapshot::named);
        Ok(Stood { snapshot, entry })
    }

    fn stands(ctx: &QueryCtx, path: &str) -> Result<Stood, Error> {
        let (snapshot, entry) = queries::stands(ctx, path)?;
        let snapshot = snapshot.map(Snapshot::named);
        Ok(Stood { snapshot, entry })
    }

    fn list(
        ctx: &QueryCtx,
        which: Which,
        at: Option<Snapshot>,
        page: PageRequest,
    ) -> Result<PageResponse<EntryInfo>, Error> {
        let at = at.map(Snapshot::id);
        let (_, entries) = match which {
            Which::In(folder) => queries::list(ctx, &folder, at.as_ref(), &page)?,
            Which::Beneath(prefix) => queries::find(ctx, &prefix, at.as_ref(), &page)?,
        };
        Ok(entries)
    }

    fn read(
        ctx: &QueryCtx,
        path: &str,
        at: Option<Snapshot>,
        offset: u64,
    ) -> Result<Contents, Error> {
        let at = at.map(Snapshot::id);
        let read = queries::read(ctx, path, at.as_ref(), offset, u64::MAX)?;
        Ok(Contents {
            snapshot: Snapshot::named(read.snapshot),
            bytes: read.bytes,
            ends: read.eof,
        })
    }

    fn held(ctx: &QueryCtx, file: BlobId) -> Result<Option<Held>, Error> {
        let spans = crate::objects::spans(ctx, &file, 0, u64::MAX)?;
        Ok(spans.map(|held| Held {
            size: held.size,
            sealed: held.meta.contains_key(WRAP),
            meta: held.meta,
            pieces: (held.spans.into_iter())
                .map(|span| Piece {
                    blob: span.blob,
                    len: span.len,
                })
                .collect(),
        }))
    }

    fn changed(ctx: &QueryCtx, path: &str) -> Result<Option<BlobId>, Error> {
        Ok(queries::last_change(ctx, path)?.map(|row| row.id))
    }

    fn limit(ctx: &QueryCtx) -> Result<Option<u64>, Error> {
        crate::state::FILE_LIMIT.get(ctx)
    }

    fn leaves(ctx: &QueryCtx, op: &[u8]) -> Result<Vec<Left>, Error> {
        let asked = ::program::abi::decode::<Op>(op).ok();
        Ok(asked.map_or_else(Vec::new, |op| crate::tool_answer::leaves(ctx, op)))
    }

    fn reads_contents(_: &QueryCtx, query: &[u8]) -> Result<bool, Error> {
        let asked = ::program::abi::decode::<Query>(query);
        Ok(asked.is_ok_and(|query| query.reads_contents()))
    }

    fn home(ctx: &QueryCtx, account: AccountNumber) -> Result<Option<String>, Error> {
        Ok(crate::homes::homes(ctx, vec![account])?
            .into_iter()
            .next()
            .flatten())
    }
}
