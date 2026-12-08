//! crosspond's placed code: on each head it carries what this network owes each linked network to
//! a relay of that network, and it serves the linked networks' relays that open a stream to it.
mod hosted;
mod relay;
mod served;
mod wire;

#[cfg(test)]
mod tests;

use abi::role::halo::{Arrived, Event};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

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
        Arrived::Datagrams { .. } => Ok(()),
    }
}

impl Awaiting for CrosspondHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. }
            | Event::Unfinished { .. }
            | Event::Seeded { .. }
            | Event::Changed { .. }
            | Event::Cut { .. }
            | Event::Unanswered { .. } => Ok(()),
            Event::Head { .. } => relay::every_link(&ctx).await,
            Event::Lane {
                lane,
                arrived: came,
            } => arrived(&ctx, &lane, came).await,
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(crosspond::Crosspond);
#[cfg(feature = "program")]
program::export_halo!(CrosspondHalo);
