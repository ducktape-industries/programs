//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run. Core owns the ops blobs takes, so the run blobs books for itself
//! is `Index`, for the next page and, once the claims are indexed, for what a long `Taken` left.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::rules::{CLAIMED, CLAIMS_INDEXED};

const PAGE: u64 = 100;

pub(crate) const MOVES: &[Move] = &[
    Move::new("claims by putter and blob", |ctx, _| {
        Ok(moves::more(!crate::rules::index_page(ctx, PAGE)?))
    })
    .into(CLAIMED)
    .whole_at(CLAIMS_INDEXED.table(), |ctx| CLAIMS_INDEXED.begun(ctx)),
    Move::new("walk of bundles by putter let go", |ctx, after| {
        Ok(moves::clear(ctx, &["indexed"], after, PAGE))
    })
    .out_of(&["indexed"]),
    Move::new("oldest holding by blob", |ctx, after| {
        crate::holders::walk(ctx, after, PAGE)
    })
    .refilling(&[crate::holders::TABLE])
    .whole_at(crate::holders::WHOLE.table(), |ctx| {
        crate::holders::WHOLE.begun(ctx)
    }),
];

pub(crate) const CARRY_ON: Op = Op::Index { limit: PAGE };

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    moves::land(ctx, &[], &CARRY_ON, carry_on)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &CARRY_ON)?;
    match CLAIMS_INDEXED.whole(ctx)? {
        true => crate::taken::carry_on(ctx),
        false => Ok(()),
    }
}
