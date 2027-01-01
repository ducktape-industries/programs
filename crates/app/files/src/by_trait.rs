//! What files does for the other programs of its network through the `files` trait, by the same
//! functions that answer its own ops and queries, and what it says through `resource` of a path that
//! has an owner. Nothing of its own is talked about there.
use ::program::implements::Called;
use ::program::within::read;
use ::program::{BlobId, Error, ExecCtx, Need, QueryCtx, invalid, not_found};
use files_trait::{Commit, Contents, Held, Left, Piece, Snapshot, Stood, Which};
use resource_trait::{Access, Address, Described, Label, Resource, Resources, What};
use store::{PageRequest, PageResponse};

use crate::commit::{ReadBy, commit};
use crate::paths::segments;
use crate::program::Files;
use crate::sealed::WRAP;
use crate::state::{GUARDED, HEAD};
use crate::{AccountNumber, Change, Content, EntryInfo, FILE, Op, Party, Query, guards, queries};

impl Resources for Files {
    fn access(_: &QueryCtx, _: &str, _: &str) -> Result<Option<Access>, Error> {
        Ok(None)
    }

    fn describe(ctx: &QueryCtx, what: What) -> Result<Option<Described>, Error> {
        let What::Item { key } = what else {
            return Ok(None);
        };
        let Ok(path) = GUARDED.key_of(&key) else {
            return Ok(None);
        };
        Ok(Some(Described {
            at: Address::of(Resource::new(&ctx.env().program, FILE, &path)),
            seq: None,
            label: Some(Label {
                path: segments(&path)?,
                title: path,
            }),
        }))
    }
}

/// What a commit by the trait asks: changes of the tree, and paths a guard goes on.
#[derive(Default)]
struct Parted {
    changes: Vec<Change>,
    guarded: Vec<String>,
}

fn parted(asked: Vec<files_trait::Change>) -> Parted {
    let mut parted = Parted::default();
    for change in asked {
        match change {
            files_trait::Change::Put {
                path,
                exec,
                meta,
                size,
                blobs: chunks,
            } => parted.changes.push(Change::Put {
                path,
                exec,
                meta,
                content: Content::Chunks { size, chunks },
            }),
            files_trait::Change::Remove { path } => parted.changes.push(Change::Remove { path }),
            files_trait::Change::Keep { path } => parted.guarded.push(path),
        }
    }
    parted
}

pub(crate) fn needs(called: &Called) -> Result<Vec<Need>, Error> {
    if called.of != files_trait::NAME {
        return Ok(Vec::new());
    }
    let files_trait::Op::Commit(asked) = read::<files_trait::Op, _>(called)?;
    Ok(crate::commit::needs(&parted(asked.changes).changes))
}

/// The op of this program's own that does the same as one sent by the `files` trait, and the paths a guard
/// goes on along with it.
pub(crate) fn sent_by_trait(op: &[u8]) -> Option<(Op, Vec<String>)> {
    use files_trait::Op as Asked;
    let Asked::Commit(Commit {
        base,
        message,
        changes,
    }) = Called::opened::<Asked, Asked>(op)?;
    let Parted { changes, guarded } = parted(changes);
    Some(match (changes.is_empty(), guarded.as_slice()) {
        (true, [path]) => (Op::Guard { path: path.clone() }, Vec::new()),
        _ => {
            let base = base.map(Snapshot::id);
            let commit = Op::Commit {
                base,
                message,
                changes,
            };
            (commit, guarded)
        }
    })
}

/// An op somebody sent by a trait, in the words of the one of this program's own that does the same.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    let (op, guarded) = sent_by_trait(op)?;
    let mut described = crate::describe(&op);
    if !guarded.is_empty() {
        let guards = guarded.iter().map(describe::Value::text).collect();
        let guards = describe::field("guards", describe::Value::List(guards));
        described.fields.push(guards);
    }
    Some(described)
}

impl files_trait::Files for Files {
    fn commit(ctx: &ExecCtx, asked: Commit) -> Result<BlobId, Error> {
        let Commit {
            base,
            message,
            changes,
        } = asked;
        let Parted { changes, guarded } = parted(changes);
        let only_guards = changes.is_empty() && !guarded.is_empty();
        let snapshot = match only_guards {
            true => (HEAD.get(ctx)?.map(|row| row.id))
                .ok_or_else(|| not_found("nothing was committed yet"))?,
            false => {
                crate::sealed::plain(ctx, &changes)?;
                let base = base.map(Snapshot::id);
                commit(ctx, ctx.sender()?, base, message, changes, ReadBy::Anyone)?
            }
        };
        for path in guarded {
            guards::guard(ctx, path)?;
        }
        Ok(snapshot)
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
            Which::WithExtension(_) if at.is_some() => {
                return Err(invalid("files are listed by extension as they stand now"));
            }
            Which::WithExtension(extension) => {
                (None, crate::extensions::find(ctx, &extension, &page)?)
            }
        };
        Ok(entries)
    }

    fn read(
        ctx: &QueryCtx,
        path: &str,
        at: Option<Snapshot>,
        offset: u64,
        len: u64,
    ) -> Result<Contents, Error> {
        let at = at.map(Snapshot::id);
        let read = queries::read(ctx, path, at.as_ref(), offset, len)?;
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

    fn maker(ctx: &QueryCtx, path: &str) -> Result<Option<AccountNumber>, Error> {
        Ok(match guards::owner_shown(ctx, path)? {
            Some(Party::Account(account)) => Some(account),
            Some(Party::Program(_)) | None => None,
        })
    }

    fn changed_at(ctx: &QueryCtx, paths: &[String]) -> Result<Vec<Option<u64>>, Error> {
        queries::changed_at(ctx, paths)
    }
}
