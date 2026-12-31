//! What feeds takes away a page a run, in the network's one line of work nobody waits for: the entries of
//! feeds nobody follows any more, and the rows of the feeds before these, which read calendars and any
//! page by a recipe on somebody's computer.
use ::program::{Error, ExecCtx, Range};
use moves::Move;
use scheduler_role::again_in_turn;

use crate::state::{
    CALLED, DATED, DATES, DAYS, ENDED, ENTRIES, FEEDS, FeedId, KNOWN, LATEST, STANDS, TITLES,
};
use crate::{Op, PageRequest, REMOVED, dated, telling};

const PAGE: u64 = 200;

const BEFORE: &[&str] = &[
    "last", "feeds/", "samples/", "leaving/", "looked", "looks/", "handed/", "holds/", "things/",
    "numbers/", "moved/", "ahead/", "told/", "news/", "recipes/", "at-host/",
];

pub(crate) const MOVES: &[Move] = &[
    Move::new(
        "feeds read on a computer of the network let go",
        |ctx, after| Ok(moves::clear(ctx, BEFORE, after, PAGE)),
    )
    .out_of(BEFORE),
    Move::new("entries with a date filed under their days", file_a_page).refilling(&[
        DATED.table(),
        DATES.table(),
        DAYS.table(),
    ]),
];

/// Files what is kept whole, and has the next look at each feed bring the rest: when an entry ends, and those
/// whose words went, stand only in the page itself.
fn file_a_page(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    if after.is_none() {
        read_whole(ctx)?;
    }
    let page = ENTRIES.range(ctx, &PageRequest::resume(after, PAGE))?;
    for ((feed, n), entry) in page.items {
        let at = (feed, n);
        let stands = STANDS.get(ctx, &at)?.map(|stood| stood.stands);
        let stands = stands.filter(|stands| stands.state != REMOVED);
        let date = stands.and_then(|stands| stands.at);
        let date = date.and_then(|at| dated::date(&entry.id, &entry.head.title, &at, None));
        if date.is_some() && !DATES.has(ctx, &at) {
            dated::file(ctx, feed, n, date)?;
        }
    }
    Ok(page.next)
}

/// A server that is told what its page is known by says nothing of one that is as it was.
fn read_whole(ctx: &ExecCtx) -> Result<(), Error> {
    for (id, mut row) in FEEDS.all(ctx)? {
        if row.tag.take().is_some() {
            FEEDS.put(ctx, &id, &row);
        }
    }
    Ok(())
}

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
        DATES.prefix_of(&feed),
        DAYS.prefix_of(&feed),
    ];
    if !of_the_feed.into_iter().any(goes_on) {
        ENDED.remove(ctx, &feed);
        CALLED.remove(ctx, &feed);
        DATED.remove(ctx, &feed);
        TITLES.remove(ctx, &feed);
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
