//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::state::{BY_EXTENSION, DATED_TO, EXTENSION_OF, EXTENSION_WALK, ExtensionWalk};

const LOST: &[&str] = &["lost/"];

pub(crate) const MOVES: &[Move] = &[
    Move::new("files by extension", |ctx, _| {
        Ok(moves::more(crate::extensions::index_page(ctx, 50)?))
    })
    .whole_at(EXTENSION_WALK.table(), |ctx| {
        EXTENSION_WALK.put(ctx, &ExtensionWalk::Done)
    })
    .into(&[BY_EXTENSION.table(), EXTENSION_OF.table()])
    .clearing(&[BY_EXTENSION.table(), EXTENSION_OF.table(), DATED_TO.table()]),
    Move::new("the head on its lines", |ctx, after| {
        let next = crate::hold::hold_next(ctx, moves::cursor(after)?)?;
        Ok(next.map(|folder| abi::encode(&folder)))
    }),
    Move::new("files that lost a chunk let go", |ctx, after| {
        Ok(moves::clear(ctx, LOST, after, 200))
    })
    .out_of(LOST),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
