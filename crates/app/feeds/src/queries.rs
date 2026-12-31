//! What feeds answers: the feeds and how each stands, what came of them, and what a link to one is called
//! and waits for.
use ::program::{Error, QueryCtx, Range};
use abi::open::{Later, Open};
use store::Listing;
use store::ends::WaitEnd;
use store::standings::Standing;

use crate::following::below;
use crate::outside::asked;
use crate::state::{
    COUNTED, ENTRIES, EntryRow, FEEDS, FOUND, FeedId, FeedRow, HANDED_IN, LATE, LATEST, MOVES,
    NAMED, SAMPLES, STANDS, followed, named, quiet_since,
};
use crate::{Entry, Feed, Headline, PageRequest, PageResponse, Path, Query, Reply, Stands, when};

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Feeds { under, page } => Reply::Feeds(feeds(ctx, under, &page)?),
        Query::Behind { page } => Reply::Feeds(behind(ctx, &page)?),
        Query::Feed { name } => {
            let feed = named(ctx, &name)?.map(|row| shown(ctx, row));
            Reply::Feed(feed.transpose()?.map(Open::from))
        }
        Query::Entries { name, page } => Reply::Headlines(entries(ctx, &name, &page)?),
        Query::Since { name, n, page } => Reply::Headlines(since(ctx, &name, n, &page)?),
        Query::Entry { name, n } => {
            let entry = entry(ctx, &name, n)?.map(|(_, entry)| entry);
            Reply::Entry(entry.map(Open::from))
        }
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
        Query::LinkEnds(ask) => {
            Reply::LinkEnds(store::ends::answer(ctx, ask, |path| end(ctx, path))?)
        }
        Query::Latest { name, page } => Reply::Headlines(latest(ctx, &name, &page)?),
        Query::Ahead { name, page } => Reply::Headlines(ahead(ctx, &name, &page)?),
        Query::Thing { address } => Reply::Thing(asked::whole(ctx, &address)?.map(Open::from)),
        Query::Linked { address, page } => Reply::Linked(asked::linked(ctx, &address, &page)?),
        Query::LinkStandings(ask) => {
            let standing = |path: &[String]| standing(ctx, path);
            Reply::LinkStandings(store::standings::answer(ctx, ask, standing)?)
        }
        Query::LinksFound(ask) => {
            let found = |typed: &str, page: PageRequest| asked::found(ctx, typed, &page);
            Reply::LinksFound(store::found::answer(ctx, ask, found)?)
        }
    })
}

fn shown(ctx: &QueryCtx, row: FeedRow) -> Result<Feed, Error> {
    let counted = COUNTED.get(ctx, &row.name)?.unwrap_or_default();
    let newest = ENTRIES.has(ctx, &(row.id, counted.entries));
    let quiet = quiet_since(ctx, &row)?.map(|since| ctx.env().time.saturating_sub(since));
    Ok(Feed {
        moved: Later(MOVES.get(ctx, &row.name)?.unwrap_or_default()),
        found: Later(FOUND.get(ctx, &row.id)?),
        sample: Later(SAMPLES.has(ctx, &row.id)),
        handed_in: Later(HANDED_IN.get(ctx, &row.id)?),
        behind: quiet.map_or(0, |quiet| quiet / row.between().max(1)),
        name: row.name,
        url: row.url,
        how: row.how,
        every: row.every,
        by: row.by,
        followed: row.followed,
        came: counted.came,
        newest: newest.then_some(counted.entries),
        read: row.read,
        next: row.next,
        trouble: row.trouble,
        overflowed: row.overflowed,
    })
}

fn stands(ctx: &QueryCtx, id: FeedId) -> Result<Option<Open<Feed>>, Error> {
    let row = FEEDS.get(ctx, &id)?;
    let feed = row.map(|row| shown(ctx, row)).transpose()?;
    Ok(feed.map(Open::from))
}

fn each_stands(
    ctx: &QueryCtx,
    page: PageResponse<FeedId>,
) -> Result<PageResponse<Open<Feed>>, Error> {
    let page = page.try_map(|id| stands(ctx, id))?;
    Ok(page.filter_map(|feed| feed))
}

/// A feed's name is never the path above another, so what is at or below a path is that one feed or
/// those below it.
fn feeds(
    ctx: &QueryCtx,
    under: Option<String>,
    page: &PageRequest,
) -> Result<PageResponse<Open<Feed>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("feeds", &under)))?;
    let range = match &under {
        None => NAMED.prefix_of(&()),
        Some(name) if NAMED.has(ctx, name) => NAMED.prefix_of(name),
        Some(path) => below(path),
    };
    let named = NAMED.scan(ctx, onwards(range, &listing))?;
    let rows = named.into_iter().map(|(name, id)| (NAMED.key(&name), id));
    each_stands(ctx, listing.reply(rows))
}

fn behind(ctx: &QueryCtx, page: &PageRequest) -> Result<PageResponse<Open<Feed>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&"behind"))?;
    let whole = LATE.prefix_of(&());
    let up_to_now = Range::new(whole.start, Some(LATE.key(&(ctx.env().time + 1))));
    let late = LATE.scan(ctx, onwards(up_to_now, &listing))?;
    let rows = late.into_iter().map(|at| (LATE.key(&at), at.1));
    each_stands(ctx, listing.reply(rows))
}

fn onwards(whole: Range, listing: &Listing) -> Range {
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    let left = match listing.after() {
        Some(after) => whole.after(after),
        None => whole,
    };
    left.limit(one_more_says_if_a_page_follows)
}

fn backwards(whole: Range, listing: &Listing) -> Range {
    let answered_from = listing.after().map(<[u8]>::to_vec);
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    Range::new(whole.start, answered_from.or(whole.end))
        .reverse()
        .limit(one_more_says_if_a_page_follows)
}

type Headlines = PageResponse<Open<Headline>>;
/// A headline and the key a page of them goes on from.
type Keyed = (Vec<u8>, Open<Headline>);

fn stands_now(ctx: &QueryCtx, at: &(FeedId, u64)) -> Result<Option<Stands>, Error> {
    Ok(STANDS.get(ctx, at)?.map(|stood| stood.stands))
}

fn heads(ctx: &QueryCtx, rows: Vec<((FeedId, u64), EntryRow)>) -> Result<Vec<Keyed>, Error> {
    let head = |(at, entry): ((FeedId, u64), EntryRow)| {
        let head = entry.head.standing(stands_now(ctx, &at)?);
        Ok((ENTRIES.key(&at), Open::from(head)))
    };
    rows.into_iter().map(head).collect()
}

fn entries(ctx: &QueryCtx, name: &str, page: &PageRequest) -> Result<Headlines, Error> {
    let feed = followed(ctx, name)?.id;
    let listing = page.listing(ctx, PageRequest::scope_of(&("entries", feed)))?;
    let rows = ENTRIES.scan(ctx, backwards(ENTRIES.prefix_of(&feed), &listing))?;
    Ok(listing.reply_descending(heads(ctx, rows)?))
}

fn head(ctx: &QueryCtx, at: &(FeedId, u64)) -> Result<Option<Open<Headline>>, Error> {
    let stands = stands_now(ctx, at)?;
    let entry = ENTRIES.get(ctx, at)?;
    Ok(entry.map(|entry| Open::from(entry.head.standing(stands))))
}

/// Where no entry of a feed stands any way, each only ever came.
fn latest(ctx: &QueryCtx, name: &str, page: &PageRequest) -> Result<Headlines, Error> {
    let feed = followed(ctx, name)?.id;
    let whole = LATEST.prefix_of(&feed);
    if LATEST
        .scan(ctx, LATEST.prefix_of(&feed).limit(1))?
        .is_empty()
    {
        return entries(ctx, name, page);
    }
    let listing = page.listing(ctx, PageRequest::scope_of(&("latest", feed)))?;
    let steps = LATEST.scan(ctx, backwards(whole, &listing))?;
    let head = |step: (FeedId, u64, u64)| {
        let head = head(ctx, &(feed, step.2))?;
        Ok(head.map(|head| (LATEST.key(&step), head)))
    };
    let heads: Result<Vec<_>, Error> = steps.into_iter().map(head).collect();
    Ok(listing.reply_descending(heads?.into_iter().flatten()))
}

/// No order by date is kept for what is still to come: a feed keeps 500 entries whole at the most, and each
/// of those is asked for its date.
fn ahead(ctx: &QueryCtx, name: &str, page: &PageRequest) -> Result<Headlines, Error> {
    let feed = followed(ctx, name)?.id;
    let listing = page.listing(ctx, PageRequest::scope_of(&("ahead", feed)))?;
    let mut to_come = Vec::new();
    for (_, _, n) in LATEST.scan(ctx, LATEST.prefix_of(&feed))? {
        let stands = stands_now(ctx, &(feed, n))?.filter(|stands| !stands.over);
        let at = stands.and_then(|stands| stands.at);
        if let Some((repeats, at)) = at.and_then(|at| when::to_come(&at, ctx.env().time)) {
            let place = [
                &[u8::from(repeats)][..],
                &at.to_be_bytes(),
                &n.to_be_bytes(),
            ];
            to_come.push((place.concat(), n));
        }
    }
    to_come.sort();
    let page = listing.reply(to_come);
    let page = page.try_map(|n| head(ctx, &(feed, n)))?;
    Ok(page.filter_map(|head| head))
}

fn since(ctx: &QueryCtx, name: &str, n: u64, page: &PageRequest) -> Result<Headlines, Error> {
    let feed = followed(ctx, name)?.id;
    let listing = page.listing(ctx, PageRequest::scope_of(&("since", feed, n)))?;
    let after = ENTRIES.prefix_of(&feed).after(ENTRIES.key(&(feed, n)));
    let rows = ENTRIES.scan(ctx, onwards(after, &listing))?;
    Ok(listing.reply(heads(ctx, rows)?))
}

fn entry(ctx: &QueryCtx, name: &str, n: u64) -> Result<Option<(FeedRow, Entry)>, Error> {
    let Some(row) = named(ctx, name)? else {
        return Ok(None);
    };
    let at = (row.id, n);
    let entry = ENTRIES.get(ctx, &at)?;
    let stands = stands_now(ctx, &at)?;
    Ok(entry.map(|entry| (row, entry.standing(stands))))
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    Ok(match Path::read(path) {
        Path::Feeds => None,
        Path::Thing(path) => asked::label(ctx, path)?,
        Path::Entry { feed, n } => entry(ctx, &feed, n)?.map(|(_, entry)| entry.head.title),
        Path::Feed(name) => holds_feeds(ctx, &name)?.then_some(name),
    })
}

/// How a thing or an entry stands, where its source says so. A feed goes on for as long as it is followed.
fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    Ok(match Path::read(path) {
        Path::Feeds | Path::Feed(_) => None,
        Path::Thing(path) => asked::stage(ctx, path)?,
        Path::Entry { feed, n } => {
            let head = entry(ctx, &feed, n)?.map(|(_, entry)| entry.head);
            head.and_then(|head| {
                let stands = head.stands.0?;
                let says_how = stands.over || stands.is_open();
                says_how.then(|| asked::stage_of(&stands, head.came))
            })
        }
    })
}

/// Whether a feed has this name, or one below it.
fn holds_feeds(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    let is_one = NAMED.has(ctx, &name.to_owned());
    Ok(is_one || !NAMED.scan(ctx, below(name).limit(1))?.is_empty())
}

/// At feeds itself, at a feed and at a path above several something comes for as long as somebody
/// follows one there, and at an entry that is open, that it is over. Nothing is told of a sample's.
fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let (feed, n) = match Path::read(path) {
        Path::Feeds => return Ok(Some(WaitEnd::Comes)),
        Path::Feed(name) => return Ok(holds_feeds(ctx, &name)?.then_some(WaitEnd::Comes)),
        Path::Thing(path) => return asked::end(ctx, path),
        Path::Entry { feed, n } => (feed, n),
    };
    let Some((row, Entry { head, .. })) = entry(ctx, &feed, n)? else {
        return Ok(None);
    };
    let is_open = head.stands.0.is_some_and(|stands| stands.is_open());
    Ok(match (is_open, row.read) {
        (true, Some(_)) => Some(WaitEnd::Comes),
        (true, None) => None,
        (false, _) => Some(WaitEnd::Came { text: head.title }),
    })
}
