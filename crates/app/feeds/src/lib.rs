//! Feeds from outside the network, looked at every so many minutes, and what came of them. `following` is
//! what people and agents do with one, `looking` a look from its booking to its end, `fetching` what is
//! asked of a server and what its answer comes to, `services` which page that is where people know another
//! address, `reading` a page as its entries, `text`, `moment` and `when` what those say, when they were
//! written and when they take place, `landing` what is new among them, `telling` how that is announced, `upgrade`
//! what is taken away a page a run, and `queries` and `figures` what is answered. `outside` is what is linked
//! here and stands outside, one thing for each address, whose service is looked at as a feed is.
//!
//! Nothing here reaches outside itself: the page is asked of whoever fills the egress role, so each request
//! and each answer stands on the chain, and every validator reads the same page the same way.
mod fetching;
mod figures;
mod following;
mod landing;
mod looking;
mod moment;
mod outside;
mod queries;
mod reading;
mod services;
pub mod state;
mod telling;
#[cfg(test)]
mod tests;
mod text;
mod upgrade;
mod when;

use ::program::requires::Requires;
use ::program::schema::Table;
use ::program::tools::Tools;
use ::program::{Awaiting, Ctx, Error, ExecCtx, MessageId, Outcome, Program, QueryCtx};
pub use feeds_contract::*;

use upgrade::MOVES;

sentence::sentences!();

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
        roles: &[
            egress_trait::NAME,
            subscriptions_trait::NAME,
            abi::role::SCHEDULER,
            abi::role::OWNERSHIP,
        ],
        halo: None,
    };

    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Feeds: figures_trait, outside_trait, resource_trait));
    const ASKS: ::program::implements::Traits = ::program::asks!();

    const TABLES: &'static [Table] = state::TABLES;
    const WALKS: &'static [&'static str] = &moves::names::<{ MOVES.len() }>(MOVES);

    fn calls() -> Option<::program::schema::Calls> {
        ::program::calls!()
    }

    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }

    fn init(ctx: &ExecCtx, _params: &[u8]) -> Result<(), Error> {
        moves::founded(ctx, MOVES);
        Ok(())
    }

    fn upgraded(upgrade: ::program::Upgrade) -> Result<(), Error> {
        let ctx = upgrade.may_wait();
        moves::upgraded(ctx, MOVES, upgrade.from)?;
        moves::land(ctx, &[], &Op::CarryOn, |ctx| {
            moves::carry_on(ctx, MOVES, &Op::CarryOn)
        })
    }

    fn renamed(ctx: &ExecCtx, from: &str, to: &str) -> Result<(), Error> {
        outside::kept::NAMES.follow(ctx, from, to)
    }

    /// Of what it sends (a booking, a withdrawal, an announcement), only a look that was refused leaves
    /// something to do.
    fn reply(ctx: &ExecCtx, sent: &MessageId, outcome: &Outcome) -> Result<(), Error> {
        looking::replied(ctx, sent, outcome)
    }

    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        queries::query(ctx, query)
    }
}

impl Awaiting for Feeds {
    async fn execute(ctx: Ctx, op: Op) -> Result<(), Error> {
        ctx.signed_by_an_account()?;
        match op {
            Op::Follow {
                name,
                url,
                every,
                how,
            } => following::follow(&ctx, name, url, every, how),
            Op::Change {
                name,
                url,
                every,
                how,
            } => following::change(&ctx, &name, url, every, how),
            Op::Unfollow { name } => following::unfollow(&ctx, &name),
            Op::Due { feed, booked } => looking::due(&ctx, feed, booked),
            Op::NotDue {
                feed,
                booked,
                refused,
            } => looking::not_due(&ctx, feed, booked, refused),
            Op::Look { feed, look } => looking::look(&ctx, feed, look).await,
            Op::Confirm { name } => following::confirm(&ctx, &name),
            Op::Open {
                name,
                url,
                every,
                how,
            } => following::open(&ctx, name, url, every, how),
            Op::HandIn { name, page } => following::hand_in(&ctx, &name, page),
            Op::Call {
                address,
                title,
                stands,
            } => outside::linking::call(&ctx, &address, &title, stands),
            Op::LookAgain { address } => outside::looked::look_again(&ctx, &address),
            Op::Show { address, page } => outside::linking::shows(&ctx, &address, page, None),
            Op::CarryOn => {
                moves::carry_on(&ctx, MOVES, &Op::CarryOn)?;
                upgrade::carry_on(&ctx)
            }
        }
    }
}

/// An op somebody sent by a trait.
pub fn describe_by_trait(op: &[u8]) -> Option<describe::Description> {
    use describe::{Value, field};
    use outside_trait::Op as Asked;
    let asked = ::program::implements::Called::opened::<Asked, Asked>(op)?;
    let (title, fields) = match asked {
        Asked::Shows { address, page, .. } => {
            let mut fields = vec![field("at", Value::text(address))];
            let title = page.read().map(|page| page.title);
            fields.extend(title.map(|title| field("called", Value::text(title))));
            ("Show what a linked page says of itself", fields)
        }
        Asked::Links { links, .. } => {
            let count = Value::count(links.len() as u64);
            ("Tell what is linked outside", vec![field("links", count)])
        }
    };
    Some(describe::Description {
        title: title.to_owned(),
        fields,
    })
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let named = |name: &String| field("feed", Value::text(name));
    let minutes = |every: u32| field("looked at every", Value::text(format!("{every} minutes")));
    let read_as = |how: &How| match how {
        How::Standard => field("read as", Value::text("a feed or a calendar")),
        How::List(list) => {
            let said = format!("a list, each item called by its {}", list.title);
            field("read as", Value::text(said))
        }
    };
    let of = |feed: u64| field("number", Value::count(feed));
    let at_address = |address: &String| field("at", Value::text(address));
    let (title, fields) = match op {
        Op::Follow {
            name,
            url,
            every,
            how,
        } => {
            let mut fields = vec![
                named(name),
                field("read at", Value::text(url)),
                minutes(*every),
            ];
            fields.extend(how.iter().map(read_as));
            ("Follow a feed from outside", fields)
        }
        Op::Change {
            name,
            url,
            every,
            how,
        } => {
            let mut fields = vec![named(name)];
            fields.extend(url.iter().map(|url| field("read at", Value::text(url))));
            fields.extend(every.map(minutes));
            fields.extend(how.iter().map(read_as));
            ("Change a feed and look at it again", fields)
        }
        Op::Unfollow { name } => ("Follow a feed no more", vec![named(name)]),
        Op::Due { feed, .. } => ("Look at a feed that is due", vec![of(*feed)]),
        Op::NotDue { feed, refused, .. } => {
            let because = field("because", Value::text(&refused.refusal.sentence));
            (
                "Book a look anew that did not come",
                vec![of(*feed), because],
            )
        }
        Op::Look { feed, .. } => ("Ask for a feed's page", vec![of(*feed)]),
        Op::Confirm { name } => ("Say that a feed reads right", vec![named(name)]),
        Op::Open {
            name,
            url,
            every,
            how,
        } => {
            let mut fields = vec![
                named(name),
                field("opened at", Value::text(url)),
                field("handed in every", Value::text(format!("{every} minutes"))),
            ];
            fields.extend(how.iter().map(read_as));
            ("Follow a page to hand it in", fields)
        }
        Op::HandIn { name, page } => {
            let long = field("letters", Value::count(page.chars().count() as u64));
            ("Hand in a feed's page", vec![named(name), long])
        }
        Op::CarryOn => ("Take away what ended feeds left behind", Vec::new()),
        Op::Call {
            address,
            title,
            stands,
        } => {
            let mut fields = vec![at_address(address), field("called", Value::text(title))];
            if let Some(stands) = stands {
                let is_over = match stands.over {
                    true => "yes, which ends what waits there",
                    false => "no",
                };
                let state = field("stands", Value::text(&stands.state));
                fields.extend((!stands.state.is_empty()).then_some(state));
                fields.push(field("over", Value::text(is_over)));
                let due = stands
                    .due
                    .as_ref()
                    .map(|due| format!("{} {}", due.clock, due.zone));
                fields.extend(due.map(|due| field("due", Value::text(due.trim()))));
            }
            ("Say what a linked thing outside is called", fields)
        }
        Op::LookAgain { address } => (
            "Look at a linked thing outside again",
            vec![at_address(address)],
        ),
        Op::Show { address, page } => {
            let mut fields = vec![at_address(address)];
            let title = page.read().map(|page| page.title);
            fields.extend(title.map(|title| field("called", Value::text(title))));
            ("Show what a linked page says of itself", fields)
        }
    };
    describe::Description {
        title: title.to_owned(),
        fields,
    }
}
