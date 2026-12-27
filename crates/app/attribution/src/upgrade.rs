//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;
use notifications_contract::tables::NOTICES;

use crate::Op;
use crate::rules::index_notices_page;
use crate::state::{LIVE_NOTICES, NOTICE_WALK, NOTICES_SINCE, Walk};

// Each account's changes and what it held of them, which its notices answer.
const CHANGES_BY_ACCOUNT: &[&str] = &["to/", "live/", "live-walk"];

pub(crate) const MOVES: &[Move] = &[
    Move::new("notices", |ctx, _| {
        Ok(moves::more(!index_notices_page(ctx, 100)?))
    })
    .into(&[NOTICES.table(), LIVE_NOTICES.table()])
    .whole_at(NOTICE_WALK.table(), |ctx| NOTICE_WALK.put(ctx, &Walk::Done))
    .clearing(&[NOTICES_SINCE.table(), LIVE_NOTICES.table()]),
    Move::new("changes by account let go", |ctx, after| {
        Ok(moves::clear(ctx, CHANGES_BY_ACCOUNT, after, 100))
    })
    .out_of(CHANGES_BY_ACCOUNT),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
