//! The feeds extension's placed code: it follows the looks handed to this node, makes them all at
//! once, and says of each what it came to. It keeps nothing: what a feed holds already is the
//! chain's to say, and only what is new or other than that is carried back.
mod calendar;
mod fetch;
mod forms;
mod hosted;
mod items;
mod look;
mod moments;
mod page;
mod rules;
#[cfg(test)]
mod tests;

use abi::role::halo::{Event, FollowAsk, Heads};
use feeds::state::HANDED;
use feeds::{FeedId, Got, Handed, Op, Why};
use halo_queue::FOLLOWED;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx, decoded};

pub struct FeedsHalo;

impl Program for FeedsHalo {
    const NAME: &'static str = feeds::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for FeedsHalo {
    const HEADS: Heads = Heads::None;
}

type Mine = (FeedId, Handed);
type Written = (Vec<u8>, Option<Vec<u8>>);

impl Awaiting for FeedsHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => followed(&ctx).await,
            Event::Seeded {
                id: FOLLOWED,
                entries,
                ..
            } => {
                let keys = entries.into_iter().map(|(key, _)| key).collect();
                each(&ctx, mine(&ctx, keys)?).await
            }
            Event::Changed {
                id: FOLLOWED,
                writes,
                ..
            } => {
                let put = writes.into_iter().filter(|(_, value)| value.is_some());
                let keys = put.map(|(key, _)| key).collect();
                each(&ctx, mine(&ctx, keys)?).await
            }
            Event::Unanswered {
                id: FOLLOWED,
                why,
                writes,
                ..
            } => broken_off(&ctx, left_open(&ctx, writes)?, &why).await,
            _ => Ok(()),
        }
    }
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let node = hosted::placement(ctx).await?.node;
    let ask = FollowAsk {
        id: FOLLOWED,
        program: ctx.env().program.clone(),
        prefixes: vec![HANDED.key(&node)],
    };
    halo_queue::placed_follow(ctx, &ask).await?;
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
}

/// The looks these rows hand to this node, as they stand now.
fn mine(ctx: &QueryCtx, keys: Vec<Vec<u8>>) -> Result<Vec<Mine>, Error> {
    let mut mine = Vec::new();
    for key in keys.iter().filter(|key| HANDED.owns(key)) {
        let (node, feed) = HANDED.key_of(key)?;
        let handed = HANDED.row_of(ctx, &ctx.env().program, &(node, feed))?;
        mine.extend(handed.map(|handed| (feed, handed)));
    }
    Ok(mine)
}

/// Of the looks these rows handed to a run, those not answered yet. A row that holds another by now
/// is that one's own run to answer.
fn left_open(ctx: &QueryCtx, handed_then: Vec<Written>) -> Result<Vec<Mine>, Error> {
    let mut left = Vec::new();
    for (key, then) in handed_then {
        let Some(then) = then else {
            continue;
        };
        let then: Handed = decoded(feeds::PROGRAM, "Handed", &then)?;
        let now = mine(ctx, vec![key])?.into_iter();
        left.extend(now.filter(|(_, handed)| handed.look.n == then.look.n));
    }
    Ok(left)
}

pub(crate) fn broke_off(handed: &Handed, why: &str) -> Why {
    Why::BrokeOff {
        node: handed.look.node.clone(),
        said: why.to_owned(),
    }
}

async fn each(ctx: &Ctx, mine: Vec<Mine>) -> Result<(), Error> {
    let looks = mine.into_iter().map(|(feed, handed)| async move {
        let brought = look::made(ctx, feed, &handed).await;
        landed(ctx, feed, &handed, brought).await;
    });
    program::all(looks).await;
    Ok(())
}

/// Answers the looks of a run that broke off. The only one left open is the one it broke off at. Of
/// several nobody can say which it was, so each is given back, one a block, and is handed out again
/// in a block of its own, to a run that makes no other.
async fn broken_off(ctx: &Ctx, left: Vec<Mine>, why: &str) -> Result<(), Error> {
    let is_the_only_one = left.len() == 1;
    for (feed, handed) in left {
        let got = match is_the_only_one {
            true => Got::Failed(broke_off(&handed, why)),
            false => Got::GivenBack,
        };
        landed(ctx, feed, &handed, vec![got]).await;
    }
    Ok(())
}

async fn landed(ctx: &Ctx, feed: FeedId, handed: &Handed, brought: Vec<Got>) {
    for got in brought {
        let landed = hosted::land(ctx, feed, handed.look.n, got).await;
        // Refused where the look was taken back meanwhile, which leaves nothing to say.
        if landed.is_err() {
            return;
        }
    }
}
