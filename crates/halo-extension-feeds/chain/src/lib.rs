//! The feeds extension's chain side: what this network follows outside itself. `following` is what
//! people ask of a feed, `looks` hands an address to a computer at its times and takes what it read,
//! `landing` keeps the newest of each thing and tells what moved, `recipes` finds how an address is
//! read, and `queries` answers.
mod following;
mod landing;
mod looks;
mod queries;
mod recipes;
pub mod state;
#[cfg(test)]
mod tests;

use ::program::requires::{Halo, OnAComputer, Requires};
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
use abi::role::halo::Capability;
pub use contract::*;

pub struct Feeds;

impl Program for Feeds {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ENDS: &'static str = Op::ENDS;
    const ANSWERS: Option<::program::answers::Answers<Query, Reply>> = Some(Query::ANSWERS);

    const REQUIRES: Requires = Requires {
        programs: &[],
        roles: &[],
        halo: Some(Halo {
            grants: &[Capability::Http, Capability::Submit],
            targets: &[],
            optional: &[],
        }),
    };

    const ON_A_COMPUTER: Option<OnAComputer> = Some(OnAComputer {
        title: "Feeds",
        says: "Reads the calendars, news feeds and public lists that people here follow.",
        has_switch: false,
    });

    const TABLES: &'static [Table] = state::TABLES;

    const ASKS: ::program::implements::Traits = ::program::asks!();

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    /// What it sends (a booking, an announcement) may be refused, and what it wrote stands.
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

impl Awaiting for Feeds {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        halo_queue::signed_by_an_account_or_node(&ctx)?;
        match op {
            Op::Try { address, recipe } => following::try_an_address(&ctx, &address, recipe),
            Op::Confirm {
                feed,
                name,
                parts,
                every,
            } => following::confirm(&ctx, feed, name, parts, every),
            Op::Change { feed, name, every } => following::change(&ctx, feed, name, every),
            Op::Again {
                feed,
                address,
                recipe,
            } => following::again(&ctx, feed, address, recipe),
            Op::Look { feed } => following::look(&ctx, feed),
            Op::Unfollow { feed } => following::unfollow(&ctx, feed),
            Op::Teach { recipe } => recipes::teach(&ctx, *recipe),
            Op::Forget { name } => recipes::forget(&ctx, name),
            Op::Open { name } => following::open(&ctx, name),
            Op::Bring { feed, things } => following::bring(&ctx, feed, things),
            Op::Read { feed, look, got } => looks::read(&ctx, feed, look, got),
            Op::Due { feed } => looks::due(&ctx, feed),
            Op::Tell { feed } => landing::tell(&ctx, feed),
            Op::Sweep { feed } => landing::sweep(&ctx, feed),
            Op::Lost { node, limit } => looks::lost(&ctx, node, limit).await,
            Op::Hear => looks::hear(&ctx),
        }
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let of = |feed: &FeedId| vec![field("feed", Value::count(*feed))];
    let (title, fields) = match op {
        Op::Try { address, .. } => (
            "Read an address outside this network",
            vec![field("address", Value::text(address))],
        ),
        Op::Confirm {
            feed, name, every, ..
        } => (
            "Follow a feed",
            vec![
                field("feed", Value::count(*feed)),
                field("name", Value::text(name)),
                field("minutes between looks", Value::count(u64::from(*every))),
            ],
        ),
        Op::Change { feed, name, every } => {
            let mut fields = of(feed);
            fields.extend(name.as_ref().map(|name| field("name", Value::text(name))));
            let every = every.map(u64::from).map(Value::count);
            fields.extend(every.map(|every| field("minutes between looks", every)));
            ("Change a feed", fields)
        }
        Op::Again { feed, address, .. } => {
            let mut fields = of(feed);
            let address = address.as_ref().map(Value::text);
            fields.extend(address.map(|address| field("address", address)));
            ("Read a feed anew", fields)
        }
        Op::Look { feed } => ("Read a feed now", of(feed)),
        Op::Unfollow { feed } => ("Follow a feed no more", of(feed)),
        Op::Teach { recipe } => (
            "Teach this network how a service is read",
            vec![
                field("recipe", Value::text(&recipe.name)),
                field("reads", Value::text(&recipe.read)),
            ],
        ),
        Op::Forget { name } => (
            "Take a recipe away",
            vec![field("recipe", Value::text(name))],
        ),
        Op::Open { name } => (
            "Open a feed to bring things to",
            vec![field("name", Value::text(name))],
        ),
        Op::Bring { feed, things } => {
            let mut fields = of(feed);
            fields.push(field("things", Value::count(things.len() as u64)));
            ("Bring things to a feed", fields)
        }
        Op::Read { feed, .. } => ("Say what a look at a feed came to", of(feed)),
        Op::Due { feed } => ("Read a feed as its time came", of(feed)),
        Op::Tell { feed } => ("Tell what moved at a feed", of(feed)),
        Op::Sweep { feed } => ("Take away what came of a feed", of(feed)),
        Op::Lost { node, limit } => (
            "Hand on the looks a node left",
            vec![
                field("node", Value::Hash(node.clone())),
                field("limit", Value::count(*limit)),
            ],
        ),
        Op::Hear => (
            "Hear from halo each node that stops running feeds",
            Vec::new(),
        ),
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
