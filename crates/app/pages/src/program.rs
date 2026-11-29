//! The program: every op acts as the account the host resolved, and every op and query is handed
//! to its rule.
use ::program::schema::Return;
use ::program::tools::{Described, Tools};
use ::program::{Error, ExecCtx, Program, QueryCtx};

use crate::history::{
    authors, block_runs, editing, freeze, frozen, index_history, runs, shapes, unseen, versions,
};
use crate::notes::{comment, followers, move_notes, move_threads, notes, reply, resolve, threads};
use crate::rules::{blocks, create_page, edit, link_label, page, pages, remove_page, since};
use crate::seen::{behind, cursor, seen};
use crate::tree::{index_tree, move_page, tree};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Pages;

impl Program for Pages {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::CreatePage {
                page,
                place,
                parent,
                title,
            } => create_page(ctx, page, place, parent, title),
            Op::Edit { page, tag, edits } => edit(ctx, page, tag, edits),
            Op::Freeze { page, note, marks } => freeze(ctx, page, note, marks),
            Op::Seen { page, seq } => seen(ctx, page, seq),
            Op::Comment {
                page,
                block,
                text,
                marks,
            } => comment(ctx, page, block, text, marks),
            Op::Reply {
                page,
                thread,
                text,
                marks,
            } => reply(ctx, page, thread, text, marks),
            Op::Resolve {
                page,
                thread,
                resolved,
            } => resolve(ctx, page, thread, resolved),
            Op::RemovePage { page } => remove_page(ctx, page),
            Op::IndexHistory { list } => index_history(ctx, list),
            Op::MovePage {
                page,
                parent,
                after,
            } => move_page(ctx, page, parent, after),
            Op::IndexTree { list } => index_tree(ctx, list),
            Op::MoveThreads { list } => move_threads(ctx, list),
            Op::MoveNotes { list } => move_notes(ctx, list),
        }
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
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
            Query::Threads { page, block, list } => {
                Reply::Threads(threads(ctx, page, block, &list)?)
            }
            Query::Notes { page, thread, list } => Reply::Notes(notes(ctx, page, thread, &list)?),
            Query::Editing { page, list } => Reply::Editing(editing(ctx, page, &list)?),
            Query::BlockRuns { page, block, list } => {
                Reply::BlockRuns(block_runs(ctx, page, block, &list)?)
            }
            Query::Authors { page, list } => Reply::Authors(authors(ctx, page, &list)?),
            Query::Cursor { account, page } => Reply::Cursor(cursor(ctx, account, page)?),
            Query::Tree { place, list } => Reply::Pages(tree(ctx, &place, &list)?),
            Query::Followers { page, list } => Reply::Followers(followers(ctx, page, &list)?),
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    link_label(ctx, path)
                })?)
            }
        })
    }
}

#[cfg(feature = "program")]
::program::export!(Pages);
