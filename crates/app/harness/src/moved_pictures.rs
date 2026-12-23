//! The pictures harness kept before each named its source, every one a files path at a snapshot,
//! read only to move them: MovePictures moves a bounded page of their rows a call to the rows that
//! name the source, ahead of what a row there already holds, until none is left.
use ::program::{BlobId, Error, ExecCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, PageRequest};

use crate::pictures::{Picture, PictureSource};
use crate::state::{CALL_PICTURES, HELD_PICTURES, PICTURES};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FilePicture {
    pub name: String,
    pub path: String,
    pub snapshot: BlobId,
}

pub const FILE_PICTURES: Map<(u64, u64), Vec<FilePicture>> = Map::new("picture/");
pub const HELD_FILE_PICTURES: Map<(u64, u64), Vec<FilePicture>> = Map::new("held-picture/");
pub const CALL_FILE_PICTURES: Map<(u64, String), Vec<FilePicture>> = Map::new("call-picture/");

fn sourced(kept: Vec<FilePicture>, already: Option<Vec<Picture>>) -> Vec<Picture> {
    let moved = kept.into_iter().map(|picture| Picture {
        name: picture.name,
        source: PictureSource::File {
            path: picture.path,
            snapshot: picture.snapshot,
        },
    });
    moved.chain(already.unwrap_or_default()).collect()
}

fn first(left: u64) -> PageRequest {
    PageRequest {
        after: None,
        limit: Some(left),
    }
}

pub(crate) fn moved(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    match moved_page(ctx, limit)? {
        0 => Err(not_found(
            "no picture kept before pictures named their source is left",
        )),
        _ => Ok(()),
    }
}

pub(crate) fn moved_page(ctx: &ExecCtx, limit: u64) -> Result<u64, Error> {
    let most = limit.max(1);
    let mut gone = 0;
    for (key, kept) in FILE_PICTURES.range(ctx, &first(most))?.items {
        PICTURES.put(ctx, &key, &sourced(kept, PICTURES.get(ctx, &key)?));
        FILE_PICTURES.remove(ctx, &key);
        gone += 1;
    }
    if gone < most {
        for (key, kept) in HELD_FILE_PICTURES.range(ctx, &first(most - gone))?.items {
            HELD_PICTURES.put(ctx, &key, &sourced(kept, HELD_PICTURES.get(ctx, &key)?));
            HELD_FILE_PICTURES.remove(ctx, &key);
            gone += 1;
        }
    }
    if gone < most {
        for (key, kept) in CALL_FILE_PICTURES.range(ctx, &first(most - gone))?.items {
            CALL_PICTURES.put(ctx, &key, &sourced(kept, CALL_PICTURES.get(ctx, &key)?));
            CALL_FILE_PICTURES.remove(ctx, &key);
            gone += 1;
        }
    }
    Ok(gone)
}
