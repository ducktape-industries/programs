//! The speech extension's placed code: it follows the session offers handed to this node, opens each
//! new one and the service key beside it, creates the live session, and answers its id with the
//! answer sdp sealed to the app's key; a load fails what an earlier run may have left half answered.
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

impl Awaiting for SpeechHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if let Event::Placed { .. } | Event::Unfinished { .. } = event {
            let placement: Placement = hosted::placement(&ctx).await?;
            return halo_queue::placed_follow_assigned(&ctx, speech::PROGRAM, &placement.node)
                .await;
        }
        let assigned = halo_queue::placed_assigned(&ctx, speech::PROGRAM, event)?;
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
program::export_awaiting!(speech::Speech);
#[cfg(feature = "program")]
program::export_halo!(SpeechHalo);
