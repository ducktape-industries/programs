//! One file as somebody with no account reads it by a link, while it stands at the path the link was
//! made for: its name, never the folders above it, and its bytes. A folder, a symlink and whatever a
//! sealed folder holds are shown to nobody.
use ::program::{AccountNumber, Error, QueryCtx};
use abi::open::Open;
use shareable_trait::{File, Part, Shareable, Shown};

use crate::paths::{join, segments};
use crate::program::Files;
use crate::{BlobId, Node, queries};

const FILE: &str = "file";
/// What the one file of an answer is called, which says nothing of where it lies.
const ITSELF: &str = "1";

struct Standing {
    name: String,
    snapshot: BlobId,
    file: BlobId,
    bytes: u64,
}

impl Shareable for Files {
    fn may_open(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        _: Option<AccountNumber>,
    ) -> Result<bool, Error> {
        Ok(standing(ctx, kind, id)?.is_some())
    }

    fn shown(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        _: Option<&[u8]>,
    ) -> Result<Option<Shown>, Error> {
        let standing = standing(ctx, kind, id)?;
        Ok(standing.map(|Standing { name, bytes, .. }| {
            let file = File {
                id: ITSELF.to_owned(),
                name: name.clone(),
                media: file_type::content_type(&name).to_owned(),
                bytes,
            };
            Shown {
                files: vec![Open::of(&file)],
                ..Shown::text(name, "")
            }
        }))
    }

    fn file(
        ctx: &QueryCtx,
        kind: &str,
        id: &str,
        file: &str,
        offset: u64,
    ) -> Result<Option<Part>, Error> {
        let standing = standing(ctx, kind, id)?;
        let Some(found) = standing.filter(|_| file == ITSELF) else {
            return Ok(None);
        };
        let read = queries::read(ctx, id, Some(&found.snapshot), offset, files_trait::PART)?;
        Ok(Some(Part {
            of: abi::encode(&found.file),
            bytes: read.bytes,
            ends: read.eof,
        }))
    }
}

fn standing(ctx: &QueryCtx, kind: &str, id: &str) -> Result<Option<Standing>, Error> {
    let steps = segments(id).ok().filter(|steps| join(steps) == id);
    let Some(steps) = steps.filter(|_| kind == FILE) else {
        return Ok(None);
    };
    if crate::sealed::is_beneath_one(ctx, &steps)? {
        return Ok(None);
    }
    let (Some(snapshot), Some(entry)) = queries::stands(ctx, id)? else {
        return Ok(None);
    };
    let Node::File { file, size, .. } = entry.node else {
        return Ok(None);
    };
    let through_no_symlink = entry.path == id;
    Ok(steps
        .into_iter()
        .next_back()
        .filter(|_| through_no_symlink)
        .map(|name| Standing {
            name,
            snapshot,
            file,
            bytes: size,
        }))
}
