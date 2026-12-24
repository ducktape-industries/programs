//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::{Migrating, Op};

const PAGE: u32 = abi::role::halo::MAX_PAGE;

pub(crate) const MOVES: &[Move] = &[
    Move {
        name: "offers and runs",
        page: |ctx, after| {
            let from = moves::cursor(after)?;
            let from = from.unwrap_or(Migrating::Offers { after: None });
            let next = crate::migrate::page(ctx, from, PAGE)?;
            let next = next.filter(|next| *next != Migrating::Cancelled);
            Ok(next.map(|next| abi::encode(&next)))
        },
    },
    Move {
        name: "cancelled runs that waited for their node",
        page: |ctx, _| Ok(moves::more(crate::migrate::cancelled_page(ctx, PAGE)?)),
    },
    Move {
        name: "offers by toolchain",
        page: |ctx, _| {
            let whole = crate::note_offerings(ctx, u64::from(PAGE))?;
            Ok(moves::more(!whole))
        },
    },
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
