//! Egress's placed code: a node's egress placement keeps its key serving the services whose
//! endpoint needs its grants cover, and follows the requests elected to the node, sending each new one whole
//! or as the reply's events; a load fails what an earlier run left half done.
mod inject;
mod sent;
mod stream;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use abi::role::halo::{Capability, Event, PLACEMENT, Placement, SUBMIT};
use egress_contract::{Answer, Op, RequestRow};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};
use secrets::{AskEntry, AskState, For};

pub const DECLINED: &str = "the owner of a secret this request injects declined it";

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

pub fn grants_cover(needs: &[Capability], grants: &[Capability]) -> bool {
    needs.iter().all(|need| grants.contains(need))
}

pub fn serve_when_changed(mut servable: Vec<String>, served: Vec<String>) -> Option<Vec<String>> {
    servable.sort();
    servable.dedup();
    (servable != served).then_some(servable)
}

fn servable(ctx: &Ctx, placement: &Placement) -> Result<Vec<String>, Error> {
    let endpoints = egress::placed_endpoints(ctx)?;
    let covered = endpoints
        .into_iter()
        .filter(|(_, endpoint)| grants_cover(&endpoint.needs, &placement.grants));
    Ok(covered.map(|(service, _)| service).collect())
}

async fn serve_endpoints(ctx: &Ctx, placement: &Placement) -> Result<(), Error> {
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

async fn declined(ctx: &Ctx, row: RequestRow) -> Result<(), Error> {
    let secrets = inject::secrets_of(ctx, row.id)?;
    inject::closed(ctx, &row, &secrets).await?;
    cut(ctx, row, DECLINED.to_owned()).await
}

async fn asks_moved(ctx: &Ctx, node: &[u8], asks: Vec<AskEntry>) -> Result<(), Error> {
    let mut admitted = BTreeMap::new();
    let mut refused = BTreeMap::new();
    let mut gone = Vec::new();
    for AskEntry { id, ask } in asks {
        let For::Inject { at, .. } = &ask.why else {
            continue;
        };
        let request = inject::request_of(at);
        let row = (request.map(|request| egress::placed_request(ctx, node, request)))
            .transpose()?
            .flatten();
        match (row, ask.state) {
            (Some(row), AskState::Admitted) => {
                admitted.insert(row.id, row);
            }
            (Some(row), AskState::Declined) => {
                refused.insert(row.id, row);
            }
            (Some(_), _) => {}
            (None, _) => gone.push(id),
        }
    }
    let closes = (gone.into_iter()).map(|id| step(secrets::lane::close_ask(ctx, id)));
    let cuts = (refused.into_values()).map(|row| step(declined(ctx, row)));
    let sent = (admitted.into_values()).map(|row| step(sent::answered(ctx, row)));
    first_refusal(program::all(closes.chain(cuts).chain(sent)).await)
}

impl Awaiting for EgressHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = placement(&ctx).await?;
        match event {
            Event::Placed { .. } => {
                let served = serve_endpoints(&ctx, &placement).await;
                let followed = egress::placed_follow(&ctx, &placement.node).await;
                let asks =
                    secrets::lane::follow(&ctx, inject::ASKS_FOLLOWED, &placement.node).await;
                first_refusal(vec![served, followed, asks])
            }
            Event::Unfinished { .. } => {
                let followed = egress::placed_follow(&ctx, &placement.node).await;
                let asks =
                    secrets::lane::follow(&ctx, inject::ASKS_FOLLOWED, &placement.node).await;
                first_refusal(vec![followed, asks])
            }
            Event::Head { .. } => serve_endpoints(&ctx, &placement).await,
            Event::Lane { .. } => Ok(()),
            event => {
                let node = &placement.node;
                let moved = secrets::lane::followed(&ctx, inject::ASKS_FOLLOWED, node, &event)?;
                if let Some(asks) = moved {
                    return asks_moved(&ctx, node, asks).await;
                }
                let Some((due, lost)) = egress::placed_assigned(&ctx, event, RESTARTED)? else {
                    return Ok(());
                };
                let cuts = (lost.into_iter()).map(|(row, why)| step(cut(&ctx, row, why)));
                let sent = due.into_iter().map(|row| step(sent::answered(&ctx, row)));
                first_refusal(program::all(cuts.chain(sent)).await)
            }
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(egress::Egress);
#[cfg(feature = "program")]
program::export_halo!(EgressHalo);

#[cfg(test)]
mod tests;
