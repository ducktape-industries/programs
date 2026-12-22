//! The speech extension's placed code: it follows the session offers handed to this node, opens each
//! new one and the service key beside it, creates the live session, and answers its id with the
//! answer sdp sealed to the app's key; a load fails what an earlier run may have left half answered.
mod hosted;
#[cfg(test)]
mod tests;

use abi::role::halo::http::{Head, Method};
use abi::role::halo::{Event, Heads, Placement};
use halo_queue::{Answer, Call};
use program::{Awaiting, Ctx, Error, Placed, Program, QueryCtx};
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

async fn created(ctx: &Ctx, call: &Call) -> Result<Created, String> {
    let asked: Asked = abi::decode(&call.ask)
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

async fn handled(ctx: &Ctx, call: Call) -> Result<(), Error> {
    let answer = match created(ctx, &call).await {
        Ok(created) => Answer::Output(abi::encode(&created)),
        Err(why) => Answer::Failed(why),
    };
    answered(ctx, call.id, answer).await
}

impl Placed for SpeechHalo {
    const HEADS: Heads = Heads::None;
}

impl Awaiting for SpeechHalo {
    async fn execute(ctx: Ctx, event: Event) -> Result<(), Error> {
        if let Event::Placed { .. } | Event::Unfinished { .. } = event {
            let placement: Placement = hosted::placement(&ctx).await?;
            halo_queue::placed_follow_assigned(&ctx, &placement.node).await?;
            let lost = Op::Lost {
                node: Vec::new(),
                limit: 0,
            };
            return halo_queue::placed_hears(&ctx, &lost, &Op::Hear).await;
        }
        let assigned = halo_queue::placed_assigned(&ctx, event)?;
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
