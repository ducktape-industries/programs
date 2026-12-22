//! Compute's placed code: it starts at once every run compute hands its node, stopping a cancelled one and sending what
//! each kept, asks compute to fill its node's free places whenever it reads its slot's terms, and on a
//! load waits on the runs an earlier load left that the halo holds, starts the never started, requeues the lost.
mod inputs;
mod ran;
mod sources;
mod steps;
mod times;

use abi::role::halo::{Event, Heads, LAND, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT};
use borsh::BorshDeserialize;
use compute::{Call, End, Offer, Op};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

pub const RESTARTED: &str =
    "this node's halo holds this run no more: the halo restarted while it ran";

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
    let Some(made) = compute::OFFERS.row_of(ctx, &ctx.env().program, &node.to_vec())? else {
        return Ok(None);
    };
    let current = halo_queue::placed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (ctx.env().program.clone(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn land(ctx: &Ctx, op: &Op) -> Result<Vec<u8>, Error> {
    let asked = (ctx.env().program.clone(), abi::encode(op));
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

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

impl Placed for ComputeHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for ComputeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let Placement { id, node, .. } = placement(&ctx).await?;
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_queue::placed_follow_assigned(&ctx, &node).await?;
                halo_queue::placed_follow_terms(&ctx, id).await?;
                let stopping = ran::stopping_followed(&ctx.env().program);
                halo_queue::placed_follow(&ctx, &stopping).await?;
                let lost = Op::Lost {
                    node: Vec::new(),
                    limit: 0,
                };
                halo_queue::placed_hears(&ctx, &lost, &Op::Hear).await
            }
            event if halo_queue::terms_read(&event) => submit(&ctx, &Op::Fill { node }).await,
            Event::Head { .. } | Event::Lane { .. } => Ok(()),
            event => {
                if let Some(ids) = ran::cancelled(&event)? {
                    let stops = ids
                        .into_iter()
                        .map(|id| ran::stop_cancelled(&ctx, &node, id));
                    return first_refusal(program::all(stops).await);
                }
                let assigned = halo_queue::placed_assigned(&ctx, event)?;
                let Some(assigned) = assigned else {
                    return Ok(());
                };
                let offer = offer(&ctx, &node)?;
                let adopted =
                    (assigned.left.into_iter()).map(|row| ran::adopt(&ctx, row, offer.clone()));
                let mut ended = program::all(adopted).await;
                let refused =
                    (assigned.refused.into_iter()).map(|(row, why)| ran::refused(&ctx, row, why));
                ended.extend(program::all(refused).await);
                let runs = (assigned.due.into_iter()).map(|row| ran::run(&ctx, row, offer.clone()));
                ended.extend(program::all(runs).await);
                first_refusal(ended)
            }
        }
    }
}

#[cfg(test)]
mod tests;
