//! The rank extension's placed code: on each head it scores the asks rank named to this node since
//! the last one with the ranker each carries, its key opened from its seal, in halves while jev
//! finds them too long; a load fails what an earlier run may have left half answered.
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
    halo_queue::placed_pending(ctx, contract::PROGRAM, node)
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
        let placement: Placement = hosted::placement(&ctx).await?;
        let loaded = ctx.env().height;
        match event {
            Event::Placed { .. } => {
                let rows = left(pending(&ctx, &placement.node)?, loaded);
                let failed = rows
                    .into_iter()
                    .map(|row| answered(&ctx, row.id, Answer::Failed(RESTARTED.to_owned())));
                program::all(failed).await.into_iter().collect()
            }
            Event::Head { height, since } => {
                let rows = due(pending(&ctx, &placement.node)?, since, height);
                let ran = program::all(rows.into_iter().map(|row| handled(&ctx, row))).await;
                ran.into_iter().collect()
            }
            Event::Unfinished { since, height, why } => {
                let rows = due(pending(&ctx, &placement.node)?, since, height);
                let failed = rows
                    .into_iter()
                    .map(|row| answered(&ctx, row.id, Answer::Failed(why.clone())));
                program::all(failed).await.into_iter().collect()
            }
            Event::Lane { .. } => Ok(()),
        }
    }
}

#[cfg(feature = "program")]
program::export_awaiting!(RankHalo);
