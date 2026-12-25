//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;
use notifications_contract::tables::NOTICES;

use crate::Op;
use crate::rules::{index_notices_page, index_page};
use crate::state::{LIVE, LIVE_NOTICES, LIVE_WALK, NOTICE_WALK, NOTICES_SINCE};

pub(crate) const MOVES: &[Move] = &[
    Move::new("relations by account", |ctx, _| {
        Ok(moves::more(!index_page(ctx, 500)?))
    })
    .whole_at(LIVE_WALK.table())
    .refilling(&[LIVE.table()]),
    Move::new("notices", |ctx, _| {
        Ok(moves::more(!index_notices_page(ctx, 500)?))
    })
    .into(&[NOTICES.table(), LIVE_NOTICES.table()])
    .whole_at(NOTICE_WALK.table())
    .clearing(&[NOTICES_SINCE.table(), LIVE_NOTICES.table()]),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
