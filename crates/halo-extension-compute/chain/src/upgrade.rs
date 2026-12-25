//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

use crate::migrate::OFFERED;
use crate::{Migrating, OFFERING, OFFERING_NOTED, Op, ROOM_OF};

const PAGE: u32 = abi::role::halo::MAX_PAGE;

pub(crate) const MOVES: &[Move] = &[
    Move::new("offers and runs", |ctx, after| {
        let from = moves::cursor(after)?;
        let from = from.unwrap_or(Migrating::Offers { after: None });
        let next = crate::migrate::page(ctx, from, PAGE)?;
        let next = next.filter(|next| *next != Migrating::Cancelled);
        Ok(next.map(|next| abi::encode(&next)))
    })
    .out_of(&[OFFERED.prefix()]),
    Move::new("cancelled runs that waited for their node", |ctx, _| {
        Ok(moves::more(crate::migrate::cancelled_page(ctx, PAGE)?))
    }),
    Move::new("offers by toolchain", |ctx, _| {
        let whole = crate::note_offerings(ctx, u64::from(PAGE))?;
        Ok(moves::more(!whole))
    })
    .whole_at(OFFERING_NOTED.table())
    .refilling(&[OFFERING.table()]),
    Move::new("nodes by places free", |ctx, after| {
        let kept = ROOM_OF.batch(ctx, moves::row(after).as_deref(), u64::from(PAGE))?;
        for (node, _) in &kept.rows {
            crate::seat(ctx, node)?;
        }
        Ok(kept.next)
    }),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
