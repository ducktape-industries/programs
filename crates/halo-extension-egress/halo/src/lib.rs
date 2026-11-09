//! Egress's placed code: a node's egress placement serves the services whose endpoint is its code,
//! and on each head sends the requests elected to the node since the last one, answering whole or
//! as the reply's events; a load fails what an earlier run on the node left half done.
mod sent;
mod stream;

use abi::BlobId;
use abi::role::egress::{Answer, Op, RequestRow};
use abi::role::halo::{Event, PLACEMENT, Placement, SUBMIT};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

pub const RESTARTED: &str = "the halo restarted while this request ran";

pub struct EgressHalo;

impl Program for EgressHalo {
    const NAME: &'static str = egress::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

pub fn due(rows: Vec<RequestRow>, since: u64, height: u64) -> Vec<RequestRow> {
    rows.into_iter()
        .filter(|row| (since < row.made) & (row.made <= height))
        .collect()
}

pub fn left(rows: Vec<RequestRow>, loaded: u64) -> Vec<RequestRow> {
    rows.into_iter().filter(|row| row.made <= loaded).collect()
}

fn assigned(ctx: &Ctx, node: &[u8]) -> Result<Vec<RequestRow>, Error> {
    egress::placed_assigned(ctx, node)
}

fn coded(ctx: &Ctx, code: BlobId) -> Result<Vec<String>, Error> {
    egress::placed_coded(ctx, code)
}

async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (egress::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

async fn restarted(ctx: &Ctx, row: RequestRow) -> Result<(), Error> {
    let answer = Answer::Failed(RESTARTED.to_owned());
    submit(ctx, &Op::Answer { id: row.id, answer }).await
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

impl Awaiting for EgressHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = placement(&ctx).await?;
        let loaded = ctx.env().height;
        match event {
            Event::Placed { .. } => {
                let services = coded(&ctx, placement.code)?;
                if !services.is_empty() {
                    submit(&ctx, &Op::Serve { services }).await?;
                }
                let rows = left(assigned(&ctx, &placement.node)?, loaded);
                first_refusal(program::all(rows.into_iter().map(|row| restarted(&ctx, row))).await)
            }
            Event::Head { height, since } => {
                let rows = due(assigned(&ctx, &placement.node)?, since, height);
                let sent = rows.into_iter().map(|row| sent::answered(&ctx, row));
                first_refusal(program::all(sent).await)
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(EgressHalo);

#[cfg(test)]
mod tests;
