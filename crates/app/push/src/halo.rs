//! push's placed code: on the node that holds the route's sending key it follows the notices
//! record, push's registrations, the cards its devices raised, what they said was seen and the waits
//! that ended, and hands each batch of wakes to push's own `SendBatch` until the relay is done with it,
//! which it follows too.
mod cards;
mod hosted;
mod mark;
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
        let (id, writes) = match event {
            Event::Placed { .. } => return sender::follow(&ctx).await,
            Event::Unfinished { .. } => {
                sender::follow(&ctx).await?;
                return sender::send(&ctx).await;
            }
            Event::Seeded {
                id: sender::ENROLLED,
                entries,
                ..
            } => return sender::seeded(&ctx, entries).await,
            Event::Seeded { id, entries, .. } => {
                let every = entries.into_iter().map(|(key, row)| (key, Some(row)));
                (id, every.collect())
            }
            Event::Changed { id, writes, .. } | Event::Unanswered { id, writes, .. } => {
                (id, writes)
            }
            _ => return Ok(()),
        };
        match id {
            sender::FOLLOWED => sender::send(&ctx).await,
            sender::ENROLLED => sender::moved(&ctx, writes).await,
            sender::SEATED => sender::seated(&ctx).await,
            sender::CARDED => sender::carded(&ctx, writes).await,
            sender::SAW => sender::said(&ctx, writes).await,
            sender::OVERDUE => sender::waited(&ctx, writes).await,
            sender::ANSWERED => sender::answered(&ctx, writes).await,
            _ => Ok(()),
        }
    }
}
