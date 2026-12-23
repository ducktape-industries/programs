//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::Op;
use crate::state::WATCHERS;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "files by extension",
        page: |ctx, _| Ok(moves::more(crate::extensions::index_page(ctx, 50)?)),
    },
    Move {
        name: "watches let go",
        page: |ctx, _| Ok(moves::clear(ctx, WATCHERS.prefix(), 200)),
    },
    Move {
        name: "the head on its lines",
        page: |ctx, after| {
            let next = crate::hold::hold_page(ctx, moves::cursor(after)?)?;
            Ok(next.map(|folder| abi::encode(&folder)))
        },
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
