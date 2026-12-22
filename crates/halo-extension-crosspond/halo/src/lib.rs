//! crosspond's placed code: on each head it writes each linked network's relay what that network
//! lacks, as one-way letters it never waits on, keeps what its protocol roles speak and claims the
//! blobs asked of links, and it takes the letters linked relays write to it.
mod carried;
mod discovery;
mod hosted;
mod letters;
mod relay;
mod served;
mod wire;

#[cfg(test)]
mod tests;

pub mod versions {
    include!(concat!(env!("OUT_DIR"), "/versions.rs"));
}

use abi::role::halo::{Arrived, Event, HOLD, Heads};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

pub const LANE: &str = "crosspond/relay";

pub struct CrosspondHalo;

impl Program for CrosspondHalo {
    const NAME: &'static str = "crosspond";
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

async fn arrived(ctx: &Ctx, lane: &str, arrived: Arrived) -> Result<(), Error> {
    let relay_lane = lane == LANE;
    if !relay_lane {
        return Ok(());
    }
    match arrived {
        Arrived::Opened { stream, from, meta } => served::serve(ctx, stream, &from, &meta).await,
        Arrived::Datagrams { .. } | Arrived::Http { .. } => Ok(()),
    }
}

impl Placed for CrosspondHalo {
    const HEADS: Heads = Heads::Each;
}

impl Awaiting for CrosspondHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => discovery::follow(&ctx).await,
            Event::Seeded { .. } | Event::Changed { .. } | Event::Unanswered { .. } => {
                discovery::requested(&ctx).await
            }
            Event::Cut { .. } => Ok(()),
            Event::Head { .. } => {
                ctx.call_raw(HOLD, Vec::new()).await?;
                let spoke = carried::speak(&ctx).await;
                let fetched = carried::carry(&ctx).await;
                let relayed = relay::every_link(&ctx).await;
                spoke.and(fetched).and(relayed)
            }
            Event::Lane {
                lane,
                arrived: came,
            } => arrived(&ctx, &lane, came).await,
        }
    }
}
