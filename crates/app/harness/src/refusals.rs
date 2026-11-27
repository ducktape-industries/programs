//! A turn the model refused (stop reason `refusal`) leaves the context and is asked once more; a
//! second refusal in a row gives its input up to the manager. The place the conversation lives in
//! hears each, with what the provider said of the refusal.
use ::program::{Ctx, Error, ExecCtx};
use store::{Map, Set};

use crate::resume::Line;
use crate::state::ACTIVITY_ORIGINS;
use crate::turns::{append, give_up};
use crate::{Body, Place, Said, ThreadRow, Wire, wire};

pub(crate) const REFUSED_ONCE: Set<u64> = Set::new("refused-once/");
pub(crate) const STOP_DETAILS: Map<u64, String> = Map::new("stop-details/");

pub(crate) struct Refused {
    place: Option<Place>,
    handed_off: bool,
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
) -> Result<Refused, Error> {
    crate::tallies::turned(ctx, thread.id, &reply.usage)?;
    let place = lives_in(ctx, thread)?;
    let refusal = described(ctx, thread, reply)?;
    let asked_again = !REFUSED_ONCE.has(ctx, &thread.id);
    if asked_again {
        REFUSED_ONCE.insert(ctx, &thread.id);
        let detail = format!(
            "{refusal}: what it said is left out of the conversation, and harness asks it once more"
        );
        let text = detail.clone();
        append(ctx, thread, Body::Notice { text })?;
        crate::usage::model_retried(ctx, thread, &detail)?;
        return Ok(Refused {
            place,
            handed_off: false,
            detail,
        });
    }
    REFUSED_ONCE.remove(ctx, &thread.id);
    let detail = format!(
        "{refusal}, again after harness asked it once more: harness gives its input up and hands the conversation to its manager"
    );
    give_up(ctx, thread, detail.clone())?;
    Ok(Refused {
        place,
        handed_off: true,
        detail,
    })
}

pub(crate) fn refused_after_calls(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    refusal: String,
) -> Result<Refused, Error> {
    let place = lives_in(ctx, thread)?;
    let detail = format!(
        "{refusal} after its tool calls had started: the turn keeps its whole blocks for their results, and the conversation goes on from them"
    );
    let text = detail.clone();
    append(ctx, thread, Body::Notice { text })?;
    Ok(Refused {
        place,
        handed_off: false,
        detail,
    })
}

pub(crate) async fn tell(ctx: &Ctx, id: u64, refused: Option<Refused>) {
    let Some(Refused {
        place: Some(place),
        handed_off,
        detail,
    }) = refused
    else {
        return;
    };
    let Ok(row) = crate::agents::thread(ctx, id) else {
        return;
    };
    let status = match handed_off {
        true => conversations::message::Status::Failed,
        false => conversations::message::Status::Note,
    };
    let line = Line {
        message: "harness-refused",
        group: "refused",
        status,
        detail,
    };
    crate::resume::notice(ctx, &row, &place, line).await;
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
