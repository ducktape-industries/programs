//! What feeds answers: the feeds and how each stands, what came of them, and what a link to one is called
//! and waits for.
use ::program::{Error, QueryCtx, Range};
use abi::open::Open;
use store::Listing;
use store::ends::WaitEnd;

use crate::following::below;
use crate::state::{COUNTED, ENTRIES, FEEDS, FeedId, FeedRow, LATE, NAMED, followed, named};
use crate::{Entry, Feed, Headline, PageRequest, PageResponse, Query, Reply};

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
        Query::Entry { name, n } => Reply::Entry(entry(ctx, &name, n)?.map(Open::from)),
        Query::LinkPreviews(ask) => {
            Reply::LinkPreviews(store::labels::answer(ctx, ask, |path| label(ctx, path))?)
        }
        Query::LinkEnds(ask) => {
            Reply::LinkEnds(store::ends::answer(ctx, ask, |path| end(ctx, path))?)
        }
    })
}

fn shown(ctx: &QueryCtx, row: FeedRow) -> Result<Feed, Error> {
    let counted = COUNTED.get(ctx, &row.name)?.unwrap_or_default();
    let newest = ENTRIES.has(ctx, &(row.id, counted.entries));
    Ok(Feed {
        behind: row.behind(ctx.env().time),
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

fn heads(rows: Vec<((FeedId, u64), Entry)>) -> impl Iterator<Item = (Vec<u8>, Open<Headline>)> {
    let each = rows.into_iter();
    each.map(|(at, entry)| (ENTRIES.key(&at), Open::from(entry.head)))
}

type Headlines = PageResponse<Open<Headline>>;

fn entries(ctx: &QueryCtx, name: &str, page: &PageRequest) -> Result<Headlines, Error> {
    let feed = followed(ctx, name)?.id;
    let listing = page.listing(ctx, PageRequest::scope_of(&("entries", feed)))?;
    let rows = ENTRIES.scan(ctx, backwards(ENTRIES.prefix_of(&feed), &listing))?;
    Ok(listing.reply_descending(heads(rows)))
}

fn since(ctx: &QueryCtx, name: &str, n: u64, page: &PageRequest) -> Result<Headlines, Error> {
    let feed = followed(ctx, name)?.id;
    let listing = page.listing(ctx, PageRequest::scope_of(&("since", feed, n)))?;
    let after = ENTRIES.prefix_of(&feed).after(ENTRIES.key(&(feed, n)));
    let rows = ENTRIES.scan(ctx, onwards(after, &listing))?;
    Ok(listing.reply(heads(rows)))
}

fn entry(ctx: &QueryCtx, name: &str, n: u64) -> Result<Option<Entry>, Error> {
    match named(ctx, name)? {
        Some(row) => ENTRIES.get(ctx, &(row.id, n)),
        None => Ok(None),
    }
}

/// The entry a link names, if its last step is a number.
fn entry_at(ctx: &QueryCtx, path: &[String]) -> Result<Option<Entry>, Error> {
    let Some((n, name)) = path.split_last() else {
        return Ok(None);
    };
    match ducklink::number(n) {
        Some(n) => entry(ctx, &name.join("/"), n),
        None => Ok(None),
    }
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    if let Some(entry) = entry_at(ctx, path)? {
        return Ok(Some(entry.head.title));
    }
    let name = path.join("/");
    Ok(holds_feeds(ctx, &name)?.then_some(name))
}

/// Whether a feed has this name, or one below it.
fn holds_feeds(ctx: &QueryCtx, name: &str) -> Result<bool, Error> {
    let is_one = NAMED.has(ctx, &name.to_owned());
    Ok(is_one || !NAMED.scan(ctx, below(name).limit(1))?.is_empty())
}

/// At feeds itself, at a feed and at a path above several something comes for as long as somebody
/// follows one there.
fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    if let Some(entry) = entry_at(ctx, path)? {
        let text = entry.head.title;
        return Ok(Some(WaitEnd::Came { text }));
    }
    let comes = path.is_empty() || holds_feeds(ctx, &path.join("/"))?;
    Ok(comes.then_some(WaitEnd::Comes))
}
