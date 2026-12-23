//! push's placed code: on the node that holds the route's sending key it follows the notices
//! record, push's registrations and the cards its devices raised, and hands each batch of wakes to push's own `Send`.
mod cards;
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
            Event::Changed {
                id: sender::CARDED,
                writes,
                ..
            }
            | Event::Unanswered {
                id: sender::CARDED,
                writes,
                ..
            } => cards::moved(&ctx, writes).await,
            Event::Seeded {
                id: sender::CARDED,
                entries,
                ..
            } => {
                let every = entries.into_iter().map(|(key, row)| (key, Some(row)));
                cards::moved(&ctx, every.collect()).await
            }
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
