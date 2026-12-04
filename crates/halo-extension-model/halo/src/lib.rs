//! The model extension's placed code: it follows the calls model names to this node and answers each
//! new one as the accounts it holds, takes the accounts added to it and renews their grants under
//! HOLD; a load fails what was left half answered, and a run left unanswered fails its own.
mod accounts;
mod answer;
mod hosted;
mod kept;
mod reply;
mod sealed;
mod split;
mod taking;
mod usage;

use abi::role::halo::Event;
use contract::{Ask, Delivery, Op, Row};
use halo_queue::Assigned;
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

use reply::Replying;

pub const RESTARTED: &str = "the halo restarted while this call was answered";

pub struct ModelHalo;

impl Program for ModelHalo {
    const NAME: &'static str = contract::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn replying(row: &Row) -> Replying {
    Replying::new(row.id, !matches!(row.delivery, Delivery::Whole))
}

async fn handled(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let ask: Ask = match abi::decode(&row.ask) {
        Ok(ask) => ask,
        Err(fault) => {
            let why = format!("the call did not decode: {}", fault.sentence);
            return replying(&row).failed(ctx, why).await;
        }
    };
    match answer::answer(ctx, row.id, &row.requester, &ask, replying(&row)).await {
        Ok(()) => Ok(()),
        Err(error) => replying(&row).failed(ctx, error.message).await,
    }
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    halo_queue::placed_follow_assigned(ctx, contract::PROGRAM, &placement.node).await?;
    halo_queue::placed_follow(ctx, &taking::following(&placement.node)).await?;
    halo_queue::placed_follow(ctx, &usage::following()).await
}

async fn answered(ctx: &Ctx, mut assigned: Assigned) -> Result<(), Error> {
    let lost = assigned.lost(RESTARTED);
    let lost = program::all(
        lost.iter()
            .map(|(row, why)| replying(row).lost(ctx, why.clone())),
    )
    .await;
    let ran = program::all(assigned.due.into_iter().map(|row| handled(ctx, row))).await;
    first_refusal([lost, ran].concat())
}

impl Awaiting for ModelHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                followed(&ctx).await?;
                hosted::submit(&ctx, &Op::Serving).await?;
                accounts::renew(&ctx).await
            }
            Event::Head { .. } => accounts::renew(&ctx).await,
            Event::Seeded {
                id: taking::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: taking::FOLLOWED,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                taking::taken(&ctx, &placement.node).await
            }
            Event::Unanswered {
                id: taking::FOLLOWED,
                writes,
                why,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                taking::unanswered(&ctx, &placement.node, &writes, why).await
            }
            Event::Changed {
                id: usage::FOLLOWED,
                ..
            } => usage::read(&ctx).await,
            Event::Seeded {
                id: usage::FOLLOWED,
                ..
            } => Ok(()),
            event => match halo_queue::placed_assigned(&ctx, contract::PROGRAM, event)? {
                Some(assigned) => answered(&ctx, assigned).await,
                None => Ok(()),
            },
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(ModelHalo);

#[cfg(test)]
mod tests;
