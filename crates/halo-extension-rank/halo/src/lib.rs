//! The rank extension's placed code: it follows the asks rank names to this node and scores each new
//! one with the ranker it carries, its key opened from its seal, in halves while jev finds them too
//! long; a load fails what an earlier run may have left half answered.
mod hosted;
mod jev;
#[cfg(test)]
mod tests;

use abi::role::halo::{Event, Placement};
use contract::{Answer, Asked, Op, Ranked, Row};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};

use jev::Scoring;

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

async fn ranked(ctx: &Ctx, row: &Row) -> Result<Ranked, String> {
    let asked: Asked = abi::decode(&row.ask)
        .map_err(|fault| format!("the ask did not decode: {}", fault.sentence))?;
    let ranker = &asked.ranker;
    let opened = hosted::opened(ctx, ranker.sealed.clone())
        .await
        .map_err(|error| {
            format!(
                "ranker {}'s key did not open: {}",
                ranker.name, error.message
            )
        })?;
    let key = String::from_utf8(opened)
        .map_err(|_| format!("ranker {}'s key is not text", ranker.name))?;
    let head = jev::head(&ranker.url, key.trim());
    let mut scoring = Scoring::new(asked.items.len());
    while let Some(part) = scoring.next() {
        let items = &asked.items[part.clone()];
        let body = jev::question(&asked.question, items, &ranker.model);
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

async fn handled(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let answer = match ranked(ctx, &row).await {
        Ok(ranked) => Answer::Output(abi::encode(&ranked)),
        Err(why) => Answer::Failed(why),
    };
    answered(ctx, row.id, answer).await
}

impl Awaiting for RankHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if let Event::Placed { .. } | Event::Unfinished { .. } = event {
            let placement: Placement = hosted::placement(&ctx).await?;
            return halo_queue::placed_follow_assigned(&ctx, contract::PROGRAM, &placement.node)
                .await;
        }
        let assigned = halo_queue::placed_assigned(&ctx, contract::PROGRAM, event)?;
        let Some(mut assigned) = assigned else {
            return Ok(());
        };
        let failed = (assigned.lost(RESTARTED).into_iter())
            .map(|(row, why)| answered(&ctx, row.id, Answer::Failed(why)));
        let mut ran = program::all(failed).await;
        ran.extend(program::all(assigned.due.into_iter().map(|row| handled(&ctx, row))).await);
        ran.into_iter().collect()
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(RankHalo);
