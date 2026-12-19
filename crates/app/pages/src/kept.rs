//! Pages kept in a Personal Workspace: the one boundary every op and query of pages passes, so a
//! page the program filling the hierarchy role keeps for an account is read and changed by that
//! account alone; whether a page is one account's alone; and who has written each page.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, invalid};
use hierarchy::keeping;
use store::PageRequest;

use crate::state::{AUTHORS, PAGES, WRITERS, WRITERS_INDEXED, WRITERS_WALK};
use crate::{Op, PageId, Place, Query, Reply, rules};

fn address(ctx: &QueryCtx, page: PageId) -> String {
    let number = page.to_string();
    ducklink::path(&ctx.env().program, &[number.as_str()]).unwrap_or_default()
}

pub(crate) fn keeper(ctx: &QueryCtx, page: PageId) -> Result<Option<AccountNumber>, Error> {
    keeping::keeper(ctx, &address(ctx, page))
}

pub(crate) fn shown(ctx: &QueryCtx, page: PageId) -> Result<bool, Error> {
    keeping::is_shown(ctx, &address(ctx, page))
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
        | Query::EditingOf { page, .. } => *page,
        Query::Placed { .. }
        | Query::Tree { .. }
        | Query::Behind { .. }
        | Query::Search { .. }
        | Query::Spots { .. }
        | Query::SpotsOf { .. }
        | Query::PagesOf { .. } => return Ok(()),
        Query::LinkPreviews(_) | Query::Label { .. } | Query::PartLabel { .. } => return Ok(()),
        Query::Discussable { .. }
        | Query::MayPost { .. }
        | Query::Hearing { .. }
        | Query::PlaceOf { .. }
        | Query::Link { .. }
        | Query::Held { .. }
        | Query::Holds { .. }
        | Query::Alone { .. }
        | Query::Shapes { .. } => return Ok(()),
    };
    keeping::reads(ctx, &address(ctx, page))
}

pub(crate) fn reply_shown(ctx: &QueryCtx, reply: Reply) -> Result<Reply, Error> {
    let at = |page: PageId| address(ctx, page);
    Ok(match reply {
        Reply::Pages(listed) => {
            Reply::Pages(keeping::only_shown(ctx, listed, |row| at(row.page.id))?)
        }
        Reply::Unread(unread) => {
            Reply::Unread(keeping::only_shown(ctx, unread, |row| at(row.page.id))?)
        }
        Reply::Hits(hits) => Reply::Hits(keeping::only_shown(ctx, hits, |hit| at(hit.page.id))?),
        Reply::Spots(spots) => Reply::Spots(keeping::only_shown(ctx, spots, |spot| {
            at(spot.listed.page.id)
        })?),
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
        | Op::WriteMarkdown { page, .. } => vec![*page],
        Op::MovePage { page, parent, .. } => [Some(*page), *parent].into_iter().flatten().collect(),
        Op::CreatePage { parent, .. } => parent.iter().copied().collect(),
        Op::IndexHistory { .. }
        | Op::IndexTree { .. }
        | Op::Discuss
        | Op::Handed { .. }
        | Op::IndexWords { .. }
        | Op::IndexRemoved { .. }
        | Op::RegisterExisting { .. }
        | Op::Kept { .. }
        | Op::IndexWriters { .. } => return Ok(()),
    };
    for page in pages {
        keeping::changes(ctx, &address(ctx, page))?;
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
    keeping::told_by_the_workspace(ctx)?;
    if let Ok(page) = rest.parse::<PageId>() {
        crate::discussed::retell(ctx, page);
    }
    Ok(())
}

pub(crate) fn alone(ctx: &QueryCtx, rest: &str, account: AccountNumber) -> Result<bool, Error> {
    let Ok(page) = rest.parse::<PageId>() else {
        return Ok(false);
    };
    let Some(row) = PAGES.get(ctx, &page)? else {
        return Ok(false);
    };
    if row.by != account {
        return Ok(false);
    }
    if rules::removed(ctx, &row)? {
        return Ok(false);
    }
    if let Place::Home(home) = row.place {
        return Ok(home == account);
    }
    if !WRITERS_INDEXED.get(ctx)?.unwrap_or(false) {
        return Ok(false);
    }
    let writers = WRITERS.scan(ctx, WRITERS.prefix_of(&page).limit(2))?;
    Ok(writers.iter().all(|(_, writer)| *writer == account))
}

pub(crate) fn wrote(ctx: &ExecCtx, page: PageId) -> Result<(), Error> {
    WRITERS.insert(ctx, &(page, ctx.sender_account()?));
    Ok(())
}

pub(crate) fn index_writers(ctx: &ExecCtx, limit: u32) -> Result<(), Error> {
    if limit == 0 {
        return Err(invalid("a writers walk reads at least one row"));
    }
    if WRITERS_INDEXED.get(ctx)?.unwrap_or(false) {
        ctx.set_return_data(abi::encode(&true));
        return Ok(());
    }
    let list = PageRequest {
        after: WRITERS_WALK.get(ctx)?.flatten(),
        limit: Some(u64::from(limit)),
    };
    let walked = AUTHORS.range(ctx, &list)?;
    for ((page, _, by), _) in &walked.items {
        WRITERS.insert(ctx, &(*page, *by));
    }
    let ended = walked.next.is_none();
    WRITERS_WALK.put(ctx, &walked.next);
    if ended {
        WRITERS_INDEXED.put(ctx, &true);
    }
    ctx.set_return_data(abi::encode(&ended));
    Ok(())
}
