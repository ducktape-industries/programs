//! A turn the model refused (stop reason `refusal`) is not kept and is asked once more. Refused again, its conversation
//! compacts and the same input is asked once from there; refused there too, or with nothing to compact, the input is given up.
//! Whoever waits for the answer, else the place the conversation lives in, hears that it was shortened, or that none is coming.
use std::collections::BTreeMap;

use ::program::{AccountNumber, Ctx, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::message::Status;
use conversations_contract::{Address, Notice, Op};
use store::{Map, Set};

use crate::state::ACTIVITY_ORIGINS;
use crate::turns::{append, give_up};
use crate::{Body, Place, Said, ThreadRow, Wire, wire};

pub(crate) const REFUSED_ONCE: Set<u64> = Set::new("refused-once/");
pub(crate) const STOP_DETAILS: Map<u64, String> = Map::new("stop-details/");
pub(crate) const FRESH_STARTS: Map<u64, FreshStart> = Map::new("fresh-start/");

/// The one fresh start a conversation gets for an input the model refused twice in a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshDeserialize, BorshSerialize, BorshSchema)]
pub(crate) enum FreshStart {
    /// It compacts before the input is asked again.
    Due,
    /// It compacted, and the input is asked from there.
    Compacted,
}

pub(crate) const SHORTENED: &str = "the model would not answer here, so this conversation is being shortened and the last message is asked once more from there";
pub(crate) const NOT_ANSWERED: &str = "the model would not answer the last message, so no answer to it is coming; the next message is answered as usual";

pub(crate) struct Told {
    lives_in: Option<Place>,
    status: Status,
    detail: &'static str,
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
) -> Result<Option<Told>, Error> {
    crate::tallies::turned(ctx, thread.id, &reply.usage)?;
    let refusal = described(ctx, thread, reply)?;
    let had_its_fresh_start = FRESH_STARTS.has(ctx, &thread.id);
    let first_in_a_row = !had_its_fresh_start && !REFUSED_ONCE.has(ctx, &thread.id);
    if first_in_a_row {
        REFUSED_ONCE.insert(ctx, &thread.id);
        let text = format!(
            "{refusal}: what it said is left out of the conversation, and harness asks it once more"
        );
        asks_again(ctx, thread, text)?;
        return Ok(None);
    }
    if crate::model_change::active(ctx, thread.id)? {
        let text = format!("{refusal}, again after harness asked it once more");
        give_up(ctx, thread, text)?;
        return Ok(None);
    }
    let lives_in = lives_in(ctx, thread)?;
    let compacts = !had_its_fresh_start && crate::turns::has_a_settled_prefix(ctx, thread)?;
    let (status, detail) = match compacts {
        true => {
            FRESH_STARTS.put(ctx, &thread.id, &FreshStart::Due);
            let text = format!(
                "{refusal}, again after harness asked it once more: harness compacts the conversation and asks its input once from there"
            );
            asks_again(ctx, thread, text)?;
            (Status::Running, SHORTENED)
        }
        false => {
            append(ctx, thread, Body::Notice { text: refusal })?;
            give_up(ctx, thread, NOT_ANSWERED.to_owned())?;
            (Status::Failed, NOT_ANSWERED)
        }
    };
    Ok(Some(Told {
        lives_in,
        status,
        detail,
    }))
}

fn asks_again(ctx: &ExecCtx, thread: &mut ThreadRow, text: String) -> Result<(), Error> {
    append(ctx, thread, Body::Notice { text: text.clone() })?;
    crate::usage::model_retried(ctx, thread, &text)
}

pub(crate) fn compacts(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    Ok(FRESH_STARTS.get(ctx, &thread)? == Some(FreshStart::Due))
}

pub(crate) fn compacted(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    if compacts(ctx, thread)? {
        FRESH_STARTS.put(ctx, &thread, &FreshStart::Compacted);
    }
    Ok(())
}

pub(crate) fn cleared(ctx: &ExecCtx, thread: u64) {
    REFUSED_ONCE.remove(ctx, &thread);
    STOP_DETAILS.remove(ctx, &thread);
    FRESH_STARTS.remove(ctx, &thread);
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

pub(crate) async fn tell(ctx: &Ctx, id: u64, told: Option<Told>) {
    let Some(told) = told else {
        return;
    };
    let Ok(row) = crate::agents::thread(ctx, id) else {
        return;
    };
    let waiting = waiting_for_the_answer(ctx, id).unwrap_or_default();
    if waiting.is_empty() {
        return tell_where_it_lives(ctx, &row, told).await;
    }
    let height = ctx.env().height;
    for (n, (at, concerns)) in waiting.into_values().enumerate() {
        let op = Op::Notify {
            at,
            message_id: format!("harness-refused-{id}-{height}-{n}"),
            notice: notice(ctx, &row, &told, concerns),
            by: None,
            text: None,
        };
        let payload = abi::encode(&op);
        let _ = ctx
            .carry_raw_as(row.agent, conversations_contract::PROGRAM, payload)
            .await;
    }
}

type Waiting = BTreeMap<(String, Option<u64>), (Address, Vec<AccountNumber>)>;

fn waiting_for_the_answer(ctx: &Ctx, thread: u64) -> Result<Waiting, Error> {
    let mut waiting = Waiting::new();
    for (person, record) in crate::owed::to_people(ctx, thread)? {
        let at = crate::rooms::address_of(&record.channel)?;
        let at = crate::rooms::thread_at(at, record.discussion);
        let place = (record.channel, record.discussion);
        let (_, people) = waiting.entry(place).or_insert((at, Vec::new()));
        if !people.contains(&person) {
            people.push(person);
        }
    }
    Ok(waiting)
}

async fn tell_where_it_lives(ctx: &Ctx, row: &ThreadRow, told: Told) {
    let Some(place) = &told.lives_in else {
        return;
    };
    let op = Op::Notify {
        at: place.thread_address(place.root()),
        message_id: format!("harness-refused-{}-{}", row.id, ctx.env().height),
        notice: notice(ctx, row, &told, Vec::new()),
        by: None,
        text: None,
    };
    let _ = ctx
        .call_raw(conversations_contract::PROGRAM, abi::encode(&op))
        .await;
}

fn notice(ctx: &Ctx, row: &ThreadRow, told: &Told, concerns: Vec<AccountNumber>) -> Notice {
    let agent = row.agent.to_string();
    let mut tail = vec![agent.as_str()];
    tail.extend(row.place.split('/').filter(|part| !part.is_empty()));
    Notice {
        kind: "turn".into(),
        group: format!("refused {}", row.id),
        subject: format!("conversation {}", row.id),
        link: ducklink::path(&ctx.env().program, &tail),
        status: told.status,
        detail: told.detail.to_owned(),
        concerns,
    }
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
