//! What feeds takes away a page a run, in the network's one line of work nobody waits for: the entries of
//! feeds nobody follows any more, and the rows of the feeds before these, which read calendars and any
//! page by a recipe on somebody's computer.
use ::program::{Error, ExecCtx, Range};
use moves::Move;
use scheduler_contract::again_in_turn;

use crate::state::{CALLED, ENDED, ENTRIES, FeedId, KNOWN, LATEST, STANDS};
use crate::{Op, telling};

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
    if let_go_of_the_open(ctx, feed)? {
        return go_on(ctx);
    }
    let goes_on = |range: Range| moves::clear_range(ctx, range, None, PAGE).is_some();
    let of_the_feed = [
        ENTRIES.prefix_of(&feed),
        LATEST.prefix_of(&feed),
        KNOWN.prefix_of(&feed),
    ];
    if !of_the_feed.into_iter().any(goes_on) {
        ENDED.remove(ctx, &feed);
        CALLED.remove(ctx, &feed);
    }
    go_on(ctx)
}

/// Takes a page away of how entries stood, and tells whoever waits at one that was still open. Answers
/// whether there was anything.
fn let_go_of_the_open(ctx: &ExecCtx, feed: FeedId) -> Result<bool, Error> {
    let Some(name) = CALLED.get(ctx, &feed)? else {
        return Ok(false);
    };
    let page = STANDS.scan(ctx, STANDS.prefix_of(&feed).limit(PAGE))?;
    for ((_, n), stood) in &page {
        if stood.stands.is_open() {
            telling::heard_no_more(ctx, &name, *n)?;
        }
        STANDS.remove(ctx, &(feed, *n));
    }
    Ok(!page.is_empty())
}

pub(crate) fn go_on(ctx: &ExecCtx) -> Result<(), Error> {
    if first_ended(ctx)?.is_some() {
        again_in_turn(ctx, &Op::CarryOn);
    }
    Ok(())
}
