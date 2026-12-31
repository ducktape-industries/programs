//! The program: one match over every op and one over every query, each handed to its rule; at
//! init it says that it keeps links to messages, subscribes to every task's own conversation and
//! keeps the numbering it has.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, wrong_state};
use abi::open::Open;

use crate::brief::{brief, set_brief, write_brief};
use crate::discussed::{access, label, may_post, set_threads};
use crate::heard::{announced, subscribe};
use crate::rules::{
    Opening, assign, await_instead, await_on, candidates, counts, finished, finished_between,
    involved, kinded_links, kinded_links_of, link, link_stamps, newest_in_status, newest_steps,
    note, numbered, open, participants, participants_of, retitle, river, set_link_kind, set_now,
    set_status, steps, task, unfinished, unlink, wait,
};
use crate::stages::{reach_named_stage, reach_stage, set_stages, way, write_stages};
use crate::waits::Joins;
use crate::{Op, PROGRAM, Query, Reply};

pub struct Task;

impl Program for Task {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Task: ahead_trait, figures_trait, notifier_trait, personal_trait, resource_trait, subscriber_trait, tasks_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["ducktape-industries/conversations"];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            hierarchy_trait::NAME,
            messaging_trait::NAME,
            notifications_trait::NAME,
            subscriptions_trait::NAME,
        ],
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
            subscribe(ctx)?;
            messaging_trait::keeps_links(ctx);
            hierarchy_trait::told_all(ctx);
            moves::founded(ctx, crate::upgrade::MOVES);
            Ok(())
        })
    }

    fn reply(ctx: &ExecCtx, _: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::upgrade::answered(ctx, outcome)
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        crate::state::NAMES.follow(ctx, from, to)?;
        crate::upgrade::renamed(ctx)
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
        crate::state::KEEPERS.learn(ctx, &crate::state::TASKS)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        crate::kept::query_reads(ctx, &query)?;
        let reply = match query {
            Query::Task { task: id } => Reply::Task(task(ctx, id)?),
            Query::Steps { task, page } => Reply::Steps(steps(ctx, task, &page)?),
            Query::River { page } => Reply::Tasks(river(ctx, &page)?),
            Query::Candidates { skip, page } => {
                Reply::Candidates(candidates(ctx, &skip.unwrap_or_default(), &page)?)
            }
            Query::LinkPreviews(ask) => {
                Reply::LinkPreviews(::store::labels::answer(ctx, ask, |path| {
                    crate::kept::link_label(ctx, path)
                })?)
            }
            Query::LinkEnds(ask) => Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                crate::heard::end(ctx, path)
            })?),
            Query::LinkStandings(ask) => {
                Reply::LinkStandings(::store::standings::answer(ctx, ask, |path| {
                    crate::kept::link_standing(ctx, path)
                })?)
            }
            Query::Link { tail } => Reply::Link(crate::discussed::link(&tail)),
            Query::Discussable { kind, id } => {
                Reply::Discussable(access(ctx, &kind, &id)?.map(Into::into))
            }
            Query::Label { kind, id } => Reply::Label(label(ctx, &kind, &id)?),
            Query::Involved { account, page } => Reply::Tasks(involved(ctx, account, &page)?),
            Query::Finished {
                account,
                since,
                page,
            } => Reply::Tasks(finished(ctx, account, since, &page)?),
            Query::NewestSteps { task, page } => Reply::Steps(newest_steps(ctx, task, &page)?),
            Query::Brief { task } => Reply::Brief(brief(ctx, task)?),
            Query::LinkStamps { task, page } => Reply::LinkStamps(link_stamps(ctx, task, &page)?),
            Query::Participants { task, page } => Reply::Accounts(participants(ctx, task, &page)?),
            Query::Hearing { kind, id } => {
                let access = access(ctx, &kind, &id)?;
                Reply::Hearing(access.and_then(|access| access.hearing))
            }
            Query::NewestInStatus { status, page } => {
                Reply::Tasks(newest_in_status(ctx, status, &page)?)
            }
            Query::Counts => Reply::Counts(counts(ctx)?),
            Query::Numbered { tasks, page } => Reply::Tasks(numbered(ctx, &tasks, &page)?),
            Query::KindedLinks { task, page } => {
                Reply::KindedLinks(kinded_links(ctx, task, &page)?)
            }
            Query::KindedLinksOf { task, links, page } => {
                Reply::KindedLinks(kinded_links_of(ctx, task, &links, &page)?)
            }
            Query::Alone { rest, account } => {
                Reply::Alone(crate::kept::alone(ctx, &rest, account)?)
            }
            Query::MayPost { kind, id, sender } => {
                Reply::MayPost(may_post(ctx, &kind, &id, &sender)?)
            }
            Query::Waits { tasks, page } => Reply::Waits(crate::waits::waits(ctx, &tasks, &page)?),
            Query::Recommendations { tasks, page } => {
                Reply::Recommendations(crate::recommended::recommendations(ctx, &tasks, &page)?)
            }
            Query::KeptOpen { tasks, page } => {
                Reply::KeptOpen(crate::kept_open::kept_open(ctx, &tasks, &page)?)
            }
            Query::Holds { tasks, page } => Reply::Holds(crate::waits::holds(ctx, &tasks, &page)?),
            Query::AwaitedBy { account, page } => {
                Reply::Tasks(crate::waits::awaited_by(ctx, account, &page)?)
            }
            Query::Panels(of) => {
                notifier_trait::for_the_seat(ctx)?;
                let panels = crate::panels::panels(ctx, of)?.into_iter();
                Reply::Panels(panels.map(Open::from).collect())
            }
            Query::Asks(of) => {
                notifier_trait::for_the_seat(ctx)?;
                let asks = crate::panels::asks(ctx, of)?.into_iter();
                Reply::Asks(asks.map(Open::from).collect())
            }
            Query::Stages { task } => Reply::Stages(way(ctx, task)?.map(Open::from)),
            Query::LinkProgress(ask) => Reply::LinkProgress(::store::progress::answer(
                ctx,
                ask,
                |path| crate::kept::link_progress(ctx, path),
                |progress| crate::stages::look(ctx, progress),
            )?),
            Query::LinkGlances(ask) => {
                Reply::LinkGlances(::store::glance::answer(ctx, ask, |path| {
                    crate::glance::glance(ctx, path)
                })?)
            }
            Query::ParticipantsOf { tasks, each, page } => {
                Reply::AccountsOf(participants_of(ctx, &tasks, each, &page)?)
            }
            Query::Linking { at, between, page } => {
                Reply::Linking(crate::said::linking(ctx, &at, &between, &page)?)
            }
            Query::LinkSaid(ask) => Reply::LinkSaid(crate::kept::link_said(ctx, &ask)?),
            Query::FinishedBetween { from, until, page } => {
                Reply::FinishedAt(finished_between(ctx, from, until, &page)?)
            }
            Query::Search { text, page } => Reply::Tasks(crate::search::search(ctx, &text, &page)?),
            Query::LinksFound(ask) => {
                Reply::LinksFound(::store::found::answer(ctx, ask, |typed, page| {
                    crate::search::links(ctx, typed, &page)
                })?)
            }
            Query::LinkThings(ask) => {
                Reply::LinkThings(::store::things::answer(ctx, ask, |path| {
                    crate::things::thing(ctx, path)
                })?)
            }
            Query::LinksListed(ask) => Reply::LinksListed(::store::things::listing(ask, |page| {
                crate::things::listed(ctx, &page)
            })?),
            Query::Unfinished { page } => Reply::Tasks(unfinished(ctx, &page)?),
            Query::LinkSizes(ask) => Reply::LinkSizes(::store::sizes::answer(ctx, ask, |path| {
                crate::kept::link_size(ctx, path)
            })?),
            Query::Sizes { tasks, page } => Reply::Sizes(crate::sizes::sizes(ctx, &tasks, &page)?),
            Query::Rules => Reply::Rules(Open::from(crate::kept_to::rules(ctx)?)),
        };
        crate::kept::reply_shown(ctx, reply)
    }
}

#[allow(deprecated)]
fn run(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
    match op {
        Op::CarryOn => crate::upgrade::carry_on(ctx),
        Op::Open {
            title,
            owner,
            requester,
            now,
            links,
            brief,
        } => {
            let opening = Opening {
                title,
                owner,
                requester,
                now,
                links,
                brief,
                parent: None,
                size: None,
            };
            open(ctx, opening).map(|_| ())
        }
        Op::OpenUnder {
            title,
            owner,
            requester,
            now,
            links,
            brief,
            parent,
        } => {
            let opening = Opening {
                title,
                owner,
                requester,
                now,
                links,
                brief,
                parent: Some(parent),
                size: None,
            };
            open(ctx, opening).map(|_| ())
        }
        Op::OpenSized {
            title,
            owner,
            requester,
            now,
            links,
            brief,
            parent,
            size,
        } => {
            let opening = Opening {
                title,
                owner,
                requester,
                now,
                links,
                brief,
                parent,
                size: Some(size),
            };
            open(ctx, opening).map(|_| ())
        }
        Op::SetSize { task, size } => crate::sizes::set_size(ctx, task, size),
        Op::SetNow { task, now } => set_now(ctx, task, now),
        Op::SetStatus { task, status } => set_status(ctx, task, status),
        Op::Assign { task, owner } => assign(ctx, task, owner),
        Op::Retitle { task, title } => retitle(ctx, task, title),
        Op::Link { task, link: to } => link(ctx, task, to),
        Op::Unlink { task, link } => unlink(ctx, task, link),
        Op::Note { task, text } => note(ctx, task, text),
        Op::SetBrief { task, brief } => set_brief(ctx, task, brief),
        Op::WriteBrief { task, brief, over } => write_brief(ctx, task, brief, over),
        Op::SetLinkKind { task, link, kind } => set_link_kind(ctx, task, link, kind),
        Op::SetThreads { on } => set_threads(ctx, on),
        Op::SetRules { rules, over } => crate::kept_to::set_rules(ctx, rules.as_deref(), &over),
        Op::Hand { task, .. } => Err(wrong_state(format!(
            "a task says who does it and not in which of their conversations: whoever runs the agent binds the conversation to task {task} first (harness bind), then assign sets its owner, who goes on with it there"
        ))),
        Op::Kept { rest } => crate::kept::kept(ctx, &rest),
        Op::Await {
            task,
            link,
            awaited,
        } => await_on(ctx, task, link, awaited, Joins::InPlaceOfAll),
        Op::AwaitAlso {
            task,
            link,
            awaited,
        } => await_on(ctx, task, link, awaited, Joins::Beside),
        Op::AwaitInstead {
            task,
            link,
            awaited,
            instead_of,
        } => await_instead(ctx, task, link, awaited, instead_of),
        Op::Hold { task, link, until } => wait(ctx, task, link, Some(until), Joins::Holding),
        Op::Clear {
            task,
            link,
            account,
            asked,
        } => crate::waits::clear(ctx, task, link, account, asked),
        Op::Recommend {
            task,
            link,
            recommended,
            over,
        } => crate::recommended::recommend(ctx, task, link, recommended, over),
        Op::Answer {
            task,
            link,
            recommended,
            takes,
        } => crate::recommended::answer(ctx, task, link, &recommended, &takes),
        Op::KeepOpen { task, until } => crate::kept_open::keep_open(ctx, task, until),
        Op::Announced(activity) => {
            subscriber_trait::handed(ctx)?;
            announced(ctx, activity)
        }
        Op::SetStages { task, stages, at } => set_stages(ctx, task, stages, at),
        Op::ReachStage { task, at } => reach_stage(ctx, task, at),
        Op::WriteStages {
            task,
            stages,
            at,
            over,
        } => write_stages(ctx, task, stages, at, over),
        Op::ReachNamedStage { task, at, name } => reach_named_stage(ctx, task, at, name),
    }
}
