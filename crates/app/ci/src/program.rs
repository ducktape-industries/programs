//! The program: every op and every query, each handed to its rule. A refusal of what ci sends is
//! absorbed, so a status forge does not take undoes no check; one that kept a check from its runner
//! ends the check.
use ::program::requires::Requires;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, decoded};

use crate::{Op, PROGRAM, Params, Query, Reply};
use crate::{checks, enrolment, events, offers, queries, runs, state};

pub struct Ci;

impl Program for Ci {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const TABLES: &'static [::program::schema::Table] = state::TABLES;

    const REQUIRES: Requires = Requires {
        programs: &[
            forge_contract::PROGRAM,
            conversations_contract::PROGRAM,
            scheduler_contract::PROGRAM,
        ],
        halo: None,
    };

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        decoded::<Params>(PROGRAM, "Params", params)?;
        enrolment::arrived(ctx)
    }

    fn reply(ctx: &ExecCtx, id: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        offers::handed(ctx, id, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::answer(ctx, query)
    }
}

impl Awaiting for Ci {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        match op {
            Op::Enroll { repo, change } => enrolment::enroll(&ctx, repo, change).await,
            Op::Trigger { repo, commit } => runs::trigger(&ctx, &repo, &commit),
            Op::Rerun { check } => checks::rerun(&ctx, check),
            Op::Claim { check, at } => offers::claim(&ctx, check, at),
            Op::Report {
                check,
                ended,
                summary,
                log,
                outputs,
            } => offers::report(&ctx, check, ended, summary, log, outputs),
            Op::Heard(event) => events::heard(&ctx, event).await,
            Op::Act { event } => events::act(&ctx, event).await,
            Op::Make { event } => events::make(&ctx, &event),
            Op::Hand { check } => offers::hand(&ctx, check).await,
            Op::Withdraw { repo } => enrolment::withdraw(&ctx, &repo),
            Op::Start { repo, change } => enrolment::start(&ctx, repo, change).await,
        }
    }
}
