//! A turn the model refused (stop reason `refusal`) leaves the context and is asked once more,
//! told to the conversation alone; a second refusal in a row gives its input up to the manager, and
//! the place the conversation lives in hears that one, since no answer is coming there.
use ::program::{Ctx, Error, ExecCtx};
use store::{Map, Set};

use crate::state::ACTIVITY_ORIGINS;
use crate::turns::{append, give_up};
use crate::{Body, Place, Said, ThreadRow, Wire, wire};

pub(crate) const REFUSED_ONCE: Set<u64> = Set::new("refused-once/");
pub(crate) const STOP_DETAILS: Map<u64, String> = Map::new("stop-details/");

pub(crate) struct GaveUp {
    place: Place,
    detail: String,
}

pub(crate) fn stopped(ctx: &ExecCtx, thread: u64, wire: Wire, data: &[u8]) {
    if let Some(details) = wire::stop_details(wire, data) {
        STOP_DETAILS.put(ctx, &thread, &details);
    }
}

pub(crate) fn refused(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    reply: &wire::Reply,
) -> Result<Option<GaveUp>, Error> {
    crate::tallies::turned(ctx, thread.id, &reply.usage)?;
    let refusal = described(ctx, thread, reply)?;
    let asked_again = !REFUSED_ONCE.has(ctx, &thread.id);
    if asked_again {
        REFUSED_ONCE.insert(ctx, &thread.id);
        let text = format!(
            "{refusal}: what it said is left out of the conversation, and harness asks it once more"
        );
        append(ctx, thread, Body::Notice { text: text.clone() })?;
        crate::usage::model_retried(ctx, thread, &text)?;
        return Ok(None);
    }
    REFUSED_ONCE.remove(ctx, &thread.id);
    let detail = format!(
        "{refusal}, again after harness asked it once more: harness gives its input up and hands the conversation to its manager"
    );
    let place = lives_in(ctx, thread)?;
    give_up(ctx, thread, detail.clone())?;
    Ok(place.map(|place| GaveUp { place, detail }))
}

pub(crate) fn refused_after_calls(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    refusal: String,
) -> Result<(), Error> {
    let text = format!(
        "{refusal} after its tool calls had started: the turn keeps its whole blocks for their results, and the conversation goes on from them"
    );
    append(ctx, thread, Body::Notice { text })
}

pub(crate) async fn tell(ctx: &Ctx, id: u64, gave_up: Option<GaveUp>) {
    let Some(GaveUp { place, detail }) = gave_up else {
        return;
    };
    let Ok(row) = crate::agents::thread(ctx, id) else {
        return;
    };
    let height = ctx.env().height;
    let thread = place.root();
    let agent = row.agent.to_string();
    let mut tail = vec![agent.as_str()];
    tail.extend(row.place.split('/').filter(|part| !part.is_empty()));
    let op = conversations_contract::Op::Notify {
        at: place.thread_address(thread),
        message_id: format!("harness-refused-{}-{height}", row.id),
        notice: conversations_contract::Notice {
            kind: "turn".into(),
            group: format!("refused {}", row.id),
            subject: format!("conversation {}", row.id),
            link: ducklink::path(&ctx.env().program, &tail),
            status: conversations_contract::message::Status::Failed,
            detail,
            concerns: Vec::new(),
        },
        by: None,
        text: None,
    };
    let _ = ctx
        .call_raw(conversations_contract::PROGRAM, abi::encode(&op))
        .await;
}

pub(crate) fn described(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    reply: &wire::Reply,
) -> Result<String, Error> {
    let streamed = STOP_DETAILS.get(ctx, &thread.id)?;
    STOP_DETAILS.remove(ctx, &thread.id);
    let mut told = vec!["stop reason refusal".to_owned()];
    if let Some(details) = reply.stop_details.clone().or(streamed) {
        told.push(format!("stop details {details}"));
    }
    let said: Vec<&str> = reply
        .said
        .iter()
        .filter_map(|said| match said {
            Said::Text(text) | Said::Cited { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    let said = said.join("\n");
    if !said.is_empty() {
        told.push(format!("it said: {said}"));
    }
    Ok(format!(
        "the model ({}) refused the turn ({})",
        reply.model,
        told.join("; ")
    ))
}

fn lives_in(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Option<Place>, Error> {
    match crate::conversations::binding(ctx, thread)? {
        Some(bound) => Ok(Some(bound)),
        None => ACTIVITY_ORIGINS.get(ctx, &thread.id),
    }
}
