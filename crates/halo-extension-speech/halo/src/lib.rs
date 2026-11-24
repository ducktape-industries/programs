//! The speech extension's placed code: on each head it opens each session offer handed to this node
//! and the service key beside it, creates the live session, and answers its id with the answer sdp
//! sealed to the app's key; a load fails what an earlier run may have left half answered.
mod hosted;
#[cfg(test)]
mod tests;

use abi::role::halo::http::{Head, Method};
use abi::role::halo::{Event, Placement};
use halo_queue::{Answer, Row};
use program::{Awaiting, Ctx, Error, Program, QueryCtx};
use speech::{Asked, Created, Op};

pub const RESTARTED: &str = "the halo restarted while this session was opened";

pub struct SpeechHalo;

impl Program for SpeechHalo {
    const NAME: &'static str = speech::PROGRAM;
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

pub fn head(url: &str, key: &str) -> Head {
    Head {
        method: Method::Post,
        target: url.to_owned(),
        headers: vec![
            ("content-type".to_owned(), "application/json".to_owned()),
            ("authorization".to_owned(), format!("Bearer {key}")),
        ],
    }
}

fn text(opened: Vec<u8>, what: &str) -> Result<String, String> {
    String::from_utf8(opened).map_err(|_| format!("the {what} is not text"))
}

async fn created(ctx: &Ctx, row: &Row) -> Result<Created, String> {
    let asked: Asked = abi::decode(&row.ask)
        .map_err(|fault| format!("the ask did not decode: {}", fault.sentence))?;
    let key = hosted::opened(ctx, asked.endpoint.sealed.clone())
        .await
        .map_err(|error| format!("the service key did not open: {}", error.message))?;
    let offer = hosted::opened(ctx, asked.offer.clone())
        .await
        .map_err(|error| format!("the offer did not open: {}", error.message))?;
    let body = speech::body(&asked.setup, &text(offer, "offer")?)?;
    let head = head(&asked.endpoint.url, text(key, "service key")?.trim());
    let response = hosted::fetched(ctx, head, body)
        .await
        .map_err(|error| format!("the service could not be reached: {}", error.message))?;
    let (live, answer) = speech::created(&response)?;
    let sealed = hosted::sealed(ctx, asked.to, answer.into_bytes())
        .await
        .map_err(|error| format!("the answer did not seal: {}", error.message))?;
    Ok(Created { live, sealed })
}

async fn answered(ctx: &Ctx, id: u64, answer: Answer) -> Result<(), Error> {
    hosted::submit(ctx, &Op::Answer { id, answer }).await
}

async fn handled(ctx: &Ctx, row: Row) -> Result<(), Error> {
    let answer = match created(ctx, &row).await {
        Ok(created) => Answer::Output(abi::encode(&created)),
        Err(why) => Answer::Failed(why),
    };
    answered(ctx, row.id, answer).await
}

fn pending(ctx: &Ctx, node: &[u8]) -> Result<Vec<Row>, Error> {
    halo_queue::placed_pending(ctx, speech::PROGRAM, node)
}

impl Awaiting for SpeechHalo {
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
program::export_awaiting!(SpeechHalo);
