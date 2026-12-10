//! Compute's placed code: as it reads its slot's terms it has compute hand its queue out; it runs each
//! run compute hands this node confined, beating and sending what it kept; a load waits on the runs
//! an earlier load left that the halo holds, starts the never started, requeues the lost ones.
mod inject;
mod inputs;
mod ran;

use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;

use abi::role::halo::{Event, LAND, MAX_PAGE, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT};
use borsh::BorshDeserialize;
use compute::{Call, End, LostRuns, Offer, Op, PageRequest};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};
use secrets::{AskEntry, AskState, For};

pub const RESTARTED: &str =
    "this node's halo holds this run no more: the halo restarted while it ran";
pub const DECLINED: &str = "the owner of a secret this run injects declined it";

type Step<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>;

fn step<'a>(future: impl Future<Output = Result<(), Error>> + 'a) -> Step<'a> {
    Box::pin(future)
}

pub struct ComputeHalo;

impl Program for ComputeHalo {
    const NAME: &'static str = compute::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

fn offer(ctx: &Ctx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = compute::OFFERS.row_of(ctx, compute::PROGRAM, &node.to_vec())? else {
        return Ok(None);
    };
    let current = halo_queue::placed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

fn writes(ctx: &Ctx, node: &[u8]) -> Result<Vec<String>, Error> {
    let Some(named) = compute::WRITES.row_of(ctx, compute::PROGRAM, &node.to_vec())? else {
        return Ok(Vec::new());
    };
    let current = halo_queue::placed_owner(ctx, node)? == Some(named.owner);
    Ok(if current { named.write } else { Vec::new() })
}

async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (compute::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<Vec<u8>, Error> {
    let asked = (compute::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(LAND, abi::encode(&asked)).await
}

pub(crate) async fn taken(ctx: &Ctx, blobs: Vec<program::BlobId>) -> Result<(), Error> {
    if blobs.is_empty() {
        return Ok(());
    }
    let blobs_program = ctx.env().role(abi::role::BLOBS)?.clone();
    let taken = blob::contract::Op::Taken { blobs };
    let asked = (blobs_program, abi::encode(&taken));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn process<T: BorshDeserialize>(ctx: &Ctx, ask: &ProcessAsk) -> Result<T, Error> {
    let answer = ctx.call_raw(PROCESS, abi::encode(ask)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

async fn hand_out_the_queue(ctx: &Ctx) -> Result<(), Error> {
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let answer = land(ctx, &Op::HandOut { page }).await?;
        let next: Option<Vec<u8>> = abi::decode(&answer).map_err(program::kernel::error_from)?;
        let Some(next) = next else {
            return Ok(());
        };
        after = Some(next);
    }
}

async fn cut(ctx: &Ctx, row: Call, reason: String) -> Result<(), Error> {
    let end = Op::End {
        id: row.id,
        events: 0,
        end: End::Cut(reason),
    };
    submit(ctx, &end).await
}

pub(crate) async fn requeue(ctx: &Ctx, id: u64, why: String) -> Result<(), Error> {
    submit(ctx, &Op::Requeue { id, why }).await
}

async fn lost(ctx: &Ctx, nodes: Vec<Vec<u8>>) -> Result<(), Error> {
    for node in nodes {
        loop {
            let limit = u64::from(MAX_PAGE);
            let answer = land(
                ctx,
                &Op::Lost {
                    node: node.clone(),
                    limit,
                },
            )
            .await?;
            match abi::decode(&answer).map_err(program::kernel::error_from)? {
                LostRuns::Back { left: true } => continue,
                LostRuns::Back { left: false } | LostRuns::Placed => break,
            }
        }
    }
    Ok(())
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn declined(ctx: &Ctx, node: &[u8], call: Call) -> Result<(), Error> {
    let id = call.id;
    let secrets = inject::secrets_of(&call);
    cut(ctx, call, DECLINED.to_owned()).await?;
    inject::closed(ctx, node, id, &secrets).await
}

async fn asks_moved(
    ctx: &Ctx,
    node: &[u8],
    asks: Vec<AskEntry>,
    loaded: bool,
) -> Result<(), Error> {
    let mut admitted = BTreeMap::new();
    let mut refused = BTreeMap::new();
    let mut gone = Vec::new();
    for AskEntry { id, ask } in asks {
        let For::Inject { at, .. } = &ask.why else {
            continue;
        };
        let call = (inject::call_of(at))
            .map(|call| halo_queue::placed_call(ctx, compute::PROGRAM, call))
            .transpose()?
            .flatten()
            .filter(|call| call.node == node);
        match (call, ask.state) {
            (Some(_), _) if loaded => {}
            (Some(call), AskState::Admitted) => {
                admitted.insert(call.id, call);
            }
            (Some(call), AskState::Declined) => {
                refused.insert(call.id, call);
            }
            (Some(_), _) => {}
            (None, _) => gone.push(id),
        }
    }
    let offer = offer(ctx, node)?;
    let write = writes(ctx, node)?;
    let closes = (gone.into_iter()).map(|id| step(secrets::lane::close_ask(ctx, id)));
    let cuts = (refused.into_values()).map(|call| step(declined(ctx, node, call)));
    let runs = (admitted.into_values())
        .map(|call| step(ran::admitted(ctx, call, offer.clone(), write.clone(), node)));
    first_refusal(program::all(closes.chain(cuts).chain(runs)).await)
}

impl Awaiting for ComputeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let Placement { id, node, .. } = placement(&ctx).await?;
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_queue::placed_follow_assigned(&ctx, compute::PROGRAM, &node).await?;
                secrets::lane::follow(&ctx, inject::ASKS_FOLLOWED, &node).await?;
                halo_queue::placed_follow_terms(&ctx, id).await?;
                halo_queue::placed_follow_placements(&ctx, compute::PROGRAM).await
            }
            event if halo_queue::terms_read(&event) => hand_out_the_queue(&ctx).await,
            Event::Head { .. } | Event::Lane { .. } => Ok(()),
            event => {
                let holding = || halo_queue::nodes_holding(&ctx, compute::PROGRAM);
                if let Some(nodes) = halo_queue::placements_lost(&event, holding)? {
                    return lost(&ctx, nodes).await;
                }
                let moved = secrets::lane::followed(&ctx, inject::ASKS_FOLLOWED, &node, &event)?;
                if let Some(asks) = moved {
                    return asks_moved(&ctx, &node, asks, halo_queue::seeded_by_load(&event)).await;
                }
                let assigned = halo_queue::placed_calls_assigned(&ctx, compute::PROGRAM, event)?;
                let Some(assigned) = assigned else {
                    return Ok(());
                };
                let offer = offer(&ctx, &node)?;
                let write = writes(&ctx, &node)?;
                let adopted = (assigned.left.into_iter())
                    .map(|row| ran::adopt(&ctx, row, offer.clone(), write.clone(), &node));
                let mut ended = program::all(adopted).await;
                let cuts = (assigned.refused.into_iter()).map(|(row, why)| cut(&ctx, row, why));
                ended.extend(program::all(cuts).await);
                let runs = (assigned.due.into_iter())
                    .map(|row| ran::run(&ctx, row, offer.clone(), write.clone(), &node));
                ended.extend(program::all(runs).await);
                first_refusal(ended)
            }
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(compute::Compute);
#[cfg(feature = "program")]
program::export_halo!(ComputeHalo);

#[cfg(test)]
mod tests;
