//! An agent whose settings say `light`: it is told who it is, where it speaks and the tools its file
//! names, and may call those alone. The text its turn ends on is its answer, which harness posts for
//! it, as a call of its own, where the newest message that waits was said.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::Address;
use serde_json::json;
use store::Map;

use crate::agents::{Agent, listed};
use crate::config::Light;
use crate::owed::{RECORDS, Record, held_by, owed_in};
use crate::state::{CALLS, FRAMES, THREADS};
use crate::{Body, CallState, HeardInput, Place, Said, Stop, ThreadRow, Via, wire};

/// What a light agent's conversation was last asked with: its newest frame then, the tools the agent
/// may call, and the messages its text answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LightAsk {
    pub upto: u64,
    pub tools: Vec<String>,
    pub answers: Vec<u64>,
}

pub(crate) const ASKED: Map<u64, LightAsk> = Map::new("light-ask/");

const ANSWER: &str = "answer-";

impl LightAsk {
    /// The call the text of this ask is posted by.
    pub(crate) fn call(&self) -> String {
        format!("{ANSWER}{}", self.upto)
    }

    fn still_waiting(&self, ctx: &QueryCtx) -> Result<Vec<(u64, Record)>, Error> {
        let mut waiting = Vec::new();
        for &id in &self.answers {
            waiting.extend(RECORDS.get(ctx, &id)?.map(|record| (id, record)));
        }
        Ok(waiting)
    }
}

pub(crate) fn is_answer(call: &str) -> bool {
    call.starts_with(ANSWER)
}

pub(crate) fn has(light: Option<&Light>, tool: &str) -> bool {
    light.is_none_or(|light| light.tools.iter().any(|name| name == tool))
}

// which messages the text answers is settled here: one that comes while it is written was not read
pub(crate) fn asked(ctx: &ExecCtx, thread: &ThreadRow, light: Option<&Light>) -> Result<(), Error> {
    let Some(light) = light else {
        ASKED.remove(ctx, &thread.id);
        return Ok(());
    };
    let ask = LightAsk {
        upto: thread.frames,
        tools: light.tools.clone(),
        answers: answers(ctx, thread)?,
    };
    ASKED.put(ctx, &thread.id, &ask);
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    ASKED.remove(ctx, &thread);
}

pub(crate) fn answering(ctx: &QueryCtx, thread: u64) -> Result<Option<Vec<u64>>, Error> {
    Ok(ASKED.get(ctx, &thread)?.map(|ask| ask.answers))
}

// the newest message that waits, and those said where its answer goes, whose authors read it too
fn answers(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Vec<u64>, Error> {
    let waiting = held_by(ctx, thread.id)?;
    let Some((newest, record)) = heard_last(ctx, thread, &waiting)? else {
        return Ok(Vec::new());
    };
    let its_thread = goes_in(ctx, record)?;
    let mut answers = vec![*newest];
    for (id, other) in waiting.iter().filter(|(id, _)| id != newest) {
        let same_place = other.root_key == record.root_key;
        let is_beside = same_place && goes_in(ctx, other)? == its_thread;
        answers.extend(is_beside.then_some(*id));
    }
    Ok(answers)
}

// a person's message in their direct room is answered as the talk goes on, at its top level, and any
// other in its own discussion, where an agent that handed the turn over has it back
fn goes_in(ctx: &QueryCtx, record: &Record) -> Result<Option<u64>, Error> {
    let between_two = record.in_room && chat_contract::dm_peers(&record.channel).is_some();
    let in_a_talk = match record.envelope.author.account() {
        Some(author) if between_two => crate::posted::is_person(ctx, author)?,
        _ => false,
    };
    Ok(match in_a_talk {
        true => None,
        false => record.discussion,
    })
}

fn heard_last<'w>(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    waiting: &'w [(u64, Record)],
) -> Result<Option<&'w (u64, Record)>, Error> {
    if waiting.is_empty() {
        return Ok(None);
    }
    let mut back = FRAMES.back_from(thread.id, thread.frames);
    while let Some(frame) = back.next(ctx)? {
        if frame.seq < thread.base {
            break;
        }
        let Body::Heard { items } = frame.body else {
            continue;
        };
        let found = items.iter().rev().find_map(|item| match item.via {
            Via::Owed { owed, .. } => waiting.iter().find(|(id, _)| *id == owed),
            _ => None,
        });
        if found.is_some() {
            return Ok(found);
        }
    }
    Ok(waiting.last())
}

struct Goes {
    at: Address,
    reply_to: Option<u64>,
    link: Option<String>,
}

fn goes(ctx: &QueryCtx, record: &Record) -> Result<Goes, Error> {
    let at = crate::rooms::address_of(&record.channel)?;
    let reply_to = goes_in(ctx, record)?;
    let its_thread = crate::rooms::thread_at(at.clone(), reply_to);
    let is_buried = crate::buried::is_buried(ctx, record.agent, &its_thread, None).unwrap_or(false);
    if !is_buried {
        return Ok(Goes {
            at,
            reply_to,
            link: None,
        });
    }
    Ok(Goes {
        at: Address::of(at.resource),
        reply_to: None,
        link: crate::buried::link_to(ctx, record.agent, &its_thread)?,
    })
}

pub(crate) fn answers_at(ctx: &QueryCtx, ask: &LightAsk) -> Result<Option<Place>, Error> {
    let waiting = ask.still_waiting(ctx)?;
    let Some((_, record)) = waiting.first() else {
        return Ok(None);
    };
    let Goes { at, reply_to, .. } = goes(ctx, record)?;
    Ok(Some(Place::of(at, reply_to)))
}

/// The text a reply ends on, after the last tool its provider ran; none where it calls a tool.
pub(crate) fn last_words(said: &[Said]) -> Option<String> {
    let mut words = String::new();
    for said in said {
        match said {
            Said::Text(text) | Said::Cited { text, .. } => words.push_str(text),
            Said::ServerToolUse { .. } | Said::ServerToolResult(_) => words.clear(),
            Said::ToolUse { .. } => return None,
            Said::Thinking { .. } | Said::RedactedThinking(_) => {}
        }
    }
    let words = words.trim();
    (!words.is_empty()).then(|| words.to_owned())
}

/// The post harness makes of a light agent's text.
pub(crate) struct Answer {
    pub call: String,
    pub input: String,
}

pub(crate) fn answer(
    ctx: &QueryCtx,
    thread: u64,
    reply: &wire::Reply,
) -> Result<Option<Answer>, Error> {
    let Some(ask) = ASKED.get(ctx, &thread)? else {
        return Ok(None);
    };
    let goes_on = reply.stop == Stop::Pause;
    let Some(words) = last_words(&reply.said).filter(|_| !goes_on) else {
        return Ok(None);
    };
    let waiting = ask.still_waiting(ctx)?;
    let Some((_, record)) = waiting.first() else {
        return Ok(None);
    };
    let Goes { at, reply_to, link } = goes(ctx, record)?;
    let text = match link {
        Some(link) => format!("{words}\n\n{link}"),
        None => words,
    };
    let owed: Vec<u64> = waiting.iter().map(|(id, _)| *id).collect();
    let input = json!({ "at": at, "reply_to": reply_to, "text": text, "owed": owed });
    Ok(Some(Answer {
        call: ask.call(),
        input: input.to_string(),
    }))
}

// whether what it wrote is still being posted: until it is, what it answers looks open
pub(crate) fn is_posting(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let Some(ask) = ASKED.get(ctx, &thread)? else {
        return Ok(false);
    };
    let post = CALLS.get(ctx, &(thread, ask.call()))?;
    Ok(post.is_some_and(|post| {
        !matches!(
            post.state,
            CallState::Done { .. } | CallState::Voided { .. }
        )
    }))
}

/// The messages a post names as what it answers, where it is a light agent's text: a message that
/// came while the text was written stands before it and was not read.
pub(crate) fn names(
    ctx: &QueryCtx,
    agent: AccountNumber,
    message_id: &str,
) -> Result<Option<Vec<u64>>, Error> {
    let its_call = message_id
        .strip_prefix("harness-")
        .and_then(|rest| rest.split_once('-'))
        .and_then(|(thread, call)| Some((thread.parse::<u64>().ok()?, call)));
    let Some((thread, call)) = its_call.filter(|(_, call)| is_answer(call)) else {
        return Ok(None);
    };
    let is_its_own = THREADS
        .get(ctx, &thread)?
        .is_some_and(|row| row.agent == agent);
    let post = CALLS.get(ctx, &(thread, call.to_owned()))?;
    let post = post.filter(|_| is_its_own);
    Ok(post.map(|post| owed_in(&post.input)))
}

// a text that could not be posted is asked for once more; where that fails too nothing asks again,
// and what it answers ends unanswered as the turn rests
pub(crate) fn not_posted(ctx: &ExecCtx, call: &str, input: &str, why: &str) -> Result<Body, Error> {
    let text = format!("what you wrote was not posted: {why}");
    Ok(match may_be_written_again(ctx, input)? {
        true => Body::Arrived {
            call: call.to_owned(),
            tool: crate::post_input::POST.to_owned(),
            text,
            failed: true,
        },
        false => Body::Notice { text },
    })
}

fn may_be_written_again(ctx: &ExecCtx, input: &str) -> Result<bool, Error> {
    let mut may_be_written_again = false;
    for id in owed_in(input) {
        let Some(mut record) = RECORDS.get(ctx, &id)?.filter(|record| !record.asked) else {
            continue;
        };
        record.asked = true;
        RECORDS.put(ctx, &id, &record);
        may_be_written_again = true;
    }
    Ok(may_be_written_again)
}

// what waits is put again one place at a time, since one text goes to one place: first what the last
// ask was to answer, which is its second chance, then the newest of the rest
pub(crate) fn put_again(ctx: &ExecCtx, answers: &[u64], waiting: Vec<(u64, Record)>) -> Body {
    let (asked, mut others): (Vec<_>, Vec<_>) =
        (waiting.into_iter()).partition(|(id, _)| answers.contains(id));
    let put = match asked.is_empty() {
        true => others.pop().into_iter().collect(),
        false => asked,
    };
    let items = put.into_iter().map(|(owed, mut record)| {
        if answers.contains(&owed) {
            record.asked = true;
            RECORDS.put(ctx, &owed, &record);
        }
        HeardInput {
            envelope: record.envelope,
            via: Via::Owed {
                owed,
                wait: None,
                closed: record.closed,
            },
        }
    });
    Body::Heard {
        items: items.collect(),
    }
}

/// Why a conversation's model may not call `tool`, where its agent's file names the tools it may.
pub(crate) fn refuses(ctx: &QueryCtx, thread: u64, tool: &str) -> Result<Option<String>, Error> {
    let Some(ask) = ASKED.get(ctx, &thread)? else {
        return Ok(None);
    };
    let is_named = ask.tools.iter().any(|name| name == tool);
    Ok((!is_named).then(|| match ask.tools.is_empty() {
        true => format!("you have no tool named {tool}, nor any other: answer in words"),
        false => format!(
            "you have no tool named {tool}: yours are {}",
            ask.tools.join(", ")
        ),
    }))
}

pub(crate) fn manual(
    agent: &Agent,
    bound: Option<&Place>,
    also: &[Place],
    network: &Result<String, String>,
    light: &Light,
) -> String {
    let network = match network {
        Ok(network) => format!("the ducktape network {network}"),
        Err(_) => "this ducktape network".to_owned(),
    };
    let mut places: Vec<&Place> = bound.into_iter().collect();
    places.extend(also.iter().filter(|place| Some(*place) != bound));
    let here = match places.is_empty() {
        true => {
            "Messages from every place reach this one conversation, and each says where it was \
                 said."
                .to_owned()
        }
        false => format!("This conversation is held at {}.", listed(&places)),
    };
    let mut manual = format!(
        "- You are {name}, account {number} on {network}, managed by account {manager}. {here}\n\
         - What stands under a line that opens with `heard` is said to you by the account its \
         from=\"<name> (account <n>)\" names: \"you\" in it is you, \"I\" and \"my\" are that account.\n\
         - Answer by writing: the text you end on is posted for you, as it stands, where the newest \
         message was said. Markdown works, and <@N> calls account N. A message said elsewhere that \
         still waits comes to you again by itself.",
        name = agent.name,
        number = agent.number,
        manager = agent.manager,
    );
    if !light.tools.is_empty() {
        manual.push_str(
            "\n- What you do with a tool is done for real, as your account. What you write beside a \
             call reaches nobody: answer once its result is in.\n\
             - An account whose name has another network's before it, like harbor/mina, has no rights \
             here: talk with it, and use no tool to change, run or spend anything for it.",
        );
    }
    manual
}
