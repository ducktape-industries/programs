//! The newest quickchat each account opened with an agent becomes the one it has going. Whoever
//! keeps conversations learns that quickchat now hears the writes in an untitled one.
use ::program::{Error, ExecCtx};
use messaging_trait::News;
use moves::Move;

use crate::rules::note_going_page;
use crate::state::{GOING, QUICKCHATS};
use crate::{Op, resource};

const ASKS: &[&str] = &[messaging_trait::NAME];

pub(crate) const MOVES: &[Move] = &[
    Move::new("quickchats going with each agent", |ctx, after| {
        note_going_page(ctx, after.as_deref(), 100)
    })
    .into(&[GOING.table()]),
    Move::new(
        "untitled quickchats heard for their first words",
        |ctx, after| {
            let page = QUICKCHATS.batch(ctx, after.as_deref(), 25)?;
            for (id, row) in page.rows {
                if row.title.is_none() {
                    let at = resource(ctx.env().program.as_str(), id);
                    messaging_trait::try_changed(ctx, at, News::Access);
                }
            }
            Ok(page.next)
        },
    ),
];

pub(crate) fn upgraded(ctx: &ExecCtx) -> Result<(), Error> {
    moves::land(ctx, ASKS, &Op::CarryOn, work)
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::after_landing(ctx, ASKS, &Op::CarryOn, work)
}

fn work(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
