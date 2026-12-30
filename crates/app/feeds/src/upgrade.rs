//! What feeds takes away a page a run, in the network's one line of work nobody waits for: the entries of
//! feeds nobody follows any more, and the rows of the feeds before these, which read calendars and any
//! page by a recipe on somebody's computer.
use ::program::{Error, ExecCtx, Range};
use moves::Move;
use scheduler_contract::again_in_turn;

use crate::Op;
use crate::state::{ENDED, ENTRIES, FeedId, KNOWN};

const PAGE: u64 = 200;

const BEFORE: &[&str] = &[
    "last", "feeds/", "samples/", "leaving/", "looked", "looks/", "handed/", "holds/", "things/",
    "numbers/", "moved/", "ahead/", "told/", "news/", "recipes/", "at-host/",
];

pub(crate) const MOVES: &[Move] = &[Move::new(
    "feeds read on a computer of the network let go",
    |ctx, after| Ok(moves::clear(ctx, BEFORE, after, PAGE)),
)
.out_of(BEFORE)];

fn first_ended(ctx: &ExecCtx) -> Result<Option<FeedId>, Error> {
    Ok(ENDED.scan(ctx, ENDED.prefix_of(&()).limit(1))?.pop())
}

pub(crate) fn carry_on(ctx: &ExecCtx) -> Result<(), Error> {
    let Some(feed) = first_ended(ctx)? else {
        return Ok(());
    };
    let goes_on = |range: Range| moves::clear_range(ctx, range, None, PAGE).is_some();
    let is_cleared = !goes_on(ENTRIES.prefix_of(&feed)) && !goes_on(KNOWN.prefix_of(&feed));
    if is_cleared {
        ENDED.remove(ctx, &feed);
    }
    go_on(ctx)
}

pub(crate) fn go_on(ctx: &ExecCtx) -> Result<(), Error> {
    if first_ended(ctx)?.is_some() {
        again_in_turn(ctx, &Op::CarryOn);
    }
    Ok(())
}
