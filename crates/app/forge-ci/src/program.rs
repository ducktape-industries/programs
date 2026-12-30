//! The program: every op and every query, each handed to its rule. A refusal of what forge-ci sends
//! is absorbed, so a status forge does not take undoes no check; one that kept a check from its
//! runner ends the check.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};

use crate::{Op, PROGRAM, Query, Reply};
use crate::{checks, enrolment, events, hearing, offers, queries, runs, state};

pub struct ForgeCi;

impl Program for ForgeCi {
    const NAME: &'static str = PROGRAM;
    const FILLS: &'static [&'static str] = &[forge_ci_contract::ROLE];
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const LANDS_AFTER: &'static [&'static str] = &["programs"];
    const TABLES: &'static [::program::schema::Table] = state::TABLES;

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            forge_contract::ROLE,
            ::program::abi::role::SCHEDULER,
            messaging_trait::NAME,
            runner_trait::NAME,
        ],
        halo: None,
    };

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(ForgeCi: subscriber_trait, figures_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        enrolment::arrived(ctx)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        checks::unheard_run_again(upgrade.may_wait())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        state::NAMES.follow(ctx, from, to)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        offers::handed(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::answer(ctx, query)
    }
}

impl Awaiting for ForgeCi {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Enroll { repo, change } => enrolment::enroll(&ctx, repo, change).await,
            Op::Trigger { repo, commit } => runs::trigger(&ctx, &repo, &commit),
            Op::Rerun { check } => checks::rerun(&ctx, check),
            Op::Stop { run } => checks::stop(&ctx, run),
            Op::Claim { check, at } => offers::claim(&ctx, check, at),
            Op::Report {
                check,
                ended,
                summary,
                log,
                outputs,
            } => offers::report(&ctx, check, ended, summary, log, outputs),
            Op::Untaken { check, why } => offers::untaken(&ctx, check, why),
            Op::Told { check, event } => offers::told(&ctx, check, &event),
            Op::Heard(event) => events::happened(&ctx, vec![event]).await,
            Op::Happened { events } => events::happened(&ctx, events).await,
            Op::Act { event } => events::act(&ctx, None, event).await,
            Op::ActFor { ask, event } => events::act(&ctx, Some(ask), event).await,
            Op::NotActed {
                ask,
                event,
                refused,
            } => events::not_acted(&ctx, ask, &event, &refused),
            Op::Make { event } => events::make(&ctx, &event),
            Op::Hand { check } => offers::hand(&ctx, check).await,
            Op::Withdraw { repo } => enrolment::withdraw(&ctx, &repo),
            Op::Start { repo, change } => enrolment::start(&ctx, repo, change).await,
            Op::StartAnnounced { repo, address } => hearing::start(&ctx, &repo, &address),
            Op::NotStarted {
                repo,
                address,
                refused,
            } => hearing::not_started(&ctx, &repo, &address, &refused),
        }
    }
}
