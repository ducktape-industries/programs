//! The answers each agent owes, as conversations keeps them, held by the conversation that heard each:
//! a turn that ends with one open is asked again once and ends it unanswered after, and a closing
//! conversation hands what is still owed to the agent's live one.
use std::collections::BTreeMap;

use ::program::{Ctx, Error, ExecCtx, QueryCtx, invalid, unexpected_reply, wrong_state};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use serde_json::{Value, json};
use store::{Map, Set};

use crate::agents::{places_of, running, sender_words, thread};
use crate::conversations::route;
use crate::notice::UnansweredCall;
use crate::state::{PLACES, THREADS};
use crate::tools::Write;
use crate::turns::say;
use crate::{Asking, Body, Closed, Envelope, HarnessNotice, HeardInput, Op, Place, ThreadRow, Via};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub message_id: String,
    pub channel: String,
    pub root: Option<u64>,
    pub envelope: Envelope,
    pub held_by: Option<u64>,
    pub closed: Option<Closed>,
    pub asked: bool,
}

pub const OWED_HELD: Map<(AccountNumber, u64), Held> = Map::new("owed-held/");
pub const OWED_BY: Set<(u64, AccountNumber, u64)> = Set::new("owed-by/");
pub const OWED_UNHEARD: Set<(AccountNumber, u64)> = Set::new("owed-unheard/");

pub(crate) fn owed_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    message_id: &str,
) -> Result<Option<u64>, Error> {
    let asked = ::conversations::Query::OwedFor {
        account: agent,
        message_id: message_id.to_owned(),
    };
    match crate::reading::said_for(ctx, agent, &asked)? {
        ::conversations::Reply::Owed(line) => Ok(line.map(|line| line.id)),
        other => Err(unexpected_reply(
            ::conversations::PROGRAM,
            "OwedFor",
            &other,
        )),
    }
}

pub(crate) fn schema() -> Value {
    json!({
        "type": "array",
        "items": { "type": "integer" },
        "description": "the answers this call gives: each owed=<n> of a message you heard that gave you the turn. Answer each in its message's thread (reply_to its thread's root, the message itself when it was said at a top level that keeps threads). Harness sends the op, then closes each; where the op posts at a place that does not answer each of them, it is refused whole, before anything is sent"
    })
}

pub(crate) fn owed_in(input: &str) -> Vec<u64> {
    let Ok(value) = serde_json::from_str::<Value>(input) else {
        return Vec::new();
    };
    let owed = value.get("owed").cloned().unwrap_or(Value::Null);
    serde_json::from_value(owed).unwrap_or_default()
}

fn answer_at(writes: &[Write]) -> Option<::conversations::Address> {
    let mut said = writes
        .iter()
        .filter(|write| write.target == ::conversations::PROGRAM);
    said.find_map(
        |write| match abi::decode::<::conversations::Op>(&write.payload) {
            Ok(
                ::conversations::Op::Post { at, .. }
                | ::conversations::Op::PostText { at, .. }
                | ::conversations::Op::Notify { at, .. },
            ) => Some(at),
            _ => None,
        },
    )
}

pub(crate) fn answering(
    ctx: &QueryCtx,
    agent: AccountNumber,
    owed: Option<Vec<u64>>,
    writes: &[Write],
) -> Result<Option<::conversations::Op>, Error> {
    let Some(owed) = owed else {
        return Ok(None);
    };
    let at = answer_at(writes);
    if let Some(at) = &at {
        let asked = ::conversations::Query::Misplaced {
            account: agent,
            owed: owed.clone(),
            at: at.clone(),
        };
        match crate::reading::said_for(ctx, agent, &asked)? {
            ::conversations::Reply::Misplaced(misplaced) if misplaced.is_empty() => {}
            ::conversations::Reply::Misplaced(misplaced) => {
                return Err(invalid(format!(
                    "nothing was sent: a post at {} does not answer owed {misplaced:?}; answer each in its message's thread: reply_to its thread's root, the message itself when it was said at a top level that keeps threads",
                    at.root_key()
                )));
            }
            other => {
                return Err(unexpected_reply(
                    ::conversations::PROGRAM,
                    "Misplaced",
                    &other,
                ));
            }
        }
    }
    Ok(Some(::conversations::Op::Responded { owed, at }))
}

pub(crate) async fn respond(
    ctx: &Ctx,
    agent: AccountNumber,
    thread: u64,
    responded: ::conversations::Op,
) -> Result<(), Error> {
    let payload = abi::encode(&responded);
    let sent = crate::calls::sent_for(ctx, agent, ::conversations::PROGRAM.into(), payload).await;
    let Err(refused) = sent else {
        return Ok(());
    };
    let why = crate::calls::refusal(&refused);
    let text = format!(
        "the call's op applied, but closing the answers it named failed: {why}. They stay owed, and the turn's end asks for them again"
    );
    crate::calls::notice(ctx, thread, text)
}

pub(crate) fn hold(
    ctx: &ExecCtx,
    agent: AccountNumber,
    owed: u64,
    row: &::conversations::MsgRow,
    envelope: &Envelope,
    by: u64,
) -> Result<(), Error> {
    if let Some(before) = OWED_HELD.get(ctx, &(agent, owed))? {
        let_go(ctx, agent, owed, &before);
    }
    let held = Held {
        message_id: row.message_id.clone(),
        channel: crate::rooms::room(row).clone(),
        root: row.thread,
        envelope: envelope.clone(),
        held_by: Some(by),
        closed: None,
        asked: false,
    };
    OWED_HELD.put(ctx, &(agent, owed), &held);
    OWED_BY.insert(ctx, &(by, agent, owed));
    Ok(())
}

fn let_go(ctx: &ExecCtx, agent: AccountNumber, owed: u64, held: &Held) {
    OWED_HELD.remove(ctx, &(agent, owed));
    OWED_UNHEARD.remove(ctx, &(agent, owed));
    if let Some(by) = held.held_by {
        OWED_BY.remove(ctx, &(by, agent, owed));
    }
}

fn still_owed(ctx: &QueryCtx, agent: AccountNumber, owed: u64, held: &Held) -> Result<bool, Error> {
    Ok(owed_for(ctx, agent, &held.message_id)? == Some(owed))
}

pub(crate) fn closing(ctx: &ExecCtx, closed: u64) -> Result<(), Error> {
    let by = sender_words(ctx);
    let height = ctx.env().height;
    for (_, agent, owed) in OWED_BY.scan(ctx, OWED_BY.prefix_of(&closed))? {
        let Some(mut held) = OWED_HELD.get(ctx, &(agent, owed))? else {
            OWED_BY.remove(ctx, &(closed, agent, owed));
            continue;
        };
        held.closed = Some(Closed {
            thread: closed,
            by: by.clone(),
            height,
        });
        OWED_HELD.put(ctx, &(agent, owed), &held);
    }
    Ok(())
}

pub(crate) fn moved(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, agent, owed) in OWED_BY.scan(ctx, OWED_BY.prefix_of(&from))? {
        OWED_BY.remove(ctx, &(from, agent, owed));
        let Some(mut held) = OWED_HELD.get(ctx, &(agent, owed))? else {
            continue;
        };
        held.held_by = Some(to);
        OWED_HELD.put(ctx, &(agent, owed), &held);
        OWED_BY.insert(ctx, &(to, agent, owed));
    }
    Ok(())
}

pub(crate) fn returned(ctx: &ExecCtx, closed: &ThreadRow) -> Result<(), Error> {
    for (_, agent, owed) in OWED_BY.scan(ctx, OWED_BY.prefix_of(&closed.id))? {
        OWED_BY.remove(ctx, &(closed.id, agent, owed));
        let Some(mut held) = OWED_HELD.get(ctx, &(agent, owed))? else {
            continue;
        };
        held.held_by = None;
        OWED_HELD.put(ctx, &(agent, owed), &held);
        OWED_UNHEARD.insert(ctx, &(agent, owed));
    }
    deliver(ctx, closed.agent)
}

pub(crate) fn deliver(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    let unheard = OWED_UNHEARD.scan(ctx, OWED_UNHEARD.prefix_of(&agent))?;
    if unheard.is_empty() {
        return Ok(());
    }
    let Some(runs) = running(ctx, agent)? else {
        return Ok(());
    };
    let mut reached: BTreeMap<u64, Vec<(u64, Held)>> = BTreeMap::new();
    for (_, owed) in unheard {
        let Some(held) = OWED_HELD.get(ctx, &(agent, owed))? else {
            OWED_UNHEARD.remove(ctx, &(agent, owed));
            continue;
        };
        if !still_owed(ctx, agent, owed, &held)? {
            let_go(ctx, agent, owed, &held);
            continue;
        }
        let places = places_of(&held.channel, held.root)?;
        let place = Place::at(&held.channel, None)?.key();
        let (row, at, _) = route(ctx, &runs, &places, place)?;
        THREADS.put(ctx, &row.id, &row);
        PLACES.put(ctx, &(agent, at), &row.id);
        reached.entry(row.id).or_default().push((owed, held));
    }
    for (id, items) in reached {
        let mut row = thread(ctx, id)?;
        let told = items
            .iter()
            .map(|(owed, held)| HeardInput {
                envelope: held.envelope.clone(),
                via: Via::Owed {
                    owed: *owed,
                    wait: None,
                    closed: held.closed.clone(),
                },
            })
            .collect();
        say(ctx, &mut row, Body::Heard { items: told })?;
        THREADS.put(ctx, &id, &row);
        crate::resume::heard(ctx, id)?;
        for (owed, mut held) in items {
            held.held_by = Some(id);
            held.closed = None;
            held.asked = false;
            OWED_HELD.put(ctx, &(agent, owed), &held);
            OWED_BY.insert(ctx, &(id, agent, owed));
            OWED_UNHEARD.remove(ctx, &(agent, owed));
        }
        let resume = Op::Resume { thread: id };
        ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    }
    Ok(())
}

fn turn_ended(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    let idle = row.asking == Asking::Idle && row.open_calls == 0 && !row.due();
    let here = idle && !row.closed && !crate::external::is_external(ctx, row.id);
    Ok(here && !crate::failures::unresolved(ctx, row)?)
}

pub(crate) async fn rested(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    if !turn_ended(ctx, &row)? {
        return Ok(());
    }
    let mut unasked = Vec::new();
    let mut ended = Vec::new();
    for (_, agent, owed) in OWED_BY.scan(ctx, OWED_BY.prefix_of(&id))? {
        let Some(held) = OWED_HELD.get(ctx, &(agent, owed))? else {
            OWED_BY.remove(ctx, &(id, agent, owed));
            continue;
        };
        if !still_owed(ctx, agent, owed, &held)? {
            let_go(ctx, agent, owed, &held);
            continue;
        }
        match held.asked {
            true => ended.push((agent, owed, held)),
            false => unasked.push((agent, owed, held)),
        }
    }
    for (agent, owed, held) in ended {
        end_unanswered(ctx, id, agent, owed, &held).await?;
    }
    if unasked.is_empty() {
        return Ok(());
    }
    let mut calls = Vec::new();
    for (agent, owed, mut held) in unasked {
        calls.push(UnansweredCall {
            owed,
            author: held.envelope.author.clone(),
            name: held.envelope.name.clone(),
            place: held.envelope.place.clone(),
            seq: held.envelope.seq,
        });
        held.asked = true;
        OWED_HELD.put(ctx, &(agent, owed), &held);
    }
    let mut row = thread(ctx, id)?;
    let notice = HarnessNotice::Unanswered { calls };
    say(ctx, &mut row, Body::Harness { notice })?;
    THREADS.put(ctx, &id, &row);
    let resume = Op::Resume { thread: id };
    ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    Ok(())
}

async fn end_unanswered(
    ctx: &Ctx,
    thread: u64,
    agent: AccountNumber,
    owed: u64,
    held: &Held,
) -> Result<(), Error> {
    let ended = ::conversations::Op::EndedUnanswered { owed };
    let payload = abi::encode(&ended);
    let sent = crate::calls::sent_for(ctx, agent, ::conversations::PROGRAM.into(), payload).await;
    let_go(ctx, agent, owed, held);
    let Err(refused) = sent else {
        return Ok(());
    };
    let why = crate::calls::refusal(&refused);
    let text = format!(
        "ending owed={owed} unanswered was refused: {why}. This conversation lets it go and asks for it no more; conversations keeps it open"
    );
    crate::calls::notice(ctx, thread, text)
}

pub(crate) async fn drain(
    ctx: &Ctx,
    agent: AccountNumber,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<(), Error> {
    if running(ctx, agent)?.is_none() {
        return Err(wrong_state(format!("harness runs no agent {agent}")));
    }
    let asked = ::conversations::Query::OwedResponses {
        account: agent,
        page: store::PageRequest {
            after,
            limit: Some(limit.max(1)),
        },
    };
    let page = match crate::reading::said_for(ctx, agent, &asked)? {
        ::conversations::Reply::OwedResponses(page) => page,
        other => {
            return Err(unexpected_reply(
                ::conversations::PROGRAM,
                "OwedResponses",
                &other,
            ));
        }
    };
    let mut unheld = Vec::new();
    for line in &page.items {
        if OWED_HELD.get(ctx, &(agent, line.id))?.is_none() {
            unheld.push(line.id);
        }
    }
    if !unheld.is_empty() {
        let responded = ::conversations::Op::Responded {
            owed: unheld,
            at: None,
        };
        let payload = abi::encode(&responded);
        crate::calls::sent_for(ctx, agent, ::conversations::PROGRAM.into(), payload).await?;
    }
    ctx.set_return_data(abi::encode(&page.next));
    Ok(())
}
