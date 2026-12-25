//! The pictures harness kept before each named its source, every one a files path at a snapshot,
//! read only to move them: MovePictures moves a bounded page of their rows a call to the rows that
//! name the source, ahead of what a row there already holds, until none is left.
use ::program::{BlobId, Entry, Error, ExecCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use moves::Taken;
use store::{KeyCodec, Map};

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

pub(crate) const TABLES: &[&str] = &[
    FILE_PICTURES.prefix(),
    HELD_FILE_PICTURES.prefix(),
    CALL_FILE_PICTURES.prefix(),
];

pub(crate) fn moved(ctx: &ExecCtx, limit: u64) -> Result<(), Error> {
    match moved_page(ctx, None, limit.max(1))?.rows.is_empty() {
        true => Err(not_found(
            "no picture kept before pictures named their source is left",
        )),
        false => Ok(()),
    }
}

pub(crate) fn moved_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Taken<'static>, Error> {
    let page = moves::take(ctx, TABLES, after, limit);
    for (table, row) in &page.rows {
        if *table == FILE_PICTURES.prefix() {
            name_the_source(ctx, &FILE_PICTURES, &PICTURES, row)?;
        } else if *table == HELD_FILE_PICTURES.prefix() {
            name_the_source(ctx, &HELD_FILE_PICTURES, &HELD_PICTURES, row)?;
        } else {
            name_the_source(ctx, &CALL_FILE_PICTURES, &CALL_PICTURES, row)?;
        }
    }
    Ok(page)
}

fn name_the_source<K: KeyCodec>(
    ctx: &ExecCtx,
    from: &Map<K, Vec<FilePicture>>,
    to: &Map<K, Vec<Picture>>,
    row: &Entry,
) -> Result<(), Error> {
    let key = from.key_of(&row.key)?;
    let kept: Vec<FilePicture> = ::program::decoded("harness", "a kept picture", &row.value)?;
    to.put(ctx, &key, &sourced(kept, to.get(ctx, &key)?));
    Ok(())
}
