//! Egress's placed code: a node's egress placement keeps its key serving the services whose
//! endpoint is its code, and on each head sends the requests elected to the node since the last
//! one, answering whole or as the reply's events; a load fails what an earlier run left half done.
mod sent;
mod stream;

use std::future::Future;
use std::pin::Pin;

use abi::BlobId;
use abi::role::halo::{Capability, Event, PLACEMENT, Placement, SUBMIT};
use egress_contract::{Answer, Op, RequestRow};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

pub const RESTARTED: &str = "the halo restarted while this request ran";

type Step<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>;

fn step<'a>(future: impl Future<Output = Result<(), Error>> + 'a) -> Step<'a> {
    Box::pin(future)
}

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

pub fn grants_cover(needs: &[Capability], grants: &[Capability]) -> bool {
    needs.iter().all(|need| grants.contains(need))
}

pub fn serve_when_changed(mut servable: Vec<String>, served: Vec<String>) -> Option<Vec<String>> {
    servable.sort();
    servable.dedup();
    (servable != served).then_some(servable)
}

fn assigned(ctx: &Ctx, node: &[u8]) -> Result<Vec<RequestRow>, Error> {
    egress::placed_assigned(ctx, node)
}

fn coded(ctx: &Ctx, code: BlobId) -> Result<Vec<String>, Error> {
    egress::placed_coded(ctx, code)
}

fn servable(ctx: &Ctx, placement: &Placement) -> Result<Vec<String>, Error> {
    let mut services = Vec::new();
    for service in coded(ctx, placement.code)? {
        let endpoint = egress::placed_endpoint(ctx, &service)?;
        if endpoint.is_some_and(|endpoint| grants_cover(&endpoint.needs, &placement.grants)) {
            services.push(service);
        }
    }
    Ok(services)
}

async fn serve_coded(ctx: &Ctx, placement: &Placement) -> Result<(), Error> {
    let served = egress::placed_served(ctx, &placement.node)?;
    match serve_when_changed(servable(ctx, placement)?, served) {
        Some(services) => submit(ctx, &Op::Serve { services }).await,
        None => Ok(()),
    }
}

async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (egress::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

async fn cut(ctx: &Ctx, row: RequestRow, reason: String) -> Result<(), Error> {
    let answer = Answer::Failed(reason);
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
                let rows = left(assigned(&ctx, &placement.node)?, loaded);
                let failed = rows
                    .into_iter()
                    .map(|row| step(cut(&ctx, row, RESTARTED.to_owned())));
                let steps = std::iter::once(step(serve_coded(&ctx, &placement))).chain(failed);
                first_refusal(program::all(steps).await)
            }
            Event::Head { height, since } => {
                let rows = due(assigned(&ctx, &placement.node)?, since, height);
                let sent = rows.into_iter().map(|row| step(sent::answered(&ctx, row)));
                let steps = std::iter::once(step(serve_coded(&ctx, &placement))).chain(sent);
                first_refusal(program::all(steps).await)
            }
            Event::Unfinished { since, height, why } => {
                let rows = due(assigned(&ctx, &placement.node)?, since, height);
                let cuts = rows.into_iter().map(|row| cut(&ctx, row, why.clone()));
                first_refusal(program::all(cuts).await)
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(EgressHalo);

#[cfg(test)]
mod tests;
