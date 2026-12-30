//! The network's figures: `told` keeps what computers count (`halo` tells it there), `figures` what is made of
//! a program's answers (`asked`, at a `place` in one, `looked` where its own code says them); `work` goes piece
//! by piece, `shelf` and `spread` keep it, `moved` compares days, `dashboards` lays charts out, `queries` answers.
mod asked;
mod by_trait;
mod dashboards;
mod description;
mod figures;
mod halo;
mod looked;
mod moved;
mod packed;
mod place;
mod queries;
mod reading;
mod shelf;
mod spread;
pub mod state;
mod telling;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
mod told;
mod unread;
mod words;
mod work;

use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, invalid};
use abi::role;
use abi::role::halo::Capability;
pub use description::describe;
pub use halo::MetricsHalo;
pub use metrics_contract::*;

sentence::sentences!();

pub struct Metrics;

impl Program for Metrics {
    const NAME: &'static str = PROGRAM;
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Metrics: metrics_trait));
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[
            role::SCHEDULER,
            role::OWNERSHIP,
            role::PROGRAMS,
            role::VALIDATORS,
            role::HALO,
        ],
        halo: Some(Halo {
            grants: &[Capability::Submit],
            targets: &[],
            optional: &[Capability::Counts],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Figures",
        says: "Counts what each program and this computer do, so that everybody sees when something gets slow, full or worse.",
        works_for: WorksFor::Unasked,
    });

    const ASKS: ::program::implements::Traits = ::program::asks!();

    const TABLES: &'static [Table] = state::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        let (from, to) = (from.to_owned(), to.to_owned());
        figures::renamed(ctx, &from, &to)?;
        dashboards::renamed(ctx, &from, &to)?;
        told::renamed(ctx, &from, &to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

impl Awaiting for Metrics {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Define { program, figure } => figures::define(&ctx, program, figure),
            Op::Reword {
                figure,
                title,
                meaning,
                also,
            } => figures::reword(&ctx, &figure, title, meaning, also),
            Op::Mend { figure, source } => figures::mend(&ctx, &figure, source),
            Op::End { figure } => figures::end(&ctx, &figure),
            Op::Work { work } => work::work(&ctx, work),
            Op::WorkRefused { work, refused } => {
                let scheduler = ctx.env().role(role::SCHEDULER)?.clone();
                ctx.sent_by(&scheduler)?;
                work::refused(&ctx, work, &refused.refusal.sentence)
            }
            Op::Tell { node, halo } => {
                let spreads = Vec::new();
                let tally = Tally {
                    node,
                    halo,
                    spreads,
                };
                told::tell(&ctx, tally)
            }
            Op::Tally { tally } => {
                let tally = tally.read().ok_or_else(|| {
                    invalid("this tally says something the code metrics runs here does not know")
                })?;
                told::tell(&ctx, tally)
            }
            Op::MakeDashboard { title, charts } => dashboards::make(&ctx, title, charts),
            Op::RenameDashboard { dashboard, title } => dashboards::rename(&ctx, dashboard, title),
            Op::EndDashboard { dashboard } => dashboards::end(&ctx, dashboard),
            Op::PutChart {
                dashboard,
                chart,
                before,
            } => dashboards::put(&ctx, dashboard, chart, before),
            Op::MoveChart {
                dashboard,
                number,
                before,
            } => dashboards::move_to(&ctx, dashboard, number, before),
            Op::TakeChart { dashboard, number } => dashboards::take(&ctx, dashboard, number),
        }
    }
}
