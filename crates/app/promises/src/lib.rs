//! What this network agreed to keep. `agreed` is what people do with a promise, `hearing` where
//! promises listens and what it takes down there, `counting` what that comes to and whether a promise
//! still holds, `work` the task a broken one opens, `answer` who takes it, `telling` how it is announced, and `queries`,
//! `discussed` and `by_trait` what is answered.
mod agreed;
mod answer;
mod by_trait;
mod counting;
mod discussed;
mod hearing;
mod queries;
pub mod state;
mod telling;
#[cfg(test)]
mod tests;
mod work;

use ::program::requires::Requires;
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
pub use promises_contract::*;

pub struct Promises;

impl Program for Promises {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            subscriptions_trait::NAME,
            tasks_trait::NAME,
            abi::role::SCHEDULER,
            abi::role::OWNERSHIP,
        ],
        halo: None,
    };

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Promises: resource_trait, subscriber_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const ASKS_WHERE_KNOWN: &'static [&'static str] = &[agents_trait::NAME, messaging_trait::NAME];

    const TABLES: &'static [Table] = state::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(_: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        state::NAMES.follow(ctx, from, to)
    }

    /// What it sends (a booking, an announcement) may be refused, and what it wrote stands.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

impl Awaiting for Promises {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Propose { terms, over } => agreed::propose(&ctx, terms, over),
            Op::Agree { promise } => agreed::agree(&ctx, promise),
            Op::End { promise } => agreed::end(&ctx, promise),
            Op::Report {
                promise,
                kept,
                said,
            } => counting::report(&ctx, promise, kept, said),
            Op::Announced(activity) => {
                subscriber_trait::handed(&ctx)?;
                hearing::announced(&ctx, activity)
            }
            Op::Due { promise, address } => counting::due(&ctx, promise, &address),
            Op::Count { which } => counting::count(&ctx, which),
            Op::Tend { promise, case } => work::tend(&ctx, promise, case).await,
            Op::Sweep { promise, after } => agreed::sweep(&ctx, promise, after),
            Op::CountRefused { which, refused } => counting::refused(&ctx, which, &refused),
        }
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let of = |promise: &PromiseId| vec![field("promise", Value::count(*promise))];
    let (title, fields) = match op {
        Op::Propose { terms, over } => {
            let share = format!("{} of the last {}", terms.share.kept, terms.share.of);
            let mut fields = vec![
                field("promise", Value::text(&terms.words)),
                field("why", Value::text(&terms.why)),
                field("have to be kept", Value::text(share)),
            ];
            let measured = terms.measure.at();
            fields.extend(measured.map(|at| field("measured at", Value::text(at))));
            let seconds = terms.measure.seconds().map(Value::count);
            fields.extend(seconds.map(|seconds| field("in seconds", seconds)));
            let takers = terms.takers.iter().map(|taker| Value::Account(*taker));
            fields.extend(takers.map(|taker| field("taken up by", taker)));
            fields.extend(over.map(|over| field("in place of", Value::count(over))));
            ("Propose something to keep", fields)
        }
        Op::Agree { promise } => ("Agree to a promise for the workspace", of(promise)),
        Op::End { promise } => ("End a promise", of(promise)),
        Op::Report {
            promise,
            kept,
            said,
        } => {
            let mut fields = of(promise);
            fields.push(field(
                "it was",
                Value::text(match kept {
                    true => "kept",
                    false => "broken",
                }),
            ));
            fields.push(field("found", Value::text(said)));
            ("Say whether a promise was kept", fields)
        }
        Op::Announced(activity) => (
            "Hear what was announced",
            vec![field("announced", Value::text(&activity.text))],
        ),
        Op::Due { promise, address } => {
            let mut fields = of(promise);
            fields.push(field("at", Value::text(address)));
            ("Count what is late", fields)
        }
        Op::Count { which } => {
            let whose = match which {
                Which::Agreed => "the promises agreed to",
                Which::Proposed => "the proposals",
            };
            let fields = vec![field("for", Value::text(whose))];
            ("Count what was announced", fields)
        }
        Op::CountRefused { refused, .. } => {
            let why = Value::text(&refused.refusal.sentence);
            (
                "Pass over what could not be counted",
                vec![field("since", why)],
            )
        }
        Op::Tend { promise, case } => {
            let mut fields = of(promise);
            fields.extend(case.as_ref().map(|at| field("for", Value::text(at))));
            (
                "Bring the work on a promise in line with how it stands",
                fields,
            )
        }
        Op::Sweep { promise, .. } => ("Take away what counts no more", of(promise)),
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
