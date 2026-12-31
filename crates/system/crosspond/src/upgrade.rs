//! What an upgrade does before anyone meets the new code: the rows earlier builds kept are brought to
//! what this one reads, a page a run.
use ::program::{Error, ExecCtx};
use moves::Move;

pub(crate) mod by_network;

use crate::Op;
use crate::called::call_older;
use crate::rules::closing::end_older;
use crate::rules::{note_open_links, take_home};
use crate::state::{BY_CALLED, CALLED_HERE, CALLED_WHOLE, OPEN_NOTED, OPEN_TO};

pub(crate) const MOVES: &[Move] = &[
    Move::new("open links by network", |ctx, _| {
        Ok(moves::more(!note_open_links(ctx, 100)?))
    })
    .whole_at(OPEN_NOTED.table(), |ctx| OPEN_NOTED.begun(ctx))
    .refilling(&[OPEN_TO.table()]),
    Move::new("the id its genesis block gives", |ctx, _| {
        take_home(ctx)?;
        Ok(moves::more(false))
    }),
    Move::new("what each linked network is called here", |ctx, _| {
        Ok(moves::more(!call_older(ctx, 100)?))
    })
    .whole_at(CALLED_WHOLE.table(), |ctx| CALLED_WHOLE.begun(ctx))
    .refilling(&[CALLED_HERE.table(), BY_CALLED.table()]),
    Move::new("requests served let go", |ctx, after| {
        Ok(moves::clear(ctx, &["served/", "servings/"], after, 200))
    })
    .out_of(&["served/", "servings/"]),
    Move::new("links closed with no row that says so", |ctx, after| {
        end_older(ctx, after, 20)
    }),
    Move::new("what each network may use, by its id", |ctx, _| {
        by_network::moved(ctx)?;
        Ok(moves::more(false))
    })
    .part_of_landing()
    .out_of(by_network::OLDER),
];

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    moves::carry_on(ctx, MOVES, &Op::CarryOn)
}
