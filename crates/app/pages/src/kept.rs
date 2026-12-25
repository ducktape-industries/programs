//! Pages kept in a Personal Workspace: the one boundary every op and query of pages passes, so a
//! page the program filling the hierarchy role keeps for an account is read and changed by that
//! account alone; whether a page is one account's alone; and who has written each page.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, corrupt, invalid, not_found};
use hierarchy_contract::keeping;
use store::PageRequest;

use crate::state::{KEEPERS, PAGES, RUNS, WRITERS, WRITERS_PASS, WRITTEN_THROUGH, WritersPass};
use crate::{Op, PageId, Place, Query, Reply, rules};

pub(crate) fn readers(ctx: &QueryCtx, page: PageId) -> Result<Option<Vec<AccountNumber>>, Error> {
    Ok(KEEPERS.of(ctx, page)?.readers())
}

pub(crate) fn shown(ctx: &QueryCtx, page: PageId) -> Result<bool, Error> {
    KEEPERS.is_shown(ctx, page)
}

pub(crate) fn asked_by_its_conversation(ctx: &QueryCtx, page: PageId) -> Result<bool, Error> {
    match ctx.sent_by_program(conversations_contract::PROGRAM)? {
        true => Ok(true),
        false => shown(ctx, page),
    }
}

pub(crate) fn query_reads(ctx: &QueryCtx, query: &Query) -> Result<(), Error> {
    let page = match query {
        Query::Page { page }
        | Query::Blocks { page, .. }
        | Query::Since { page, .. }
        | Query::Runs { page, .. }
        | Query::Versions { page, .. }
        | Query::Frozen { page, .. }
        | Query::Unseen { page, .. }
        | Query::Editing { page, .. }
        | Query::BlockRuns { page, .. }
        | Query::Authors { page, .. }
        | Query::Cursor { page, .. }
        | Query::EditingOf { page, .. }
        | Query::RunHeads { page, .. }
        | Query::RunBlocks { page, .. }
        | Query::ChangedSince { page, .. }
        | Query::Presence { page, .. } => *page,
        Query::Placed { .. }
        | Query::Behind { .. }
        | Query::Search { .. }
        | Query::PagesOf { .. }
        | Query::Titles { .. } => return Ok(()),
        Query::LinkPreviews(_) | Query::Label { .. } | Query::PartLabel { .. } => return Ok(()),
        Query::Discussable { .. }
        | Query::MayPost { .. }
        | Query::Hearing { .. }
        | Query::PlaceOf { .. }
        | Query::Link { .. }
        | Query::LinkPlace { .. }
        | Query::Held { .. }
        | Query::Words { .. }
        | Query::Holds { .. }
        | Query::Alone { .. }
        | Query::Shapes { .. } => return Ok(()),
    };
    KEEPERS.reads(ctx, page)
}

pub(crate) fn reply_shown(ctx: &QueryCtx, reply: Reply) -> Result<Reply, Error> {
    Ok(match reply {
        Reply::Pages(listed) => Reply::Pages(KEEPERS.only_shown(ctx, listed, |row| row.page.id)?),
        Reply::Titles(mut titled) => {
            titled.items = KEEPERS.only_shown_rows(ctx, titled.items, |row| row.page)?;
            Reply::Titles(titled)
        }
        Reply::Unread(unread) => Reply::Unread(KEEPERS.only_shown(ctx, unread, |row| row.page.id)?),
        Reply::Hits(hits) => Reply::Hits(KEEPERS.only_shown(ctx, hits, |hit| hit.page.id)?),
        other => other,
    })
}

pub(crate) fn link_label(ctx: &QueryCtx, path: &[String]) -> Result<Option<String>, Error> {
    let named = path.first().and_then(|page| page.parse::<PageId>().ok());
    if let Some(page) = named {
        let is_shown = shown(ctx, page)?;
        if !is_shown {
            return Ok(None);
        }
    }
    rules::link_label(ctx, path)
}

pub(crate) fn op_writes(ctx: &ExecCtx, op: &Op) -> Result<(), Error> {
    let pages: Vec<PageId> = match op {
        Op::Edit { page, .. }
        | Op::Freeze { page, .. }
        | Op::Seen { page, .. }
        | Op::RemovePage { page }
        | Op::WriteMarkdown { page, .. }
        | Op::Reword { page, .. }
        | Op::PrepareLive { page } => vec![*page],
        Op::CreatePage { parent, .. } => parent.iter().copied().collect(),
        Op::IndexHistory { .. }
        | Op::Discuss
        | Op::Handed { .. }
        | Op::IndexWords { .. }
        | Op::RegisterExisting { .. }
        | Op::Kept { .. }
        | Op::IndexWriters { .. }
        | Op::RetellKept { .. }
        | Op::CarryOn
        | Op::ShowPlace { .. } => return Ok(()),
    };
    for page in pages {
        KEEPERS.changes(ctx, page)?;
    }
    Ok(())
}

pub(crate) fn keep(ctx: &ExecCtx) {
    let alone = Query::Alone {
        rest: String::new(),
        account: 0,
    };
    let kept = Op::Kept {
        rest: String::new(),
    };
    keeping::keep(ctx, &alone, &Reply::Alone(false), &kept);
}

pub(crate) fn kept(ctx: &ExecCtx, rest: &str) -> Result<(), Error> {
    if let Some(page) = KEEPERS.told(ctx, rest)? {
        crate::discussed::retell(ctx, page);
        crate::people::refresh(ctx, page)?;
    }
    Ok(())
}

pub(crate) fn retell_kept_page(ctx: &ExecCtx, list: PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let walked = PAGES.range(ctx, &list)?;
    let pages: Vec<PageId> = walked.items.iter().map(|(page, _)| *page).collect();
    let keepers = KEEPERS.of_each(ctx, &pages)?;
    for (page, keeper) in pages.into_iter().zip(keepers) {
        if keeper != keeping::Keeper::Shared {
            crate::discussed::retell(ctx, page);
        }
    }
    Ok(walked.next)
}

pub(crate) fn retell_kept(ctx: &ExecCtx, list: PageRequest) -> Result<(), Error> {
    let answered = retell_kept_page(ctx, list)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

pub(crate) fn alone(ctx: &QueryCtx, rest: &str, account: AccountNumber) -> Result<bool, Error> {
    let Ok(page) = rest.parse::<PageId>() else {
        return Ok(false);
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(false);
    };
    let is_answered = keeping::asked_by_the_workspace(ctx)? || shown(ctx, page)?;
    if !is_answered {
        return Ok(false);
    }
    if row.by != account {
        return Ok(false);
    }
    if rules::removed(ctx, &row)? {
        return Ok(false);
    }
    if let Place::Home(home) = row.place {
        return Ok(home == account);
    }
    let writers_are_whole = WRITTEN_THROUGH.get(ctx, &page)?.unwrap_or(0) == row.seq;
    if !writers_are_whole {
        return Ok(false);
    }
    let writers = WRITERS.scan(ctx, WRITERS.prefix_of(&page).limit(2))?;
    Ok(writers.iter().all(|(_, writer)| *writer == account))
}

pub(crate) fn wrote(ctx: &ExecCtx, page: PageId) -> Result<(), Error> {
    WRITERS.insert(ctx, &(page, ctx.sender_account()?));
    let row = PAGES
        .get(ctx, &page)?
        .ok_or_else(|| not_found(format!("there is no page {page}")))?;
    let written_through = WRITTEN_THROUGH.get(ctx, &page)?.unwrap_or(0);
    let this_edit_follows_on_from_the_writers_read = written_through + 1 == row.seq;
    if this_edit_follows_on_from_the_writers_read {
        WRITTEN_THROUGH.put(ctx, &page, &row.seq);
    }
    Ok(())
}

pub(crate) fn index_writers_page(ctx: &ExecCtx, limit: u32) -> Result<bool, Error> {
    if limit == 0 {
        return Err(invalid("a writers walk reads at least one row"));
    }
    let mut rows_left = u64::from(limit);
    let mut pass = match WRITERS_PASS.get(ctx)? {
        Some(pass) => pass,
        None => match page_after(ctx, None)? {
            Some((page, seq)) => WritersPass {
                page,
                seq,
                after: None,
                every_page_was_whole: true,
            },
            None => {
                return Ok(true);
            }
        },
    };
    while rows_left > 0 {
        let page_is_walked = walk_page(ctx, &mut pass, &mut rows_left)?;
        if page_is_walked {
            let Some((page, seq)) = page_after(ctx, Some(pass.page))? else {
                WRITERS_PASS.remove(ctx);
                return Ok(pass.every_page_was_whole);
            };
            pass = WritersPass {
                page,
                seq,
                after: None,
                ..pass
            };
        }
    }
    WRITERS_PASS.put(ctx, &pass);
    Ok(false)
}

pub(crate) fn index_writers(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    let answered = index_writers_page(ctx, limit)?;
    ctx.set_return_data(abi::encode(&answered));
    Ok(())
}

fn page_after(ctx: &QueryCtx, page: Option<PageId>) -> Result<Option<(PageId, u64)>, Error> {
    let pages = PAGES.prefix_of(&());
    let next = match page {
        None => pages,
        Some(page) => pages.after(PAGES.key(&page)),
    };
    let found = PAGES.scan(ctx, next.limit(1))?;
    Ok(found.into_iter().next().map(|(page, row)| (page, row.seq)))
}

fn walk_page(ctx: &ExecCtx, pass: &mut WritersPass, rows_left: &mut u64) -> Result<bool, Error> {
    let page = pass.page;
    let row = PAGES.get(ctx, &page)?.ok_or_else(|| {
        corrupt(
            PAGES.prefix(),
            &page.to_be_bytes(),
            "a writers pass on a page with no row",
        )
    })?;
    *rows_left = rows_left.saturating_sub(1);
    let written_through = WRITTEN_THROUGH.get(ctx, &page)?.unwrap_or(0);
    if written_through == row.seq {
        return Ok(true);
    }
    pass.every_page_was_whole = false;
    let edited_since_its_read_began = pass.seq != row.seq;
    if edited_since_its_read_began {
        pass.seq = row.seq;
        pass.after = None;
    }
    let runs = RUNS.prefix_of(&page);
    let from = match &pass.after {
        None => runs,
        Some(after) => runs.after(after),
    };
    let asked = (*rows_left).max(1);
    let read = RUNS.scan(ctx, from.limit(asked))?;
    *rows_left = rows_left.saturating_sub(read.len() as u64);
    for (_, run) in &read {
        WRITERS.insert(ctx, &(page, run.by));
    }
    let read_to_its_end = (read.len() as u64) < asked;
    if read_to_its_end {
        WRITTEN_THROUGH.put(ctx, &page, &row.seq);
        return Ok(true);
    }
    pass.after = read.last().map(|(key, _)| RUNS.key(key));
    Ok(false)
}
