//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Ctx, Error, ExecCtx};
use moves::Move;

use crate::may_read::EVERYONES;
use crate::migrate::{OFFERED, Stage};
use crate::{OFFERING, OFFERING_NOTED, Op, ROOM_OF, Reads, TAKES_SINCE};

const PAGE: u32 = abi::role::halo::MAX_PAGE;

pub(crate) const MOVES: &[Move] = &[
    Move::new("the block from which no offer is needed", |ctx, _| {
        TAKES_SINCE.put(ctx, &ctx.env().height);
        Ok(None)
    })
    .into(&[TAKES_SINCE.table()])
    .part_of_landing(),
    Move::new(
        "what the runs of a network that ran before read",
        |ctx, _| {
            if EVERYONES.get(ctx)?.is_none() {
                EVERYONES.put(ctx, &Some(Reads::Everything));
            }
            Ok(None)
        },
    )
    .into(&[EVERYONES.table()])
    .part_of_landing(),
    Move::new("offers and runs", |ctx, after| {
        let from = moves::cursor(after)?;
        let from = from.unwrap_or(Stage::Offers { after: None });
        let next = crate::migrate::page(ctx, from, PAGE)?;
        Ok(next.map(|next| abi::encode(&next)))
    })
    .out_of(&[OFFERED.prefix()]),
    Move::new("cancelled runs that waited for their node", |ctx, _| {
        Ok(moves::more(crate::migrate::still_stopping(ctx)?))
    }),
    Move::new("checks run in words nobody hears ended", |ctx, _| {
        Ok(moves::more(crate::migrate::unheard_checks(ctx, PAGE)?))
    }),
    Move::new("offers by toolchain", |ctx, _| {
        let whole = crate::note_offerings(ctx, u64::from(PAGE))?;
        Ok(moves::more(!whole))
    })
    .whole_at(OFFERING_NOTED.table(), |ctx| OFFERING_NOTED.begun(ctx))
    .refilling(&[OFFERING.table()]),
    Move::new("nodes by places free", |ctx, after| {
        let kept = ROOM_OF.batch(ctx, moves::row(after).as_deref(), u64::from(PAGE))?;
        for (node, _) in &kept.rows {
            crate::seat(ctx, node)?;
        }
        Ok(kept.next)
    }),
    Move::new("CPU time that was added more than once", |ctx, after| {
        crate::used::adds_up_anew(ctx, moves::row(after).as_deref(), u64::from(PAGE))
    }),
    Move::new("since when runs wait", |_, _| Ok(None)).clearing(&[
        crate::waiting::JOINED.table(),
        crate::waiting::BY_TIME.table(),
    ]),
];

pub(crate) async fn carried_on(ctx: &Ctx) -> Result<(), Error> {
    crate::migrate::end_stopping(ctx, PAGE).await?;
    carry_on(ctx)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
