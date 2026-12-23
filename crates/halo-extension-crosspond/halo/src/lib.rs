//! crosspond's placed code: on each head it writes each linked network's relay what that network
//! lacks, each link beside the others, as one-way letters it never waits on, keeps what its protocol
//! roles speak and claims the blobs asked of links, and it takes the letters linked relays write it.
mod carried;
mod discovery;
mod hosted;
mod letters;
mod owed;
mod relay;
mod served;
mod wire;

#[cfg(test)]
mod tests;

pub mod versions {
    include!(concat!(env!("OUT_DIR"), "/versions.rs"));
}

use abi::role::halo::{Arrived, Event, Heads};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

pub use crosspond_contract::RELAY_LANE as LANE;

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
            Event::Head { .. } => relay::every_link(&ctx).await,
            Event::Lane {
                lane,
                arrived: came,
            } => arrived(&ctx, &lane, came).await,
        }
    }
}
