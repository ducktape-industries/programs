//! A repository's changes listed by their state, by who opened them and by whose review they ask,
//! so a list of a few reads no others. A change from before these lists is noted in them by
//! `note_page`; until every one is, a list is read out of the changes themselves.

use ::program::{Error, ExecCtx, Order, Principal, QueryCtx, Range};
use store::Listing;

use crate::change_queries::summary;
use crate::state::{
    CHANGES, CHANGES_BY_AUTHOR, CHANGES_BY_STATE, CHANGES_LISTED, INVOLVED, REVIEWS_ASKED,
    load_change, load_repo,
};
use crate::{Change, ChangeFilter, ChangeState, ChangeSummary, PageResponse, PageRows};

fn asks(change: &Change) -> &[Principal] {
    match change.state {
        ChangeState::Open => &change.reviewers,
        ChangeState::Closed | ChangeState::Merged => &[],
    }
}

fn state_row(repo: &str, state: ChangeState, n: u64) -> (String, u8, u64) {
    (repo.to_owned(), state as u8, n)
}

pub(crate) fn moved(ctx: &ExecCtx, repo: &str, was: Option<&Change>, change: &Change) {
    let asked = was.map_or(&[][..], asks);
    let asks = asks(change);
    for gone in asked.iter().filter(|person| !asks.contains(person)) {
        REVIEWS_ASKED.remove(ctx, &(gone.clone(), repo.to_owned(), change.n));
    }
    for new in asks.iter().filter(|person| !asked.contains(person)) {
        REVIEWS_ASKED.insert(ctx, &(new.clone(), repo.to_owned(), change.n));
    }
    if was.is_some_and(|was| was.state == change.state) {
        return;
    }
    match was {
        Some(was) => CHANGES_BY_STATE.remove(ctx, &state_row(repo, was.state, change.n)),
        None => {
            let author = change.author.clone();
            CHANGES_BY_AUTHOR.insert(ctx, &(repo.to_owned(), author, change.n));
        }
    }
    CHANGES_BY_STATE.insert(ctx, &state_row(repo, change.state, change.n));
}

pub(crate) fn note_page(ctx: &ExecCtx, limit: u64) -> Result<bool, Error> {
    CHANGES_LISTED.page(ctx, &CHANGES, limit, |(repo, _), change| {
        moved(ctx, &repo, None, &change);
        Ok(())
    })
}

/// The shortest list kept that holds every change a filter matches.
enum List<'a> {
    Of(ChangeState),
    By(&'a Principal),
    Involving(&'a Principal),
    Every,
}

impl List<'_> {
    fn of<'a>(ctx: &QueryCtx, filter: &'a ChangeFilter) -> Result<List<'a>, Error> {
        let whole = CHANGES_LISTED.whole(ctx)?;
        Ok(match (&filter.author, &filter.involves, filter.state) {
            (Some(author), _, _) if whole => List::By(author),
            (_, Some(person), _) => List::Involving(person),
            (_, None, Some(state)) if whole => List::Of(state),
            _ => List::Every,
        })
    }

    fn key(&self, repo: &str, n: u64) -> Vec<u8> {
        let repo = repo.to_owned();
        match self {
            List::Of(state) => CHANGES_BY_STATE.key(&state_row(&repo, *state, n)),
            List::By(author) => CHANGES_BY_AUTHOR.key(&(repo, (*author).clone(), n)),
            List::Involving(person) => INVOLVED.key(&((*person).clone(), repo, n)),
            List::Every => CHANGES.key(&(repo, n)),
        }
    }

    fn within(&self, repo: &str) -> Range {
        let repo = repo.to_owned();
        match self {
            List::Of(state) => CHANGES_BY_STATE.prefix_of(&(repo, *state as u8)),
            List::By(author) => CHANGES_BY_AUTHOR.prefix_of(&(repo, (*author).clone())),
            List::Involving(person) => INVOLVED.prefix_of(&((*person).clone(), repo)),
            List::Every => CHANGES.prefix_of(&repo),
        }
    }

    fn numbers(
        &self,
        ctx: &QueryCtx,
        (repo, after): (&str, Option<u64>),
        order: Order,
        limit: u64,
    ) -> Result<Vec<u64>, Error> {
        let mut rows = self.within(repo).limit(limit);
        rows.order = order;
        match (after.map(|n| self.key(repo, n)), order) {
            (Some(after), Order::Ascending) => rows = rows.after(&after),
            (Some(before), Order::Descending) => rows.end = Some(before),
            (None, _) => {}
        }
        Ok(match self {
            List::Of(_) => {
                let rows = CHANGES_BY_STATE.scan(ctx, rows)?;
                rows.into_iter().map(|(_, _, n)| n).collect()
            }
            List::By(_) => {
                let rows = CHANGES_BY_AUTHOR.scan(ctx, rows)?;
                rows.into_iter().map(|(_, _, n)| n).collect()
            }
            List::Involving(_) => {
                let rows = INVOLVED.scan(ctx, rows)?;
                rows.into_iter().map(|(_, _, n)| n).collect()
            }
            List::Every => {
                let rows = CHANGES.scan(ctx, rows)?;
                rows.into_iter().map(|((_, n), _)| n).collect()
            }
        })
    }
}

fn matches(ctx: &QueryCtx, repo: &str, filter: &ChangeFilter, change: &Change) -> bool {
    let state = filter.state.is_none_or(|state| change.state == state);
    let author = filter.author.as_ref();
    let author = author.is_none_or(|author| change.author == *author);
    let involves = filter
        .involves
        .as_ref()
        .is_none_or(|person| INVOLVED.has(ctx, &(person.clone(), repo.to_owned(), change.n)));
    [state, author, involves].into_iter().all(|holds| holds)
}

pub(crate) fn matching(
    ctx: &QueryCtx,
    repo: &str,
    filter: &ChangeFilter,
    listing: &Listing,
) -> Result<PageResponse<ChangeSummary>, Error> {
    load_repo(ctx, repo)?;
    let list = List::of(ctx, filter)?;
    let ahead = listing.limit().saturating_add(1);
    let after = listing.after().map(|key| CHANGES.key_of(key)).transpose()?;
    let mut after = after.map(|(_, n)| n);
    let mut found = Vec::new();
    loop {
        let numbers = list.numbers(ctx, (repo, after), Order::Ascending, ahead)?;
        let goes_on = numbers.len() as u64 == ahead;
        for n in numbers {
            after = Some(n);
            let change = load_change(ctx, repo, n)?;
            if matches(ctx, repo, filter, &change) {
                found.push((CHANGES.key(&(repo.to_owned(), n)), summary(repo, &change)));
            }
        }
        let done = found.len() as u64 >= ahead || !goes_on;
        if done {
            return Ok(listing.reply(found));
        }
    }
}

pub(crate) fn newest(
    ctx: &QueryCtx,
    repo: &str,
    filter: &ChangeFilter,
    listing: &Listing,
) -> Result<PageRows<ChangeSummary>, Error> {
    load_repo(ctx, repo)?;
    let list = List::of(ctx, filter)?;
    let ahead = listing.limit().saturating_add(1);
    let before = listing.after().map(|key| CHANGES.key_of(key)).transpose()?;
    let before = before.map(|(_, n)| n);
    let mut numbers = list.numbers(ctx, (repo, before), Order::Descending, ahead)?;
    let goes_on = numbers.len() as u64 == ahead;
    numbers.truncate(listing.limit() as usize);
    let last = numbers.last().copied().filter(|_| goes_on);
    let mut items = Vec::new();
    for n in numbers {
        let change = load_change(ctx, repo, n)?;
        if matches(ctx, repo, filter, &change) {
            items.push(summary(repo, &change));
        }
    }
    let next = last.map(|n| CHANGES.key(&(repo.to_owned(), n)));
    Ok(listing.page(items, next).into())
}
