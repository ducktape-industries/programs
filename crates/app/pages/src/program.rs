//! The program: every op acts as the account the host resolved, and every op and query is handed
//! to its rule.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, Program, QueryCtx};
use abi::open::Open;

use resource_trait::before::Linked;

use crate::discussed::{access, follow, label, may_post, part_label, retell};
use crate::history::{
    authors, block_runs, changed_since, editing, editing_of, freeze, frozen, run_blocks, run_heads,
    runs, shapes, unseen, versions,
};
use crate::people::{prepare, presence, show_place};
use crate::rules::{
    Found, blocks, bring_back, create_page, edit, page, pages, pages_of, remove_page, removed_by,
    removed_pages, reword, since, titles, write_markdown,
};
use crate::search::search;
use crate::seen::{behind, cursor, seen};
use crate::translations;
use crate::{Held, Op, PROGRAM, Query, Reply};

pub struct Pages;

impl Program for Pages {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Pages: notifier_trait, pages_trait, personal_trait, resource_trait, shareable_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const ASKS_WHERE_KNOWN: &'static [&'static str] = &[agents_trait::NAME];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[hierarchy_trait::NAME, messaging_trait::NAME],
        halo: None,
    };
    const TABLES: &'static [::program::schema::Table] = crate::state::TABLES;
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        crate::state::KEEPERS.founded(ctx);
        moves::land(ctx, crate::upgrade::ASKS, &Op::CarryOn, |ctx| {
            moves::founded(ctx, crate::upgrade::MOVES);
            hierarchy_trait::told_all(ctx);
            Ok(())
        })
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        crate::kept::op_writes(ctx, &op)?;
        run(ctx, op)?;
        crate::state::KEEPERS.learn(ctx, &crate::state::PAGES)
    }

    #[allow(deprecated)]
    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        crate::kept::query_reads(ctx, &query)?;
        let reply = match query {
            Query::Page { page: id } => Reply::Page(page(ctx, id)?),
            Query::Blocks { page, list } => Reply::Blocks(blocks(ctx, page, &list)?),
            Query::Since { page, after, limit } => Reply::Since(since(ctx, page, after, limit)?),
            Query::Placed { place, list } => Reply::Pages(pages(ctx, &place, &list)?),
            Query::Runs { page, list } => Reply::Runs(runs(ctx, page, &list)?),
            Query::RunHeads { page, list } => Reply::RunHeads(run_heads(ctx, page, &list)?),
            Query::RunBlocks { page, run, list } => {
                Reply::RunBlocks(run_blocks(ctx, page, run, &list)?)
            }
            Query::ChangedSince { page, n, list } => {
                Reply::Changed(changed_since(ctx, page, n, &list)?)
            }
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
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    crate::kept::link_label(ctx, path)
                })?)
            }
            Query::Discussable { kind, id } => {
                Reply::Discussable(access(ctx, &kind, &id)?.map(Into::into))
            }
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(may_post(ctx, &kind, &id, &sender)?)
            }
            Query::Label { kind, id } => Reply::Label(label(ctx, &kind, &id)?),
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Reply::Words(crate::discussed::words(ctx, &change.0)?.map(Box::new))
            }
            Query::Held { .. } => Reply::Held(Held {
                rows: Vec::new(),
                through: Vec::new(),
            }),
            Query::Holds { .. } => Reply::Holds(false),
            Query::Hearing { kind, id } => {
                let access = access(ctx, &kind, &id)?;
                Reply::Hearing(access.and_then(|access| access.hearing))
            }
            Query::Link { tail } => {
                let at = crate::discussed::link_place(&tail);
                Reply::Link(at.filter(|at| at.anchor.is_empty()).map(|at| Linked {
                    kind: at.resource.kind,
                    id: at.resource.id,
                    seq: None,
                }))
            }
            Query::LinkPlace { tail } => Reply::Place(crate::discussed::link_place(&tail)),
            Query::PartLabel { kind, id, anchor } => {
                Reply::Label(part_label(ctx, &kind, &id, &anchor)?)
            }
            Query::Search { place, text, list } => Reply::Hits(search(ctx, &place, &text, &list)?),
            Query::LinksFound(ask) => {
                Reply::LinksFound(::store::found::answer(ctx, ask, |typed, list| {
                    crate::search::links(ctx, typed, &list)
                })?)
            }
            Query::LinkThings(ask) => {
                Reply::LinkThings(::store::things::answer(ctx, ask, |path| {
                    crate::things::thing(ctx, path)
                })?)
            }
            Query::LinksListed(ask) => Reply::LinksListed(::store::things::listing(ask, |list| {
                crate::things::listed(ctx, &list)
            })?),
            Query::PlaceOf { kind, id } => {
                Reply::Place(crate::discussed::place_of(ctx, &kind, &id)?)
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
            Query::Titles { place, list } => Reply::Titles(titles(ctx, &place, &list)?),
            Query::Removed { account, list } => Reply::Removed(removed_pages(ctx, account, &list)?),
            Query::RemovedBy { page } => Reply::RemovedBy(removed_by(ctx, page)?),
            Query::ToTranslate { page, language } => {
                Reply::ToTranslate(translations::to_translate(ctx, page, &language)?)
            }
            Query::Translated {
                page,
                language,
                list,
            } => Reply::Translated(translations::translated(ctx, page, &language, &list)?),
            Query::Translations { page, list } => {
                Reply::Translations(translations::languages(ctx, page, &list)?)
            }
            Query::LinkStandings(ask) => {
                Reply::LinkStandings(::store::standings::answer(ctx, ask, |path| {
                    translations::standing(ctx, path)
                })?)
            }
            Query::Presence { page, account } => {
                let presence = presence(ctx, page, account)?;
                Reply::Presence(presence.map(|presence| Open::of(&presence)))
            }
        };
        crate::kept::reply_shown(ctx, reply)
    }
}

#[allow(deprecated)]
fn run(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::CarryOn => crate::upgrade::carry_on(ctx),
        Op::CreatePage {
            page,
            place,
            parent,
            title,
        } => {
            create_page(ctx, page, place, parent, title)?;
            let by = ctx.sender_account()?;
            follow(ctx, page, by);
            crate::workspace::register_made(ctx, page, by, parent);
            Ok(())
        }
        Op::Edit { page, tag, edits } => {
            edit(ctx, page, tag, edits)?;
            crate::kept::wrote(ctx, page)
        }
        Op::Freeze { page, note, marks } => freeze(ctx, page, note, marks),
        Op::Seen { page, seq } => seen(ctx, page, seq),
        Op::RemovePage { page } => {
            if remove_page(ctx, page)? == Found::SoAlready {
                return Ok(());
            }
            retell(ctx, page)?;
            crate::workspace::end(ctx, page);
            crate::people::refresh(ctx, page)
        }
        Op::BringBack { page } => {
            if bring_back(ctx, page)? == Found::SoAlready {
                return Ok(());
            }
            retell(ctx, page)?;
            crate::workspace::bring_back(ctx, page);
            crate::people::refresh(ctx, page)
        }
        Op::Handed { .. } => Ok(()),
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
        Op::Reword { page, tag, changes } => {
            reword(ctx, page, tag, changes)?;
            crate::kept::wrote(ctx, page)
        }
        Op::Kept { rest } => crate::kept::kept(ctx, &rest),
        Op::PrepareLive { page } => prepare(ctx, page),
        Op::ShowPlace { shown } => show_place(ctx, shown),
        Op::AskTranslation { page, language } => translations::ask(ctx, page, &language),
        Op::Translate {
            page,
            language,
            parts,
        } => translations::translate(ctx, page, &language, parts),
    }
}
