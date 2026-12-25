//! What a reader who blocks someone (identity's `Block`) is not shown: a row by an author they
//! block is left out of their answers and stays in everyone else's. A page answers what it read, so
//! one may hold fewer rows than asked, or none, and still go on.
use std::collections::BTreeMap;

use ::program::{Error, QueryCtx};
use identity_contract::Moderation as _;
use store::PageResponse;

use crate::reader::Reader;
use crate::{AccountNumber, MsgRow};

/// A reader who blocks someone, and what identity said of each author asked about.
pub(crate) struct Blocker {
    me: AccountNumber,
    judged: BTreeMap<AccountNumber, bool>,
}

impl Blocker {
    /// None for the kernel, a reader with no account and one who blocks nobody.
    pub(crate) fn of(ctx: &QueryCtx, reader: &Reader) -> Result<Option<Blocker>, Error> {
        let blocking = reader.blocking(ctx)?;
        Ok(blocking.map(|me| Blocker {
            me,
            judged: BTreeMap::from([(me, false)]),
        }))
    }

    pub(crate) fn judge(
        &mut self,
        ctx: &QueryCtx,
        authors: impl IntoIterator<Item = AccountNumber>,
    ) -> Result<(), Error> {
        let judged = &self.judged;
        let unjudged: Vec<AccountNumber> = (authors.into_iter())
            .filter(|author| !judged.contains_key(author))
            .collect();
        let blocked = ctx.those_blocked_by(self.me, unjudged.iter().copied())?;
        let judged = unjudged
            .into_iter()
            .map(|author| (author, blocked.contains(&author)));
        self.judged.extend(judged);
        Ok(())
    }

    pub(crate) fn blocks(
        &mut self,
        ctx: &QueryCtx,
        author: Option<AccountNumber>,
    ) -> Result<bool, Error> {
        let Some(author) = author else {
            return Ok(false);
        };
        self.judge(ctx, [author])?;
        Ok(self.judged.get(&author) == Some(&true))
    }
}

pub(crate) fn shown<T>(
    ctx: &QueryCtx,
    reader: &Reader,
    items: Vec<T>,
    row: impl Fn(&mut T) -> &mut MsgRow,
) -> Result<Vec<T>, Error> {
    let listed = crate::carried::listed(ctx, items, &row)?;
    unblocked(ctx, reader, listed, row)
}

fn unblocked<T>(
    ctx: &QueryCtx,
    reader: &Reader,
    mut items: Vec<T>,
    row: impl Fn(&mut T) -> &mut MsgRow,
) -> Result<Vec<T>, Error> {
    if items.is_empty() {
        return Ok(items);
    }
    let Some(mut blocker) = Blocker::of(ctx, reader)? else {
        return Ok(items);
    };
    let author = |item: &mut T| row(item).author.account();
    blocker.judge(ctx, items.iter_mut().filter_map(author))?;
    let mut shown = Vec::with_capacity(items.len());
    for mut item in items {
        if !blocker.blocks(ctx, author(&mut item))? {
            shown.push(item);
        }
    }
    Ok(shown)
}

pub(crate) fn shown_row(
    ctx: &QueryCtx,
    reader: &Reader,
    row: Option<MsgRow>,
) -> Result<Option<MsgRow>, Error> {
    Ok(shown(ctx, reader, row.into_iter().collect(), |row| row)?.pop())
}

pub(crate) fn shown_by_id(
    ctx: &QueryCtx,
    reader: &Reader,
    row: Option<MsgRow>,
) -> Result<Option<MsgRow>, Error> {
    let row = crate::carried::by_id(ctx, row)?;
    Ok(unblocked(ctx, reader, row.into_iter().collect(), |row| row)?.pop())
}

pub(crate) fn shown_page(
    ctx: &QueryCtx,
    reader: &Reader,
    page: PageResponse<MsgRow>,
) -> Result<PageResponse<MsgRow>, Error> {
    Ok(PageResponse {
        height: page.height,
        items: shown(ctx, reader, page.items, |row| row)?,
        next: page.next,
    })
}

/// A thread's newest reply as its reader is shown it, none where only blocked authors answered. Its
/// count stays that of every reply, by which a view knows there is a thread to open.
pub(crate) fn threads_shown(
    ctx: &QueryCtx,
    reader: &Reader,
    rows: Vec<&mut MsgRow>,
) -> Result<(), Error> {
    let mut answered = (rows.into_iter())
        .filter_map(|row| Some((row.last_reply_seq?, row)))
        .peekable();
    if answered.peek().is_none() {
        return Ok(());
    }
    let Some(mut blocker) = Blocker::of(ctx, reader)? else {
        return Ok(());
    };
    for (last, row) in answered {
        let thread = (row.root_key.as_str(), Some(row.seq));
        let newest = crate::carried::read(ctx, &row.root_key, |ctx| {
            crate::spoken::newest_shown(ctx, Some(&mut blocker), thread, last)
        })?;
        row.last_reply_seq = newest.map(|newest| newest.seq);
    }
    Ok(())
}
