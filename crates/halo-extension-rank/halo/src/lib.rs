//! The rank extension's placed code: it follows the asks rank names to this node and scores each new
//! one with the ranker it carries, its key opened from its seal, in halves while the service finds
//! them too long, or says the service refused that key; it says the rankers added to it ready, and a load fails
//! what was left half answered.
mod hosted;
mod jev;
mod taking;
#[cfg(test)]
mod tests;

use abi::open::Open;
use abi::role::halo::{Event, Heads, Placement};
use contract::{Answer, Asked, Found, Op, Wire};
use halo_queue::Call;
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};

use jev::{Scoring, Unranked};

pub const RESTARTED: &str = "the halo restarted while this ask was scored";

pub struct RankHalo;

impl Program for RankHalo {
    const NAME: &'static str = contract::PROGRAM;
    type Op = Event;
    type Query = ();
    type Reply = ();

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

async fn answered(ctx: &Ctx, id: u64, answer: Answer) -> Result<(), Error> {
    hosted::submit(ctx, &Op::Answer { id, answer }).await
}

async fn ranked(ctx: &Ctx, row: &Call) -> Result<Found, Unranked> {
    let asked: Asked = abi::decode(&row.ask)
        .map_err(|fault| format!("the ask did not decode: {}", fault.sentence))?;
    let (ranker, service) = (&asked.ranker, &asked.service);
    if let Wire::Other(wire) = service.wire {
        let why = format!("ranker {ranker} speaks wire {wire}, which this node's rank does not");
        return Err(Unranked::Failed(why));
    }
    let opened = hosted::opened(ctx, service.sealed.clone())
        .await
        .map_err(|error| format!("ranker {ranker}'s seal did not open: {}", error.message))?;
    let key = taking::key_in(ranker, opened)?;
    let head = jev::head(&service.url, &key);
    let mut scoring = Scoring::new(asked.items.len());
    while let Some(part) = scoring.next() {
        let items = &asked.items[part.clone()];
        let body = jev::question(&asked.question, items, &service.model);
        let heard = match hosted::fetched(ctx, head.clone(), body).await {
            Ok(response) => jev::scored(items, &response),
            Err(error) => Err(jev::Unscored::Failed(format!(
                "jev could not be reached: {}",
                error.message
            ))),
        };
        scoring.heard(part, heard)?;
    }
    Ok(jev::ranked(&asked, scoring.scores()))
}

async fn handled(ctx: &Ctx, row: Call) -> Result<(), Error> {
    let id = row.id;
    match ranked(ctx, &row).await {
        Ok(found) => {
            let found = Open::of(&found);
            answered(ctx, id, Answer::Output(abi::encode(&found))).await
        }
        Err(Unranked::Failed(why)) => answered(ctx, id, Answer::Failed(why)).await,
        Err(Unranked::Refused(why)) => hosted::submit(ctx, &Op::Refused { id, why }).await,
    }
}

async fn followed(ctx: &Ctx) -> Result<(), Error> {
    let placement: Placement = hosted::placement(ctx).await?;
    halo_queue::placed_follow_assigned(ctx, &placement.node).await?;
    halo_queue::placed_follow(ctx, &taking::following(&ctx.env().program, &placement.node)).await?;
    let lost = Op::Lost {
        node: Vec::new(),
        limit: 0,
    };
    halo_queue::placed_hears(ctx, &lost, &Op::Hear).await
}

impl Placed for RankHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for RankHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        match event {
            Event::Placed { .. } | Event::Unfinished { .. } => followed(&ctx).await,
            Event::Seeded {
                id: taking::FOLLOWED,
                ..
            }
            | Event::Changed {
                id: taking::FOLLOWED,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                taking::taken(&ctx, &placement.node).await
            }
            Event::Unanswered {
                id: taking::FOLLOWED,
                writes,
                why,
                ..
            } => {
                let placement = hosted::placement(&ctx).await?;
                taking::unanswered(&ctx, &placement.node, &writes, why).await
            }
            event => {
                let assigned = halo_queue::placed_assigned(&ctx, event)?;
                let Some(mut assigned) = assigned else {
                    return Ok(());
                };
                let failed = (assigned.lost(RESTARTED).into_iter())
                    .map(|(row, why)| answered(&ctx, row.id, Answer::Failed(why)));
                let mut ran = program::all(failed).await;
                ran.extend(
                    program::all(assigned.due.into_iter().map(|row| handled(&ctx, row))).await,
                );
                ran.into_iter().collect()
            }
        }
    }
}
