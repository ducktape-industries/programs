//! The model extension's placed code: on each head it takes the accounts added to this node and
//! answers the calls model named to it since the last one as the accounts it holds; a load, or a
//! run the halo says ended unfinished, fails what was left half answered.
mod accounts;
mod answer;
mod hosted;
mod kept;
mod reply;
mod split;
mod taking;

use abi::role::halo::{Event, Placement};
use contract::{Ask, Delivery, Row};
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

pub fn due(rows: Vec<Row>, since: u64, height: u64) -> Vec<Row> {
    rows.into_iter()
        .filter(|row| (since < row.assigned) & (row.assigned <= height))
        .collect()
}

pub fn left(rows: Vec<Row>, loaded: u64) -> Vec<Row> {
    rows.into_iter()
        .filter(|row| row.assigned <= loaded)
        .collect()
}

fn pending(ctx: &Ctx, node: &[u8]) -> Result<Vec<Row>, Error> {
    halo_queue::placed_pending(ctx, contract::PROGRAM, node)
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
    match answer::answer(ctx, row.id, &ask, replying(&row)).await {
        Ok(()) => Ok(()),
        Err(error) => replying(&row).failed(ctx, error.message).await,
    }
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

impl Awaiting for ModelHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement: Placement = hosted::placement(&ctx).await?;
        let loaded = ctx.env().height;
        match event {
            Event::Placed { .. } => {
                let took = taking::taken(&ctx, &placement.node).await;
                let rows = left(pending(&ctx, &placement.node)?, loaded);
                let lost = rows
                    .iter()
                    .map(|row| replying(row).lost(&ctx, RESTARTED.to_owned()));
                first_refusal([vec![took], program::all(lost).await].concat())
            }
            Event::Head { height, since } => {
                let took = taking::taken(&ctx, &placement.node).await;
                let rows = due(pending(&ctx, &placement.node)?, since, height);
                let ran = program::all(rows.into_iter().map(|row| handled(&ctx, row))).await;
                first_refusal([vec![took], ran].concat())
            }
            Event::Unfinished { since, height, why } => {
                let rows = due(pending(&ctx, &placement.node)?, since, height);
                let lost = rows.iter().map(|row| replying(row).lost(&ctx, why.clone()));
                first_refusal(program::all(lost).await)
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(ModelHalo);

#[cfg(test)]
mod tests;
