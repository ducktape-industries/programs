//! Compute's placed code: on each head a node with room claims the queued runs its offer covers and
//! runs each run claimed since the last head confined on this computer, beating while it runs and
//! sending what it kept; a load cuts what an earlier run on the node left half done.
mod inputs;
mod ran;

use abi::role::halo::{Event, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT};
use borsh::BorshDeserialize;
use compute::{End, Offer, Op, Row};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

pub const RESTARTED: &str = "the halo restarted while this run ran";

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

pub fn room(offer: &Offer, held: usize) -> u64 {
    u64::from(offer.capacity).saturating_sub(held as u64)
}

fn pending(ctx: &Ctx, node: &[u8]) -> Result<Vec<Row>, Error> {
    halo_queue::placed_pending(ctx, compute::PROGRAM, node)
}

fn offer(ctx: &Ctx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = compute::OFFERS.row_of(ctx, compute::PROGRAM, &node.to_vec())? else {
        return Ok(None);
    };
    let current = halo_queue::placed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

fn claimable(ctx: &Ctx, offer: &Offer, room: u64) -> Result<Vec<u64>, Error> {
    let page = u64::from(abi::role::halo::MAX_PAGE);
    let queued = halo_queue::placed_queued(ctx, compute::PROGRAM, None, page)?;
    covered(queued, offer, room)
}

pub fn covered(
    queued: Vec<halo_queue::Queued>,
    offer: &Offer,
    room: u64,
) -> Result<Vec<u64>, Error> {
    let mut ids = Vec::new();
    for queued in queued {
        if ids.len() as u64 >= room {
            break;
        }
        let run: compute::Run = abi::decode(&queued.ask).map_err(program::kernel::error_from)?;
        if compute::covers(offer, &run.want) {
            ids.push(queued.id);
        }
    }
    Ok(ids)
}

async fn placement(ctx: &Ctx) -> Result<Placement, Error> {
    let answer = ctx.call_raw(PLACEMENT, Vec::new()).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

pub(crate) async fn submit(ctx: &Ctx, op: &Op) -> Result<(), Error> {
    let asked = (compute::PROGRAM.to_owned(), abi::encode(op));
    ctx.call_raw(SUBMIT, abi::encode(&asked)).await.map(drop)
}

pub(crate) async fn process<T: BorshDeserialize>(ctx: &Ctx, ask: &ProcessAsk) -> Result<T, Error> {
    let answer = ctx.call_raw(PROCESS, abi::encode(ask)).await?;
    abi::decode(&answer).map_err(program::kernel::error_from)
}

async fn claimed(ctx: &Ctx, id: u64) -> Result<(), Error> {
    submit(ctx, &Op::Claim { id }).await
}

async fn restarted(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let end = Op::End {
        id: row.id,
        events: 0,
        end: End::Cut(RESTARTED.to_owned()),
    };
    submit(ctx, &end).await
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

impl Awaiting for ComputeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = placement(&ctx).await?;
        let node = placement.node;
        let loaded = ctx.env().height;
        match event {
            Event::Placed { .. } => {
                let rows = left(pending(&ctx, &node)?, loaded);
                first_refusal(program::all(rows.into_iter().map(|row| restarted(&ctx, row))).await)
            }
            Event::Head { height, since } => {
                let rows = pending(&ctx, &node)?;
                let offer = offer(&ctx, &node)?;
                let claims = match &offer {
                    Some(offer) if room(offer, rows.len()) > 0 => {
                        claimable(&ctx, offer, room(offer, rows.len()))?
                    }
                    _ => Vec::new(),
                };
                let claimed = claims.into_iter().map(|id| claimed(&ctx, id));
                let mut ended = program::all(claimed).await;
                let runs = due(rows, since, height)
                    .into_iter()
                    .map(|row| ran::run(&ctx, row, offer.clone()));
                ended.extend(program::all(runs).await);
                first_refusal(ended)
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(ComputeHalo);

#[cfg(test)]
mod tests;

#[cfg(test)]
mod covered_tests {
    use super::*;

    fn queued(id: u64, labels: &[&str]) -> halo_queue::Queued {
        let run = compute::Run {
            account: 21,
            body: Vec::new(),
            want: compute::Want {
                labels: labels.iter().map(|label| (*label).to_owned()).collect(),
                owners: None,
            },
            every: 1000,
            keep: "/shared/jobs/J-1-x/runs/r1".to_owned(),
        };
        halo_queue::Queued {
            id,
            requester: "harness".into(),
            ask: abi::encode(&run),
            delivery: halo_queue::Delivery::Whole,
            made: 1,
        }
    }

    #[test]
    fn runs_a_node_does_not_cover_at_the_queues_head_hold_back_none_behind_them() {
        let offer = Offer {
            labels: vec!["linux".to_owned()],
            reserved: false,
            capacity: 1,
            read: Vec::new(),
            toolchains: Vec::new(),
            connect: None,
            cache_bound: None,
        };
        let rows = vec![
            queued(1, &["mac"]),
            queued(2, &["mac"]),
            queued(3, &["linux"]),
            queued(4, &["linux"]),
        ];
        assert_eq!(covered(rows, &offer, 1).unwrap(), [3]);
    }
}
