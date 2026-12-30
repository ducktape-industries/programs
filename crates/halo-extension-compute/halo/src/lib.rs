//! Compute's placed code: it starts at once every run compute hands its node, stopping a cancelled one and sending what
//! each kept, asks compute to fill its node's free places whenever it reads its slot's terms, and on a
//! load waits on the runs an earlier load left that the halo holds, starts the never started, requeues the lost.
//! While any goes on it tells compute what the network uses of the computer.
mod ran;
mod sources;
mod steps;
mod times;
mod used;

use abi::role::halo::{Event, Heads, LAND, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT};
use borsh::BorshDeserialize;
use compute::{Call, End, Offer, Op};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};
use std::pin::Pin;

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

fn offer(ctx: &Ctx, node: &Vec<u8>, since: u64) -> Result<Option<Offer>, Error> {
    let compute = &ctx.env().program;
    let Some(owner) = halo_queue::placed_owner(ctx, node)? else {
        return Ok(None);
    };
    let made = compute::OFFERS.row_of(ctx, compute, node)?;
    if let Some(made) = made.filter(|made| made.owner == owner) {
        return Ok(Some(made.offer));
    }
    let marks = [
        compute::WITHDRAWN.row_of(ctx, compute, node)?,
        compute::TAKES_SINCE.row_of(ctx, compute)?,
    ];
    Ok(compute::placed_after(since, marks).then(Offer::plain))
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

type Work<'a> = Pin<Box<dyn Future<Output = Result<(), Error>> + 'a>>;

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

impl Placed for ComputeHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for ComputeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let Placement {
            id, node, since, ..
        } = placement(&ctx).await?;
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_queue::placed_follow_assigned(&ctx, &node).await?;
                halo_queue::placed_follow_terms(&ctx, id).await?;
                let stops = ran::stops_followed(&ctx.env().program, &node);
                halo_queue::placed_follow(&ctx, &stops).await?;
                let used = used::followed(&ctx.env().program, &node);
                halo_queue::placed_follow(&ctx, &used).await?;
                let lost = Op::Lost {
                    node: Vec::new(),
                    limit: 0,
                };
                halo_queue::placed_hears(&ctx, &lost, &Op::Hear).await
            }
            event if halo_queue::terms_read(&event) => submit(&ctx, &Op::Fill { node }).await,
            event if used::moved(&event) => used::goes_on(&ctx, node).await,
            Event::Head { .. } | Event::Lane { .. } => Ok(()),
            event => {
                if let Some(asked) = ran::stops(&event)? {
                    let stops = (asked.into_iter())
                        .map(|command| ran::stopped_as_asked(&ctx, &node, command));
                    return first_refusal(program::all(stops).await);
                }
                let assigned = halo_queue::placed_assigned(&ctx, event)?;
                let Some(assigned) = assigned else {
                    return Ok(());
                };
                let offer = offer(&ctx, &node, since)?;
                let mut work: Vec<Work<'_>> = Vec::new();
                for (row, come) in assigned.each() {
                    let offer = offer.clone();
                    work.push(Box::pin(ran::taken_up(&ctx, &node, row, come, offer)));
                }
                if !work.is_empty() {
                    work.push(Box::pin(used::begins(&ctx, &node)));
                }
                first_refusal(program::all(work).await)
            }
        }
    }
}

#[cfg(test)]
mod tests;
