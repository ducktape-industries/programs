//! The program: forge's root subscribed to from `init`, then one match over every op and one
//! over every query, each handed to its rule.
use ::program::tools::Tools;
use ::program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, Reply as Wanted};

use crate::rules::{
    announced, asks, check, checks, claim, migrate, needs, outputs, outputs_of, queued, register,
    release_old_outputs, replied, report, rerun, retire, run, runners, runs, trigger,
};
use crate::{Op, PROGRAM, Query, Reply};

pub struct Actions;

impl Program for Actions {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);
    const TABLES: &'static [::program::schema::Table] = crate::kept::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        let seat = subscriptions_contract::seated(ctx.env());
        let root = ducklink::path(forge_contract::PROGRAM, &[]);
        let (Some(seat), Some(address)) = (seat, root) else {
            return Ok(());
        };
        let subscribe = subscriptions_contract::Op::Subscribe {
            address,
            deliver: crate::announced_as(),
        };
        ctx.emit(seat, &subscribe, Wanted::None);
        Ok(())
    }

    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        match op {
            Op::Watched(_) => Err(::program::unauthorized(
                "actions hears forge at the subscriptions role",
            )),
            Op::Trigger { repo, commit } => trigger(ctx, &repo, &commit),
            Op::Register { labels, deliver } => register(ctx, labels, deliver),
            Op::Claim { check } => claim(ctx, check),
            Op::Report {
                check,
                state,
                summary,
                log,
            } => report(ctx, check, state, summary, log),
            Op::Rerun { check } => rerun(ctx, check),
            Op::Preview { .. } => Err(::program::wrong_state(
                "Preview is retired; trigger checks on an explicit source commit",
            )),
            Op::Outputs { check, files } => outputs(ctx, check, files),
            Op::ReleaseOldOutputs => release_old_outputs(ctx),
            Op::Migrate { limit } => migrate(ctx, limit),
            Op::Retire { from } => retire(ctx, from),
            Op::Announced(activity) => announced(ctx, activity),
        }
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        replied(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Check { id } => Reply::Check(check(ctx, id)?),
            Query::Checks { repo, commit, page } => {
                Reply::Checks(checks(ctx, &repo, &commit, &page)?)
            }
            Query::Queued { page } => Reply::Queued(queued(ctx, &page)?),
            Query::Run { id } => Reply::Run(run(ctx, id)?),
            Query::Runners { page } => Reply::Runners(runners(ctx, &page)?),
            Query::Asks { check } => Reply::Asks(asks(ctx, check)?),
            Query::Needs { check } => Reply::Needs(needs(ctx, check)?),
            Query::Outputs { check } => Reply::Outputs(outputs_of(ctx, check)?),
            Query::Runs { repo, event, page } => Reply::Runs(runs(ctx, &repo, &event, &page)?),
        })
    }
}
