//! Compute's placed code: each head claims the queued runs its slot's terms take that the host admits
//! by the cores each holds; it follows the runs claimed here and runs each new one confined,
//! beating and sending what it kept; a load puts back in the queue what an earlier run left.
mod inputs;
mod ran;

use abi::role::halo::{
    AdmitCores, Event, LAND, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT, Wanting,
};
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

fn offer(ctx: &Ctx, node: &[u8]) -> Result<Option<Offer>, Error> {
    let Some(made) = compute::OFFERS.row_of(ctx, compute::PROGRAM, &node.to_vec())? else {
        return Ok(None);
    };
    let current = halo_queue::placed_owner(ctx, node)? == Some(made.owner);
    Ok(current.then_some(made.offer))
}

pub(crate) fn evicted_peak(ctx: &Ctx, id: u64) -> Result<Option<u64>, Error> {
    compute::EVICTED.row_of(ctx, compute::PROGRAM, &id)
}

pub fn cores_named(body: &[u8]) -> Option<u32> {
    let body: serde_json::Value = serde_json::from_slice(body).ok()?;
    let cores = body.get("cores")?.as_u64()?;
    u32::try_from(cores).ok().filter(|cores| *cores > 0)
}

fn wanting(ctx: &Ctx, id: u64, cores: Option<u32>) -> Result<Wanting, Error> {
    let peak = evicted_peak(ctx, id)?;
    Ok(Wanting { id, cores, peak })
}

fn claimed_wanting(ctx: &Ctx, row: &Row) -> Result<Wanting, Error> {
    let run = abi::decode::<compute::Run>(&row.ask).ok();
    let cores = run.and_then(|run| cores_named(&run.body));
    wanting(ctx, row.id, cores)
}

pub fn covered(
    queued: Vec<halo_queue::Queued>,
    terms: &halo_queue::Terms,
) -> Result<Vec<(u64, Option<u32>)>, Error> {
    let mut covered = Vec::new();
    for queued in queued {
        let run: compute::Run = abi::decode(&queued.ask).map_err(program::kernel::error_from)?;
        if terms.takes(&run.want.labels, Some(run.account)) {
            covered.push((queued.id, cores_named(&run.body)));
        }
    }
    Ok(covered)
}

async fn admitted(
    ctx: &Ctx,
    terms: &halo_queue::Terms,
    unstarted: &[Row],
) -> Result<Vec<u64>, Error> {
    let page = u64::from(abi::role::halo::MAX_PAGE);
    let queued = halo_queue::placed_queued(ctx, compute::PROGRAM, None, page)?;
    let covered = covered(queued, terms)?;
    if covered.is_empty() {
        return Ok(Vec::new());
    }
    let queued = (covered.into_iter())
        .map(|(id, cores)| wanting(ctx, id, cores))
        .collect::<Result<_, _>>()?;
    let unstarted = (unstarted.iter())
        .map(|row| claimed_wanting(ctx, row))
        .collect::<Result<_, _>>()?;
    let admit = AdmitCores { unstarted, queued };
    process(ctx, &ProcessAsk::AdmitCores(admit)).await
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

async fn claimed(ctx: &Ctx, id: u64) -> Result<(), Error> {
    submit(ctx, &Op::Claim { id }).await
}

async fn cut(ctx: &Ctx, row: Row, reason: String) -> Result<(), Error> {
    let end = Op::End {
        id: row.id,
        events: 0,
        end: End::Cut(reason),
    };
    submit(ctx, &end).await
}

async fn requeue(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let why = RESTARTED.to_owned();
    submit(ctx, &Op::Requeue { id: row.id, why }).await
}

fn first_refusal(ran: Vec<Result<(), Error>>) -> Result<(), Error> {
    ran.into_iter().collect()
}

async fn claims(
    ctx: &Ctx,
    node: &[u8],
    slot: abi::role::halo::PlacementId,
    since: u64,
    height: u64,
) -> Result<(), Error> {
    if offer(ctx, node)?.is_none() {
        return Ok(());
    }
    let terms = halo_queue::placed_terms(ctx, slot)?;
    let unstarted = halo_queue::placed_assigned_in(ctx, compute::PROGRAM, node, since, height)?;
    let admitted = admitted(ctx, &terms, &unstarted).await?;
    first_refusal(program::all(admitted.into_iter().map(|id| claimed(ctx, id))).await)
}

impl Awaiting for ComputeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = placement(&ctx).await?;
        let slot = placement.id;
        let node = placement.node;
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => {
                halo_queue::placed_follow_assigned(&ctx, compute::PROGRAM, &node).await
            }
            Event::Head { since, height } => claims(&ctx, &node, slot, since, height).await,
            Event::Lane { .. } => Ok(()),
            event => {
                let assigned = halo_queue::placed_assigned(&ctx, compute::PROGRAM, event)?;
                let Some(assigned) = assigned else {
                    return Ok(());
                };
                let offer = offer(&ctx, &node)?;
                let requeued = assigned.left.into_iter().map(|row| requeue(&ctx, row));
                let mut ended = program::all(requeued).await;
                let cuts = (assigned.refused.into_iter()).map(|(row, why)| cut(&ctx, row, why));
                ended.extend(program::all(cuts).await);
                let runs = (assigned.due.into_iter()).map(|row| ran::run(&ctx, row, offer.clone()));
                ended.extend(program::all(runs).await);
                first_refusal(ended)
            }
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
        queued_with(id, labels, Vec::new())
    }

    fn queued_with(id: u64, labels: &[&str], body: Vec<u8>) -> halo_queue::Queued {
        let run = compute::Run {
            account: 21,
            body,
            want: compute::Want {
                labels: labels.iter().map(|label| (*label).to_owned()).collect(),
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
    fn runs_a_slot_does_not_take_at_the_queues_head_hold_back_none_behind_them() {
        let terms = halo_queue::Terms {
            labels: vec!["linux".to_owned()],
            reserved: false,
            callers: None,
        };
        let rows = vec![
            queued(1, &["mac"]),
            queued(2, &["mac"]),
            queued(3, &["linux"]),
            queued(4, &["linux"]),
        ];
        assert_eq!(covered(rows, &terms).unwrap(), [(3, None), (4, None)]);
    }

    #[test]
    fn a_run_holds_the_count_of_cores_its_body_names_and_every_core_when_it_names_none() {
        let terms = halo_queue::Terms {
            labels: Vec::new(),
            reserved: false,
            callers: None,
        };
        let body = |text: &str| text.as_bytes().to_vec();
        let rows = vec![
            queued_with(1, &[], body(r#"{"command": ["x"], "cores": 8}"#)),
            queued_with(2, &[], body(r#"{"command": ["x"]}"#)),
            queued_with(3, &[], body(r#"{"command": ["x"], "cores": null}"#)),
            queued_with(4, &[], body(r#"{"command": ["x"], "cores": 0}"#)),
            queued_with(5, &[], body(r#"{"command": ["x"], "cores": "8"}"#)),
        ];
        let covered = covered(rows, &terms).unwrap();
        let every_core = [(2, None), (3, None), (4, None), (5, None)];
        assert_eq!(covered[0], (1, Some(8)));
        assert_eq!(covered[1..], every_core);
    }
}
