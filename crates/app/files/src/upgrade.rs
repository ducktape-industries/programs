//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::state::{BY_EXTENSION, EXTENSION_OF, EXTENSION_WALK, LOST, WATCHERS};

pub(crate) const MOVES: &[Move] = &[
    Move::new("files by extension", |ctx, _| {
        Ok(moves::more(crate::extensions::index_page(ctx, 50)?))
    })
    .whole_at(EXTENSION_WALK.table())
    .refilling(&[BY_EXTENSION.table(), EXTENSION_OF.table()]),
    Move::new("watches let go", |ctx, after| {
        Ok(moves::clear(ctx, &[WATCHERS.prefix()], after, 200))
    })
    .out_of(&[WATCHERS.prefix()]),
    Move::new("the head on its lines", |ctx, after| {
        let next = crate::hold::hold_next(ctx, moves::cursor(after)?)?;
        Ok(next.map(|folder| abi::encode(&folder)))
    })
    .into(&[LOST.table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
