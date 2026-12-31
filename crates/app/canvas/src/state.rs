//! What is kept of the draws on each canvas, so that one can be taken back.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{BlobId, Error, ExecCtx, HashKind};
use store::{Item, Map, Set};

use crate::Edit;

#[derive(Clone, Debug, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub edit: Edit,
    /// What takes it back, which no block reads.
    pub back: BlobId,
}

/// One sequence for work as it starts and edits as they land. Only the latter are ever shown.
pub const NEXT: Item<u64> = Item::new("next");
pub const EDITS: Map<u64, Kept> = Map::new("e/");
/// Each canvas's edits, newest first: the path and the complement of the edit number.
pub const LANDED: Set<(String, u64)> = Set::new("c/");

pub const TABLES: &[program::schema::Table] = &[NEXT.table(), EDITS.table(), LANDED.table()];

const BACK: &str = "back";
const BACKS: &[u8] = b"back/";

pub fn numbered(ctx: &ExecCtx) -> Result<u64, Error> {
    let number = NEXT.get(ctx)?.unwrap_or(1);
    NEXT.put(ctx, &(number + 1));
    Ok(number)
}

/// The line on which one edit's blobs are held.
pub fn line(of: &[u8], edit: u64) -> Vec<u8> {
    [of, &edit.to_be_bytes()].concat()
}

/// One row by edit number for take_back, and one key under the canvas for edits.
pub fn keep(ctx: &ExecCtx, edit: Edit, back: Vec<u8>) -> Result<(), Error> {
    ctx.blob_unread(BACK);
    let number = edit.edit;
    let back = ctx.blob_put_on(HashKind::Sha256, BACK, back, line(BACKS, number))?;
    LANDED.insert(ctx, &(edit.canvas.clone(), !number));
    EDITS.put(ctx, &number, &Kept { edit, back });
    Ok(())
}

pub fn taken_back(ctx: &ExecCtx, mut kept: Kept, by: program::AccountNumber) {
    let number = kept.edit.edit;
    kept.edit.taken_back = Some(by);
    EDITS.put(ctx, &number, &kept);
    ctx.blob_release_lines(line(BACKS, number));
}
