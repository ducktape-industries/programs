//! push's placed code: on the node that holds the route's sending key it follows the notices
//! record and push's registrations, and hands each batch of wakes to push's own `Send`.
mod hosted;
mod sender;
mod stream;

use abi::role::halo::{Event, Heads};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

pub struct PushHalo;

impl Program for PushHalo {
    const NAME: &'static str = crate::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Placed for PushHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for PushHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } => sender::follow(&ctx).await,
            Event::Unfinished { .. } => {
                sender::follow(&ctx).await?;
                sender::send(&ctx).await
            }
            Event::Seeded {
                id: sender::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: sender::FOLLOWED,
                ..
            }
            | Event::Unanswered {
                id: sender::FOLLOWED,
                ..
            } => sender::send(&ctx).await,
            Event::Changed {
                id: sender::ENROLLED,
                writes,
                ..
            }
            | Event::Unanswered {
                id: sender::ENROLLED,
                writes,
                ..
            } => sender::moved(&ctx, writes).await,
            Event::Seeded {
                id: sender::ENROLLED,
                entries,
                ..
            } => sender::seeded(&ctx, entries).await,
            Event::Seeded {
                id: sender::SEATED, ..
            }
            | Event::Changed {
                id: sender::SEATED, ..
            }
            | Event::Unanswered {
                id: sender::SEATED, ..
            } => sender::seated(&ctx).await,
            _ => Ok(()),
        }
    }
}
