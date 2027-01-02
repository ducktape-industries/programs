//! Conditions on the network's figures, and who is woken once one is met. `set` is what people and agents do
//! with a trigger, `figures` what is asked of metrics, `said` what a program says of a figure of its own that
//! metrics has not come to, `weighed` what a reading says of each thing, `judging` when that turns a trigger,
//! `firing` the time it was met from its opening to its end, `answer` whether to pass it on, `saying` what to say, `talked`
//! the conversation that is told in, `telling` how all of it is announced, `accounts` what is asked of who is
//! who, and `queries` and `by_trait` what is answered.
mod accounts;
mod answer;
mod by_trait;
mod figures;
mod firing;
mod judging;
mod queries;
mod said;
mod saying;
mod set;
pub mod state;
mod talked;
mod telling;
#[cfg(test)]
mod tests;
mod weighed;

use ::program::requires::Requires;
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
pub use triggers_contract::*;

sentence::sentences!();

pub struct Triggers;

impl Program for Triggers {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[metrics_contract::PROGRAM],
        roles: &[
            subscriptions_trait::NAME,
            abi::role::SCHEDULER,
            abi::role::OWNERSHIP,
        ],
        halo: None,
    };

    const IMPLEMENTS: Option<::program::implements::Implements> = Some(::program::implements!(
        Triggers: resource_trait,
        subscriber_trait,
        notifier_trait,
        figures_trait
    ));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const ASKS_WHERE_KNOWN: &'static [&'static str] = &[agents_trait::NAME];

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
        set::renamed(ctx, from, to)
    }

    /// What it sends (a booking, an announcement, who has something) may be refused, and what it judged
    /// stands.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

impl Awaiting for Triggers {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Set { terms, in_place_of } => set::set(&ctx, terms, in_place_of, None),
            Op::SetFor {
                question,
                terms,
                in_place_of,
            } => set::set(&ctx, terms, in_place_of, Some(question)),
            Op::End { trigger } => set::end(&ctx, trigger),
            Op::Group { triggers, group } => set::group(&ctx, &triggers, group),
            Op::Found {
                trigger,
                firing,
                what,
            } => firing::found(&ctx, trigger, firing, what),
            Op::Judge { figure } => judging::judge(&ctx, &figure),
            Op::JudgeRefused { figure, refused } => judging::refused(&ctx, &figure, refused),
        }
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Set { terms, in_place_of } => (WAKES, set_to(terms, *in_place_of)),
        Op::SetFor {
            question,
            terms,
            in_place_of,
        } => {
            let mut fields = vec![field("answers", Value::text(asked(*question)))];
            fields.extend(set_to(terms, *in_place_of));
            (WAKES, fields)
        }
        Op::End { trigger } => (
            "End a trigger",
            vec![field("trigger", Value::count(*trigger))],
        ),
        Op::Group { triggers, group } => {
            let triggers = triggers.iter().map(|trigger| Value::count(*trigger));
            let mut fields: Vec<_> = triggers.map(|one| field("trigger", one)).collect();
            fields.extend(group.as_ref().map(|group| field("in", Value::text(group))));
            let title = match group {
                Some(_) => "Put triggers in a group",
                None => "Take triggers out of their group",
            };
            (title, fields)
        }
        Op::Found {
            trigger,
            firing,
            what,
        } => {
            let step = Value::text(firing_step(*trigger, *firing));
            let fields = vec![field("of", step), field("it was", Value::text(what))];
            ("Write down what had crossed a limit", fields)
        }
        Op::Judge { figure } => (
            "Judge the triggers on a figure",
            vec![field("figure", Value::text(figure))],
        ),
        Op::JudgeRefused { figure, refused } => (
            "Pass over a trigger that could not be judged",
            vec![
                field("figure", Value::text(figure)),
                field("because", Value::text(&refused.refusal.sentence)),
            ],
        ),
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}

const WAKES: &str = "Wake somebody once a figure crosses a limit";

fn set_to(terms: &Terms, in_place_of: Option<TriggerId>) -> Vec<describe::Field> {
    use describe::{Value, field};
    let mut fields = vec![
        field("tells that", Value::text(&terms.words)),
        field("why", Value::text(&terms.why)),
    ];
    let parts = terms.when.iter().map(|part| Value::text(limit(part)));
    fields.extend(parts.map(|part| field("once", part)));
    let wake = terms.wake.iter().map(|account| Value::Account(*account));
    fields.extend(wake.map(|account| field("wakes", account)));
    fields.extend(in_place_of.map(|before| field("in place of", Value::count(before))));
    fields
}

/// The question a trigger answers, for whoever signs it.
fn asked(Question { layer, asks }: Question) -> String {
    let of = match layer {
        Layer::Program => "the programs",
        Layer::App => "the app",
        Layer::Node => "a computer",
        Layer::Network => "the network",
    };
    let asks = match asks {
        Asks::Alive => "whether it is alive",
        Asks::InTime => "whether it is in time",
        Asks::Fails => "whether it fails",
        Asks::Room => "whether there is room left",
    };
    format!("of {of}, {asks}")
}

/// A part of a trigger as it is written, for whoever signs it.
fn limit(part: &Part) -> String {
    let side = match part.is {
        Is::Over(_) => "over",
        Is::Under(_) => "under",
    };
    let than = match part.is.than() {
        Than::Number(number) => number.to_string(),
        Than::WeekBefore(millionths) => {
            format!("{} of a week before", saying::share(*millionths))
        }
        Than::ShareOf { figure, millionths } => {
            format!("{} of {figure}", saying::share(*millionths))
        }
    };
    let span = match part.span {
        Span::Reading => "",
        Span::Hour => " over an hour",
        Span::Day => " over a day",
    };
    format!("{}{span} is {side} {than}", part.figure)
}
