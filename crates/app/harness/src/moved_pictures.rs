//! The pictures harness kept before each named its source, every one a files path at a snapshot, and
//! those it showed before a request named their blobs, each its base64 in a part, read only to move
//! them: an upgrade moves a bounded page of their rows a run to the rows this build reads, until none
//! is left.
use ::program::{BlobId, Entry, Error, ExecCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use moves::Taken;
use store::{KeyCodec, Map};

use crate::Wire;
use crate::pictures::{HeldPicture, Picture, PictureSource, ShownPicture};
use crate::state::{CALL_PICTURES, HELD_PICTURES, PICTURES, PICTURES_SHOWN};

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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PicturePart {
    pub wire: Wire,
    pub index: u64,
    pub label: String,
    pub media: String,
    pub part: BlobId,
}

pub const PICTURE_PARTS: Map<(u64, u64), Vec<PicturePart>> = Map::new("picture-part/");

pub(crate) const PARTS: &[&str] = &[PICTURE_PARTS.prefix()];

// a part stays on the line it was put on, which is the one its picture's row here lets go of; a
// picture looked at again before its page came keeps what that look answered
pub(crate) fn parts_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Taken<'static>, Error> {
    let page = moves::take(ctx, PARTS, after, limit);
    for (_, row) in &page.rows {
        let key = PICTURE_PARTS.key_of(&row.key)?;
        let parts: Vec<PicturePart> = ::program::decoded("harness", "a shown picture", &row.value)?;
        let mut shown = PICTURES_SHOWN.get(ctx, &key)?.unwrap_or_default();
        for part in parts {
            let again = shown
                .iter()
                .any(|shown| shown.wire == part.wire && shown.index == part.index);
            if !again {
                shown.push(ShownPicture {
                    wire: part.wire,
                    index: part.index,
                    label: part.label,
                    media: part.media,
                    held: HeldPicture::Part(part.part),
                });
            }
        }
        PICTURES_SHOWN.put(ctx, &key, &shown);
    }
    Ok(page)
}
