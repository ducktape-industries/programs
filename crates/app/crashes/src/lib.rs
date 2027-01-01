//! crashes: whether a crash report of an app is this network's to mend (`made_here`), and which computers keep
//! crashes nobody has read, with the reads that wait for one of them (`reading`). The reports are not here:
//! whoever sends one has no account and may have made it up, so they lie on the computer that takes them.
mod by_trait;
mod figures;
mod made_here;
mod reading;
#[cfg(test)]
mod tests;

use ::program::requires::{Halo, OnAComputer, Requires, WorksFor};
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, Program, QueryCtx};
use abi::role::halo::Capability;
use halo_queue::Delivery;
use halo_role::Class;

pub use crashes_contract::*;

sentence::sentences!();

pub struct Crashes;

fn open_lanes(ctx: &ExecCtx) -> Result<(), Error> {
    halo_role::open_lane(ctx, LANE, Class::Client)
}

impl Program for Crashes {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[forge_trait::NAME, abi::role::SCHEDULER],
        halo: Some(Halo {
            grants: &[Capability::Lane, Capability::Submit, Capability::Workdir],
            targets: &[],
            optional: &[],
        }),
    };
    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Crash reports",
        says: "Takes crash reports of the app this workspace makes from anyone on the internet, and keeps them in a folder of its own.",
        works_for: WorksFor::Unasked,
    });

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Crashes: figures_trait, pending_trait, placed_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();
    const LANDS_AFTER: &'static [&'static str] = &["halo"];

    const TABLES: &'static [Table] = reading::TABLES;

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, params: &[u8]) -> Result<(), Error> {
        made_here::params(params)?;
        open_lanes(ctx)
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        open_lanes(upgrade.may_wait())
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        halo_queue::renamed(ctx, from, to)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        Ok(match query {
            Query::Unread => Reply::Unread(reading::unread(ctx)?),
            Query::Takes { app, program } => {
                Reply::Takes(made_here::takes(ctx, &app, program.as_ref())?)
            }
        })
    }
}

impl Awaiting for Crashes {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_role::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Arrived { from } => reading::arrived(&ctx, from),
            Op::Read { node, from } => reading::read(&ctx, node, from, Delivery::Whole).await,
            Op::Answer { id, found } => reading::answer(&ctx, id, found).await,
            Op::Lost { node, limit } => reading::lost(&ctx, node, limit).await,
            Op::OpenLanes => open_lanes(&ctx),
        }
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Description, Value, field};
    let of = |node: &[u8]| field("computer", Value::text(abi::hex(node)));
    let (title, fields) = match op {
        Op::Arrived { from } => (
            "Say that a crash report came".to_owned(),
            vec![field("number", Value::count(*from))],
        ),
        Op::Read { node, from } => (
            "Read crash reports".to_owned(),
            vec![of(node), field("from", Value::count(*from))],
        ),
        Op::Answer { id, found } => {
            let found = match found {
                Found::Page(page) => {
                    let crashes = page.read().map_or(0, |page| page.crashes.len());
                    field("crashes", Value::count(crashes as u64))
                }
                Found::Failed(why) => field("failed", Value::text(why)),
            };
            (format!("Answer read {id}"), vec![found])
        }
        Op::Lost { node, .. } => (
            "End the reads a computer left open".to_owned(),
            vec![of(node)],
        ),
        Op::OpenLanes => ("Open the lane crash reports come over".to_owned(), vec![]),
    };
    Description { title, fields }
}
