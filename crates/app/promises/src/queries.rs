//! What promises answers: each promise and how it stands, what was counted for it, what began and is
//! not over, each time it broke, and what its links are called, stand at and end with.
use ::program::{Error, QueryCtx, Range};
use abi::open::Open;
use store::ends::WaitEnd;
use store::standings::{Stage, Standing, Tone};
use store::{Listing, Set};

use crate::state::{BREAKS, CASES, COUNTED, ENDED, PROMISES, STANDING};
use crate::{
    BREAK, Break, BreakOf, Card, Case, Counted, Over, PageRequest, PageResponse, Promise,
    PromiseId, Query, Reply, Stands, TaskAt, discussed, hearing, work,
};

pub(crate) fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
    Ok(match query {
        Query::Promises { page } => Reply::Promises(cards(ctx, &STANDING, "standing", &page)?),
        Query::Ended { page } => Reply::Promises(cards(ctx, &ENDED, "ended", &page)?),
        Query::Promise { promise } => {
            let promise = PROMISES.get(ctx, &promise)?;
            let card = promise.map(|promise| card(ctx, promise)).transpose()?;
            Reply::Promise(card.map(Open::from))
        }
        Query::Counted { promise, page } => Reply::Counted(counted(ctx, promise, &page)?),
        Query::Waiting { promise, page } => Reply::Waiting(waiting(ctx, promise, &page)?),
        Query::Breaks { promise, page } => Reply::Breaks(breaks(ctx, promise, &page)?),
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
        Query::Discussable { kind, id } => {
            Reply::Discussable(discussed::access(ctx, &kind, &id)?.map(Into::into))
        }
        Query::Label { kind, id } => Reply::Label(discussed::label(ctx, &kind, &id)?),
        Query::Hearing { kind, id } => {
            let access = discussed::access(ctx, &kind, &id)?;
            Reply::Hearing(access.and_then(|access| access.hearing))
        }
        Query::Tasks { breaks, page } => Reply::Tasks(tasks(ctx, &breaks, &page)?),
    })
}

fn backwards(whole: Range, listing: &Listing) -> Range {
    let answered_from = listing.after().map(<[u8]>::to_vec);
    let one_more_says_if_a_page_follows = listing.limit().saturating_add(1);
    Range::new(whole.start, answered_from.or(whole.end))
        .reverse()
        .limit(one_more_says_if_a_page_follows)
}

fn card(ctx: &QueryCtx, promise: Promise) -> Result<Card, Error> {
    let broken = match promise.broken {
        Some(n) => BREAKS.get(ctx, &(promise.id, n))?,
        None => None,
    };
    Ok(Card { promise, broken })
}

fn cards(
    ctx: &QueryCtx,
    among: &Set<PromiseId>,
    scope: &str,
    page: &PageRequest,
) -> Result<PageResponse<Open<Card>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&scope))?;
    let ids = among.scan(ctx, backwards(among.prefix_of(&()), &listing))?;
    let rows = ids.into_iter().map(|id| (among.key(&id), id));
    let page = listing.reply_descending(rows);
    page.try_map(|id| {
        let promise = crate::state::promise(ctx, id)?;
        card(ctx, promise).map(Open::from)
    })
}

fn shown(ctx: &QueryCtx, counted: Counted) -> Result<Counted, Error> {
    let address = hearing::now(ctx, &counted.address)?;
    Ok(Counted { address, ..counted })
}

fn counted(
    ctx: &QueryCtx,
    promise: PromiseId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Counted>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("counted", promise)))?;
    let rows = COUNTED.scan(ctx, backwards(COUNTED.prefix_of(&promise), &listing))?;
    let rows = rows.into_iter().map(|(at, one)| (COUNTED.key(&at), one));
    let page = listing.reply_descending(rows);
    page.try_map(|one| shown(ctx, one).map(Open::from))
}

fn waiting(
    ctx: &QueryCtx,
    promise: PromiseId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Case>>, Error> {
    let counts_since = PROMISES.get(ctx, &promise)?;
    let counts_since = counts_since.map_or(0, |promise| promise.counts_since());
    let mut cases = CASES.range_of(ctx, &promise, page)?;
    cases.items.retain(|(_, case)| case.since >= counts_since);
    cases.try_map(|(_, case)| {
        let address = hearing::now(ctx, &case.address)?;
        Ok(Open::from(Case { address, ..case }))
    })
}

fn breaks(
    ctx: &QueryCtx,
    promise: PromiseId,
    page: &PageRequest,
) -> Result<PageResponse<Open<Break>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&("breaks", promise)))?;
    let rows = BREAKS.scan(ctx, backwards(BREAKS.prefix_of(&promise), &listing))?;
    let rows = rows.into_iter().map(|(at, broke)| (BREAKS.key(&at), broke));
    Ok(listing.reply_descending(rows).map(Open::from))
}

fn tasks(
    ctx: &QueryCtx,
    breaks: &[BreakOf],
    page: &PageRequest,
) -> Result<PageResponse<Open<TaskAt>>, Error> {
    let asked = page
        .listing(ctx, PageRequest::scope_of(&("tasks", breaks)))?
        .slice(breaks)?;
    let mut told = Vec::new();
    for of in asked.items {
        let address = work::task_at(ctx, of)?;
        told.extend(address.map(|address| Open::from(TaskAt { of, address })));
    }
    Ok(PageResponse {
        height: asked.height,
        items: told,
        next: asked.next,
    })
}

/// The promise a path names, and the time it broke where the path names one.
fn named(ctx: &QueryCtx, path: &[String]) -> Result<Option<(Promise, Option<Break>)>, Error> {
    let (id, n) = match path {
        [id] => (ducklink::number(id), None),
        [id, step, n] if step == BREAK => match ducklink::number(n) {
            Some(n) => (ducklink::number(id), Some(n)),
            None => return Ok(None),
        },
        _ => return Ok(None),
    };
    let promise = id.map(|id| PROMISES.get(ctx, &id)).transpose()?.flatten();
    let Some(promise) = promise else {
        return Ok(None);
    };
    let Some(n) = n else {
        return Ok(Some((promise, None)));
    };
    let broke = BREAKS.get(ctx, &(promise.id, n))?;
    Ok(broke.map(|broke| (promise, Some(broke))))
}

fn label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let named = named(ctx, path)?;
    Ok(named.map(|(promise, _)| promise.terms.words))
}

fn over(word: &str, tone: Tone) -> Stage {
    let word = word.to_owned();
    Stage::Over { word, tone }
}

fn standing(ctx: &QueryCtx, path: &[String]) -> Result<Option<Standing>, Error> {
    let Some((promise, broke)) = named(ctx, path)? else {
        return Ok(None);
    };
    let (stage, since) = match broke {
        Some(broke) => match broke.over {
            None => (Stage::UnderWay, broke.since),
            Some(Over::Back { time }) => (over("back", Tone::Good), time),
            Some(Over::Ended { time }) => (over("ended", Tone::Quiet), time),
        },
        None => stands(ctx, &promise)?,
    };
    Ok(Some(Standing { stage, since }))
}

fn stands(ctx: &QueryCtx, promise: &Promise) -> Result<(Stage, u64), Error> {
    let since = |stamp: Option<crate::Stamp>| stamp.unwrap_or(promise.proposed).time;
    Ok(match promise.stands() {
        Stands::Proposed => {
            let word = "proposed".to_owned();
            (Stage::Unstarted { word }, promise.proposed.time)
        }
        Stands::Kept => (over("kept", Tone::Good), since(promise.agreed)),
        Stands::Broken => {
            let broken = card(ctx, promise.clone())?.broken;
            let broke_at = broken.map(|broke| broke.since);
            let at = broke_at.unwrap_or(since(promise.agreed));
            (over("broken", Tone::Danger), at)
        }
        Stands::Ended => {
            let ended = promise.ended.map(|ended| ended.at);
            (over("ended", Tone::Quiet), since(ended))
        }
    })
}

fn end(ctx: &QueryCtx, path: &[String]) -> Result<Option<WaitEnd>, Error> {
    let Some((promise, broke)) = named(ctx, path)? else {
        return Ok(None);
    };
    let came = |text: &str| WaitEnd::Came {
        text: text.to_owned(),
    };
    let end = match broke.map(|broke| broke.over) {
        Some(None) => WaitEnd::Comes,
        Some(Some(Over::Back { .. })) => came("it is back"),
        Some(Some(Over::Ended { .. })) => came("the promise ended"),
        None => match promise.stands() {
            Stands::Proposed => WaitEnd::Comes,
            Stands::Kept | Stands::Broken => came("it was agreed to"),
            Stands::Ended => came("it ended"),
        },
    };
    Ok(Some(end))
}
