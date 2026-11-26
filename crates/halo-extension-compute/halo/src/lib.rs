//! Compute's placed code: each head claims the queued runs its offer covers that the host admits
//! by what the computer has free and runs those claimed since the last head confined here, beating
//! and sending what it kept; a load puts back in the queue what an earlier run left.
mod inputs;
mod ran;

use abi::role::halo::{Admit, Candidate, Event, PLACEMENT, PROCESS, Placement, ProcessAsk, SUBMIT};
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

pub(crate) fn evicted_peak(ctx: &Ctx, id: u64) -> Result<Option<u64>, Error> {
    compute::EVICTED.row_of(ctx, compute::PROGRAM, &id)
}

fn candidate(ctx: &Ctx, id: u64) -> Result<Candidate, Error> {
    let peak = evicted_peak(ctx, id)?;
    Ok(Candidate { id, peak })
}

pub fn covered(queued: Vec<halo_queue::Queued>, offer: &Offer) -> Result<Vec<u64>, Error> {
    let mut ids = Vec::new();
    for queued in queued {
        let run: compute::Run = abi::decode(&queued.ask).map_err(program::kernel::error_from)?;
        if compute::covers(offer, &run.want) {
            ids.push(queued.id);
        }
    }
    Ok(ids)
}

async fn admitted(ctx: &Ctx, offer: &Offer, unstarted: &[Row]) -> Result<Vec<u64>, Error> {
    let page = u64::from(abi::role::halo::MAX_PAGE);
    let queued = halo_queue::placed_queued(ctx, compute::PROGRAM, None, page)?;
    let covered = covered(queued, offer)?;
    if covered.is_empty() {
        return Ok(Vec::new());
    }
    let unstarted = (unstarted.iter())
        .map(|row| candidate(ctx, row.id))
        .collect::<Result<_, _>>()?;
    let queued = (covered.into_iter())
        .map(|id| candidate(ctx, id))
        .collect::<Result<_, _>>()?;
    let admit = Admit { unstarted, queued };
    process(ctx, &ProcessAsk::Admit(admit)).await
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

impl Awaiting for ComputeHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        let placement = placement(&ctx).await?;
        let node = placement.node;
        let loaded = ctx.env().height;
        match event {
            Event::Placed { .. } => {
                let rows = left(pending(&ctx, &node)?, loaded);
                let requeued = rows.into_iter().map(|row| requeue(&ctx, row));
                first_refusal(program::all(requeued).await)
            }
            Event::Head { height, since } => {
                let due = due(pending(&ctx, &node)?, since, height);
                let offer = offer(&ctx, &node)?;
                let admitted = match &offer {
                    Some(offer) => admitted(&ctx, offer, &due).await,
                    None => Ok(Vec::new()),
                };
                let (claims, unadmitted) = match admitted {
                    Ok(claims) => (claims, None),
                    Err(refusal) => (Vec::new(), Some(refusal)),
                };
                let claimed = claims.into_iter().map(|id| claimed(&ctx, id));
                let mut ended = program::all(claimed).await;
                let runs = due.into_iter().map(|row| ran::run(&ctx, row, offer.clone()));
                ended.extend(program::all(runs).await);
                ended.extend(unadmitted.map(Err));
                first_refusal(ended)
            }
            Event::Unfinished { since, height, why } => {
                let rows = due(pending(&ctx, &node)?, since, height);
                let cuts = rows.into_iter().map(|row| cut(&ctx, row, why.clone()));
                first_refusal(program::all(cuts).await)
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
        assert_eq!(covered(rows, &offer).unwrap(), [3, 4]);
    }
}
