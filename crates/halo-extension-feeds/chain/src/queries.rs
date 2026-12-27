//! What feeds answers: each feed and how it stands, its things in the order they moved or take
//! place, the recipes, and what its links are called, stand at and end with.
use ::program::{Error, QueryCtx, Range, invalid};
use abi::open::Open;
use store::Listing;
use store::ends::WaitEnd;
use store::standings::{Stage, Standing, Tone};

use crate::landing::thing_at;
use crate::recipes::for_address;
use crate::state::{AHEAD, FEEDS, LOOKS, MOVED, NUMBERS, RECIPES, SAMPLES, THINGS};
use crate::{
    Card, Feed, FeedId, Held, PageRequest, PageResponse, Query, Reply, Thing, known, recipe,
};

const KNOWN_AT_ONCE: usize = 100;

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Feeds { page } => Reply::Feeds(feeds(ctx, &page)?.map(Open::from)),
        Query::Feed { feed } => {
            let feed = FEEDS.get(ctx, &feed)?;
            Reply::Feed(
                feed.map(|feed| card(ctx, feed).map(Open::from))
                    .transpose()?,
            )
        }
        Query::Sample { feed } => Reply::Sample(SAMPLES.get(ctx, &feed)?.map(Open::from)),
        Query::Things { feed, page } => Reply::Things(newest(ctx, feed, &page)?),
        Query::Moved { feed, since, page } => Reply::Things(moved(ctx, feed, since, &page)?),
        Query::Ahead { feed, from, page } => Reply::Things(ahead(ctx, feed, from, &page)?),
        Query::Thing { feed, n } => Reply::Thing(thing_at(ctx, feed, n)?.map(Open::from)),
        Query::Known { feed, ids } => Reply::Known(held(ctx, feed, ids)?),
        Query::Recipes { page } => {
            let listed = RECIPES.range(ctx, &page)?;
            Reply::Recipes(listed.map(|(_, taught)| Open::from(taught)))
        }
        Query::Fits { address } => {
            let found = for_address(ctx, &recipe::spelled(&address), None)?;
            Reply::Fits(found.recipe.map(Open::from))
        }
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
        Query::LinkStandings(ask) => {
            let standing = |path: &[String]| standing(ctx, path);
            Reply::LinkStandings(store::standings::answer(ctx, ask, standing)?)
        }
        Query::LinkEnds(ask) => {
            Reply::LinkEnds(store::ends::answer(ctx, ask, |path| end(ctx, path))?)
        }
        Query::Common => {
            let services = known::services().into_iter();
            Reply::Common(services.map(Open::from).collect())
        }
    })
}

fn card(ctx: &QueryCtx, feed: Feed) -> Result<Card, Error> {
    let look = LOOKS.get(ctx, &feed.id)?;
    Ok(Card { feed, look })
}

fn backwards(whole: Range, listing: &Listing) -> Range {
    let answered_from = listing.after().map(<[u8]>::to_vec);
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    Range::new(whole.start, answered_from.or(whole.end))
        .reverse()
        .limit(one_more_says_if_a_page_follows)
}

fn forwards(start: Vec<u8>, whole: Range, listing: &Listing) -> Range {
    let mut scan = listing.scan_ahead(&whole.start);
    scan.start = scan.start.max(start);
    scan.end = whole.end;
    scan
}

fn feeds(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Card>, Error> {
    let listing = page.listing(ctx, FEEDS.key(&()))?;
    let rows = FEEDS.scan(ctx, backwards(FEEDS.prefix_of(&()), &listing))?;
    let rows = rows.into_iter().map(|(id, feed)| (FEEDS.key(&id), feed));
    listing
        .reply_descending(rows)
        .try_map(|feed| card(ctx, feed))
}

fn each(
    ctx: &QueryCtx,
    feed: FeedId,
    numbers: PageResponse<u64>,
) -> Result<PageResponse<Open<Held>>, Error> {
    let there = FEEDS.has(ctx, &feed);
    let mut held = Vec::new();
    for n in &numbers.items {
        let thing = THINGS.get(ctx, &(feed, *n))?.filter(|_| there);
        held.extend(thing.map(Open::from));
    }
    Ok(PageResponse {
        height: numbers.height,
        items: held,
        next: numbers.next.filter(|_| there),
    })
}

fn newest(
    ctx: &QueryCtx,
    feed: FeedId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Held>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("things", feed)))?;
    let rows = MOVED.scan(ctx, backwards(MOVED.prefix_of(&feed), &listing))?;
    let rows = rows.into_iter().map(|(at, n)| (MOVED.key(&at), n));
    each(ctx, feed, listing.reply_descending(rows))
}

fn moved(
    ctx: &QueryCtx,
    feed: FeedId,
    since: u64,
    page: &PageRequest,
) -> Result<PageResponse<Open<Held>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("moved", feed, since)))?;
    let start = MOVED.key(&(feed, since.saturating_add(1)));
    let rows = MOVED.scan(ctx, forwards(start, MOVED.prefix_of(&feed), &listing))?;
    let rows = rows.into_iter().map(|(at, n)| (MOVED.key(&at), n));
    each(ctx, feed, listing.reply(rows))
}

fn ahead(
    ctx: &QueryCtx,
    feed: FeedId,
    from: u64,
    page: &PageRequest,
) -> Result<PageResponse<Open<Held>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("ahead", feed, from)))?;
    let start = AHEAD.key(&(feed, from));
    let rows = AHEAD.scan(ctx, forwards(start, AHEAD.prefix_of(&feed), &listing))?;
    let rows = rows.into_iter().map(|at| (AHEAD.key(&at), at.2));
    each(ctx, feed, listing.reply(rows))
}

fn held(ctx: &QueryCtx, feed: FeedId, ids: Vec<String>) -> Result<Vec<Option<Open<Thing>>>, Error> {
    if ids.len() > KNOWN_AT_ONCE {
        return Err(invalid(format!(
            "Known answers at most {KNOWN_AT_ONCE} ids at once, and {} were named",
            ids.len()
        )));
    }
    let known = |id: String| {
        let Some(n) = NUMBERS.get(ctx, &(feed, id))? else {
            return Ok(None);
        };
        let held = THINGS.get(ctx, &(feed, n))?;
        Ok(held.map(|held| Open::from(held.thing)))
    };
    ids.into_iter().map(known).collect()
}

fn number(part: &str) -> Option<u64> {
    let number = part.parse::<u64>().ok()?;
    (number.to_string() == part).then_some(number)
}

fn thing_named(ctx: &QueryCtx, path: &[String]) -> Result<Option<Held>, Error> {
    let [feed, n] = path else {
        return Ok(None);
    };
    match number(feed).zip(number(n)) {
        Some((feed, n)) => thing_at(ctx, feed, n),
        None => Ok(None),
    }
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    if let [feed] = path {
        let feed = number(feed).map(|id| FEEDS.get(ctx, &id)).transpose()?;
        return Ok(feed.flatten().map(|feed| feed.name));
    }
    let held = thing_named(ctx, path)?;
    Ok(held.map(|held| held.thing.called().to_owned()))
}

fn over(held: &Held) -> Option<String> {
    let word = match held.thing.state.as_str() {
        "" => "over",
        state => state,
    };
    held.thing.over.then(|| word.to_owned())
}

fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let held = thing_named(ctx, path)?;
    Ok(held.and_then(|held| {
        let word = over(&held)?;
        let stage = Stage::Over {
            word,
            tone: Tone::Quiet,
        };
        Some(Standing {
            stage,
            since: held.time,
        })
    }))
}

fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let held = thing_named(ctx, path)?;
    Ok(held.map(|held| match over(&held) {
        Some(text) => WaitEnd::Came { text },
        None => WaitEnd::Comes,
    }))
}
