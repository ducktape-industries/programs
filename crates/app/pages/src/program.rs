//! The program: every op acts as the account the host resolved, and every op and query is handed
//! to its rule.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::discussed::{
    discuss, discussable, follow, hearing, label, link, may_post, part_label, retell,
};
use crate::held::{handed, held, holds};
use crate::history::{
    authors, block_runs, editing, editing_of, freeze, frozen, index_history, runs, shapes, unseen,
    versions,
};
use crate::rules::{
    blocks, create_page, edit, index_removed, page, pages, pages_of, remove_page, since,
    write_markdown,
};
use crate::search::{index_words, search};
use crate::seen::{behind, cursor, seen};
use crate::tree::{index_tree, move_page, spots, spots_of, tree};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Pages;

impl Program for Pages {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        crate::kept::keep(ctx);
        crate::discussed::register(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        crate::kept::op_writes(ctx, &op)?;
        match op {
            Op::CreatePage {
                page,
                place,
                parent,
                title,
            } => {
                create_page(ctx, page, place, parent, title)?;
                follow(ctx, page, ctx.sender_account()?);
                crate::workspace::register(ctx, &[page]);
                Ok(())
            }
            Op::Edit { page, tag, edits } => {
                edit(ctx, page, tag, edits)?;
                crate::kept::wrote(ctx, page)
            }
            Op::Freeze { page, note, marks } => freeze(ctx, page, note, marks),
            Op::Seen { page, seq } => seen(ctx, page, seq),
            Op::RemovePage { page } => {
                remove_page(ctx, page)?;
                retell(ctx, page);
                crate::workspace::end(ctx, page);
                Ok(())
            }
            Op::IndexHistory { list } => index_history(ctx, list),
            Op::MovePage {
                page,
                parent,
                after,
            } => move_page(ctx, page, parent, after),
            Op::IndexTree { list } => index_tree(ctx, list),
            Op::Discuss => {
                crate::kept::keep(ctx);
                discuss(ctx)
            }
            Op::Handed { through } => handed(ctx, through),
            Op::WriteMarkdown {
                page,
                parent,
                after,
                tag,
                text,
            } => {
                write_markdown(ctx, page, (parent, after), tag, &text)?;
                crate::kept::wrote(ctx, page)
            }
            Op::IndexWords { list } => index_words(ctx, list),
            Op::IndexRemoved { list } => index_removed(ctx, list),
            Op::Kept { rest } => crate::kept::kept(ctx, &rest),
            Op::IndexWriters { limit } => crate::kept::index_writers(ctx, limit),
            Op::RegisterExisting { list } => crate::workspace::register_existing(ctx, list),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        crate::kept::query_reads(ctx, &query)?;
        let reply = match query {
            Query::Page { page: id } => Reply::Page(page(ctx, id)?),
            Query::Blocks { page, list } => Reply::Blocks(blocks(ctx, page, &list)?),
            Query::Since { page, after, limit } => Reply::Since(since(ctx, page, after, limit)?),
            Query::Placed { place, list } => Reply::Pages(pages(ctx, &place, &list)?),
            Query::Runs { page, list } => Reply::Runs(runs(ctx, page, &list)?),
            Query::Versions { page, list } => Reply::Versions(versions(ctx, page, &list)?),
            Query::Frozen { page, n, list } => Reply::Frozen(frozen(ctx, page, n, &list)?),
            Query::Shapes { hashes, list } => Reply::Shapes(shapes(ctx, &hashes, &list)?),
            Query::Unseen {
                account,
                page,
                list,
            } => Reply::Unseen(unseen(ctx, account, page, &list)?),
            Query::Behind {
                account,
                place,
                list,
            } => Reply::Unread(behind(ctx, account, &place, &list)?),
            Query::Editing { page, list } => Reply::Editing(editing(ctx, page, &list)?),
            Query::BlockRuns { page, block, list } => {
                Reply::BlockRuns(block_runs(ctx, page, block, &list)?)
            }
            Query::Authors { page, list } => Reply::Authors(authors(ctx, page, &list)?),
            Query::Cursor { account, page } => Reply::Cursor(cursor(ctx, account, page)?),
            Query::Tree { place, list } => Reply::Pages(tree(ctx, &place, &list)?),
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    crate::kept::link_label(ctx, path)
                })?)
            }
            Query::Discussable { kind, id } => Reply::Discussable(discussable(ctx, &kind, &id)?),
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(may_post(ctx, &kind, &id, &sender)?)
            }
            Query::Label { kind, id } => Reply::Label(label(ctx, &kind, &id)?),
            Query::Held { limit } => Reply::Held(held(ctx, limit)?),
            Query::Holds { message_id } => Reply::Holds(holds(ctx, &message_id)?),
            Query::Hearing { kind, id } => Reply::Hearing(hearing(ctx, &kind, &id)?),
            Query::Link { tail } => Reply::Link(link(&tail)),
            Query::PartLabel { kind, id, anchor } => {
                Reply::Label(part_label(ctx, &kind, &id, &anchor)?)
            }
            Query::Search { place, text, list } => Reply::Hits(search(ctx, &place, &text, &list)?),
            Query::PlaceOf { kind, id } => {
                Reply::Place(crate::discussed::place_of(ctx, &kind, &id)?)
            }
            Query::Spots { place, list } => Reply::Spots(spots(ctx, &place, &list)?),
            Query::SpotsOf { place, pages, list } => {
                Reply::Spots(spots_of(ctx, &place, &pages, &list)?)
            }
            Query::EditingOf { page, blocks, list } => {
                Reply::Editing(editing_of(ctx, page, &blocks, &list)?)
            }
            Query::PagesOf { place, pages, list } => {
                Reply::Pages(pages_of(ctx, &place, &pages, &list)?)
            }
            Query::Alone { rest, account } => {
                Reply::Alone(crate::kept::alone(ctx, &rest, account)?)
            }
        };
        crate::kept::reply_shown(ctx, reply)
    }
}
