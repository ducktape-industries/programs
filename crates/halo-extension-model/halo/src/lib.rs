//! The model extension's placed code: it answers the calls model names to this node as the accounts
//! it holds, landing each op that moves one, takes the accounts added to it, renews their grants and
//! keeps and passes on the opener key's secret; a run that cannot end its call is refused, and loses it.
mod accounts;
mod answer;
mod hosted;
mod kept;
mod opening;
mod reply;
mod sealed;
mod split;
mod taking;
mod usage;

use abi::role::halo::Event;
use contract::{Ask, Call, Delivery};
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

fn replying(row: &Call) -> Replying {
    Replying::new(row.id, !matches!(row.delivery, Delivery::Whole))
}

async fn handled(ctx: &Ctx, row: Call) -> Result<(), Error> {
    let mut replying = replying(&row);
    let ask: Ask = match abi::decode(&row.ask) {
        Ok(ask) => ask,
        Err(fault) => {
            let why = format!("the call did not decode: {}", fault.sentence);
            return replying.failed(ctx, why).await;
        }
    };
    match answer::answer(ctx, row.id, &row.requester, &ask, &mut replying).await {
        Ok(()) => Ok(()),
        Err(error) => replying.failed(ctx, error.message).await,
    }
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    halo_queue::placed_follow_assigned(ctx, &placement.node).await?;
    halo_queue::placed_follow(ctx, &taking::following(&ctx.env().program, &placement.node)).await?;
    halo_queue::placed_follow(ctx, &usage::following(&ctx.env().program)).await?;
    halo_queue::placed_follow(ctx, &opening::following(&ctx.env().program)).await
}

pub(crate) type Named = (Vec<(Call, String)>, Vec<Call>);

pub(crate) fn named_to(node: &[u8], mut assigned: Assigned<Call>) -> Named {
    let lost = assigned.lost(RESTARTED).into_iter();
    let lost = lost.filter(|(row, _)| row.node == node).collect();
    let due = assigned.due.into_iter().filter(|row| row.node == node);
    (lost, due.collect())
}

async fn answered(ctx: &Ctx, assigned: Assigned<Call>) -> Result<(), Error> {
    let placement = hosted::placement(ctx).await?;
    let (lost, due) = named_to(&placement.node, assigned);
    let lost = lost
        .iter()
        .map(|(row, why)| async move { replying(row).lost(ctx, why.clone()).await });
    let lost = program::all(lost).await;
    let ran = program::all(due.into_iter().map(|row| handled(ctx, row))).await;
    first_refusal([lost, ran].concat())
}

impl Awaiting for ModelHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                followed(&ctx).await?;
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
            Event::Seeded {
                id: opening::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: opening::FOLLOWED,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                opening::given(&ctx, &placement.node).await
            }
            Event::Changed {
                id: usage::FOLLOWED,
                ..
            } => usage::read(&ctx).await,
            Event::Seeded {
                id: usage::FOLLOWED,
                ..
            } => Ok(()),
            event => match halo_queue::placed_calls_assigned(&ctx, event)? {
                Some(assigned) => answered(&ctx, assigned).await,
                None => Ok(()),
            },
        }
    }
}

#[cfg(test)]
mod tests;
