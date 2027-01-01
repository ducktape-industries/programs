//! The program: every op and every query, each handed to its rule.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::open::Open;

use crate::rules::{
    actions, approval, ask, ask_from, asked, came_from, choice, decided, decline, ends, glance,
    history, label, pass_on, preview, ran, settle, stands, status, suggestions, voted, waiting,
    waiting_for, withdraw, withdraw_choice, words,
};
use crate::state::{
    AHEAD, ANSWERED, APPROVALS, ASKED, CALLED, CHOICES, FROM, MOVED, NAMES, NEXT, PASSED, VOTES,
    WAITING, WITHOUT_GUARD,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Approvals;

impl Program for Approvals {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Approvals: ahead_trait, approvals_trait, deeds_trait, notifier_trait, subscriber_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const ASKS_WHERE_KNOWN: &'static [&'static str] = &[messaging_trait::NAME, rooms_trait::NAME];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[notifications_trait::NAME, subscriptions_trait::NAME],
        halo: None,
    };

    const LANDS_AFTER: &'static [&'static str] = &["programs"];
    const TABLES: &'static [::program::schema::Table] = &[
        moves::TABLES[0],
        moves::TABLES[1],
        moves::TABLES[2],
        moves::TABLES[3],
        moves::TABLES[4],
        APPROVALS.table(),
        NEXT.table(),
        WAITING.table(),
        ASKED.table(),
        ANSWERED.table(),
        CHOICES.table(),
        NAMES.table(),
        MOVED.table(),
        VOTES.table(),
        FROM.table(),
        CALLED.table(),
        PASSED.table(),
        AHEAD.table(),
        WITHOUT_GUARD.table(),
        crate::state::ABOUT.table(),
        crate::state::HEARS.table(),
        crate::state::PLACES.table(),
        crate::state::AGAIN.table(),
        crate::state::FIRST.table(),
        crate::state::LATEST.table(),
    ];
    const WALKS: &'static [&'static str] =
        &moves::names::<{ crate::upgrade::MOVES.len() }>(crate::upgrade::MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, crate::upgrade::MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.ctx();
        moves::upgraded(ctx, crate::upgrade::MOVES, upgrade.from)?;
        crate::upgrade::upgraded(ctx)
    }

    /// A role that knows no panels refuses them alone, and what registered them stands.
    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        crate::ahead::came_back(ctx, id, outcome)
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        if approvals_contract::counts(&op) {
            identity_role::by_guard(ctx)?;
        }
        match op {
            Op::Ask {
                target,
                why,
                signers,
            } => ask(ctx, target, why, signers).map(drop),
            Op::AskFrom {
                target,
                why,
                signers,
                from,
            } => ask_from(ctx, target, why, signers, from).map(drop),
            Op::AskDecision {
                asks,
                decision,
                signers,
                from,
            } => crate::decisions::ask(ctx, asks, decision, signers, from),
            Op::AnswerDecision { n, answer } => crate::decisions::answer(ctx, n, answer),
            Op::AnsweredAt { n, at } => crate::decisions::answered_at(ctx, n, at),
            Op::TellEarlier { n } => crate::decisions::tell_earlier(ctx, n),
            Op::Decline { n } => decline(ctx, n),
            Op::Withdraw { n } => withdraw(ctx, n),
            Op::Ran { n } => ran(ctx, n, Vec::new()),
            Op::RanAs { n, called } => ran(ctx, n, called),
            Op::PassOn { n, to } => pass_on(ctx, n, to),
            Op::CarryOn => crate::upgrade::carry_on(ctx),
            Op::Settle { key, by, approved } => settle(ctx, key, by, approved),
            Op::WithdrawChoice { key } => withdraw_choice(ctx, key),
            Op::Decided { role, op, refused } => decided(ctx, role, op, refused),
            Op::Voted { role, op, came } => voted(ctx, role, op, came),
        }
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        NAMES.follow(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        match query {
            Query::DecisionContext { n } => Ok(Reply::Context(crate::DecisionContext {
                next: crate::state::AGAIN.get(ctx, &n)?,
                work: crate::decisions::title(ctx, n),
            })),
            Query::Request { n } => Ok(Reply::Request(approval(ctx, n)?.map(Open::from))),
            Query::Answers { signer, page } => Ok(Reply::Answers(
                history(ctx, signer, &page)?.map(Open::from).into(),
            )),
            Query::SentBy { by, page } => {
                Ok(Reply::SentBy(asked(ctx, by, &page)?.map(Open::from).into()))
            }
            Query::Approval { n } => Ok(Reply::Approval(
                approval(ctx, n)?.and_then(crate::Request::signature),
            )),
            Query::Waiting { signer, page } => Ok(Reply::Approvals(
                waiting(ctx, signer, &page)?.filter_map(crate::Request::signature),
            )),
            Query::WaitingFor { signer, page } => {
                Ok(Reply::Requests(waiting_for(ctx, signer, &page)?.into()))
            }
            Query::Numbered { requests, page } => {
                let page = suggestions(ctx, &requests, &page)?;
                Ok(Reply::Suggestions(page.map(Open::from).into()))
            }
            Query::Asked { by, page } => Ok(Reply::Approvals(
                asked(ctx, by, &page)?.filter_map(crate::Request::signature),
            )),
            Query::History { signer, page } => Ok(Reply::History(
                history(ctx, signer, &page)?.filter_map(crate::PastAnswer::signature),
            )),
            Query::LinkPreviews(ask) => Ok(Reply::LinkPreviews(::store::labels::answer(
                ctx,
                ask,
                |path| label(ctx, path),
            )?)),
            Query::LinkOrigins(ask) => Ok(Reply::LinkOrigins(::store::labels::answer(
                ctx,
                ask,
                |path| came_from(ctx, path),
            )?)),
            Query::LinkPreview { path, .. } => Ok(Reply::LinkPreview(preview(ctx, &path)?)),
            Query::LinkActions { path, reader } => {
                Ok(Reply::LinkActions(actions(ctx, &path, reader)?))
            }
            Query::Words { change } => {
                notifier_trait::for_the_seat(ctx)?;
                Ok(Reply::Words(words(ctx, &change.0)?.map(Box::new)))
            }
            Query::Panels(of) => {
                notifier_trait::for_the_seat(ctx)?;
                let panels = crate::panels::panels(ctx, of)?.into_iter();
                Ok(Reply::Panels(panels.map(Open::from).collect()))
            }
            Query::Asks(of) => {
                notifier_trait::for_the_seat(ctx)?;
                let asks = crate::panels::asks(ctx, of)?.into_iter();
                Ok(Reply::Asks(asks.map(Open::from).collect()))
            }
            Query::LinkStatus { path } => Ok(Reply::LinkStatus(status(ctx, &path)?)),
            Query::LinkStandings(ask) => Ok(Reply::LinkStandings(::store::standings::answer(
                ctx,
                ask,
                |path| stands(ctx, path),
            )?)),
            Query::LinkGlances(ask) => Ok(Reply::LinkGlances(::store::glance::answer(
                ctx,
                ask,
                |path| glance(ctx, path),
            )?)),
            Query::Choice { program, key } => Ok(Reply::Choice(choice(ctx, &program, key)?)),
            Query::LinkEnds(ask) => Ok(Reply::LinkEnds(::store::ends::answer(ctx, ask, |path| {
                ends(ctx, path)
            })?)),
        }
    }
}
