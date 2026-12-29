//! An agent whose settings say `light`: it is told who it is, where it speaks and the tools its file
//! names, and may call those alone. The text its turn ends on is its answer, which harness posts for
//! it, as a call of its own, where the newest message that waits was said. So does the text of an agent
//! whose turns are whole (whole_turns.rs), and an agent whose settings say `tools` has those alone too.
//! A text a person wrote behind is held back once, so that whoever writes twice reads one answer.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::Address;
use serde_json::json;
use store::Map;

use crate::agents::{Agent, listed};
use crate::config::Light;
use crate::owed::{RECORDS, Record, held_by, owed_in, waited_for};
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

/// The tools a conversation was last asked with whose agent's settings name them and which answers by
/// posting.
pub(crate) const NAMED: Map<u64, Vec<String>> = Map::new("named-tools/");

/// The messages whose text was not posted and is to be written again, by conversation: the next text
/// goes where they were said, whatever was heard since.
pub(crate) const WRITES_AGAIN: Map<u64, Vec<u64>> = Map::new("writes-again/");

const ANSWER: &str = "answer-";

const WRITTEN_BEHIND: &str = "a person wrote there again before you were done, so nobody has read it. Answer all they wrote in one text";
const SAME_PLACE: &str =
    "The text you end on next goes to the same place, whatever you hear from elsewhere before it.";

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

pub(crate) fn has(named: Option<&[String]>, tool: &str) -> bool {
    named.is_none_or(|named| named.iter().any(|name| name == tool))
}

/// The tools a turn is asked with where its agent has no other, and whether the text the turn ends on
/// is its answer.
pub(crate) struct Asks {
    pub tools: Option<Vec<String>>,
    pub text_answers: bool,
}

// which messages the text answers is settled here: one that comes while it is written was not read
pub(crate) fn asked(ctx: &ExecCtx, thread: &ThreadRow, asks: Asks) -> Result<(), Error> {
    ASKED.remove(ctx, &thread.id);
    NAMED.remove(ctx, &thread.id);
    let Asks {
        tools,
        text_answers,
    } = asks;
    if text_answers {
        let ask = LightAsk {
            upto: thread.frames,
            tools: tools.unwrap_or_default(),
            answers: answers(ctx, thread)?,
        };
        ASKED.put(ctx, &thread.id, &ask);
    } else if let Some(tools) = tools {
        NAMED.put(ctx, &thread.id, &tools);
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    ASKED.remove(ctx, &thread);
    NAMED.remove(ctx, &thread);
    WRITES_AGAIN.remove(ctx, &thread);
}

pub(crate) fn answering(ctx: &QueryCtx, thread: u64) -> Result<Option<Vec<u64>>, Error> {
    Ok(ASKED.get(ctx, &thread)?.map(|ask| ask.answers))
}

// the newest message that waits, or the one a text is to be written again for, and those said where
// its answer goes, whose authors read it too
fn answers(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Vec<u64>, Error> {
    let waiting = held_by(ctx, thread.id)?;
    let again = WRITES_AGAIN.get(ctx, &thread.id)?.unwrap_or_default();
    let first = match waiting.iter().rfind(|(id, _)| again.contains(id)) {
        Some(said) => Some(said),
        None => heard_last(ctx, thread, &waiting)?,
    };
    let Some((newest, record)) = first else {
        return Ok(Vec::new());
    };
    let its_thread = goes_in(ctx, record)?;
    let mut answers = vec![*newest];
    for (id, other) in waiting.iter().filter(|(id, _)| id != newest) {
        let is_beside = is_answered_at(ctx, other, &record.root_key, its_thread)?;
        answers.extend(is_beside.then_some(*id));
    }
    Ok(answers)
}

fn is_answered_at(
    ctx: &QueryCtx,
    record: &Record,
    root_key: &str,
    its_thread: Option<u64>,
) -> Result<bool, Error> {
    let same_place = record.root_key == root_key;
    Ok(same_place && goes_in(ctx, record)? == its_thread)
}

/// Whether a person wrote where the text of an ask goes since the model was asked.
fn is_written_behind(
    ctx: &QueryCtx,
    thread: u64,
    ask: &LightAsk,
    record: &Record,
) -> Result<bool, Error> {
    let its_thread = goes_in(ctx, record)?;
    for came in waited_for(ctx, thread)? {
        let is_unread = came.person.is_some() && !ask.answers.contains(&came.id);
        if !is_unread {
            continue;
        }
        if is_answered_at(ctx, &came.record, &record.root_key, its_thread)? {
            return Ok(true);
        }
    }
    Ok(false)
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
        link: crate::buried::link_to(ctx, &its_thread)?,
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

/// The text that answers as a conversation's reply stands so far.
pub(crate) fn last_words(ctx: &QueryCtx, thread: u64, said: &[Said]) -> Option<String> {
    match crate::whole_turns::asks(ctx, thread) {
        true => crate::whole_turns::last_words(said),
        false => words_after_its_tools(said),
    }
}

/// The text a reply ends on, after the last tool its provider ran; none where it calls a tool.
fn words_after_its_tools(said: &[Said]) -> Option<String> {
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

/// What becomes of a light agent's text.
pub(crate) enum Answer {
    /// The post harness makes of it.
    Posted { call: String, input: String },
    /// It is not posted, since a person wrote behind it and one text is to answer all. Where the turn
    /// was done, no later text is held back for these messages.
    HeldBack {
        call: String,
        answers: Vec<u64>,
        was_done: bool,
    },
}

pub(crate) fn answer(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    reply: &wire::Reply,
) -> Result<Option<Answer>, Error> {
    let Some(ask) = ASKED.get(ctx, &thread.id)? else {
        return Ok(None);
    };
    let was_cut = reply.stop == Stop::ToolUse && crate::whole_turns::asks(ctx, thread.id);
    let goes_on = reply.stop == Stop::Pause || was_cut;
    let words = last_words(ctx, thread.id, &reply.said).filter(|_| !goes_on);
    let says_nothing = words.is_none() && !was_cut;
    if says_nothing {
        return Ok(None);
    }
    let waiting = ask.still_waiting(ctx)?;
    let Some((_, record)) = waiting.first() else {
        return Ok(None);
    };
    let owed: Vec<u64> = waiting.iter().map(|(id, _)| *id).collect();
    let was_put_again = waiting.iter().any(|(_, record)| record.asked);
    let may_wait = !thread.closed && (was_cut || !was_put_again);
    let gives_way = may_wait && is_written_behind(ctx, thread.id, &ask, record)?;
    if gives_way {
        return Ok(Some(Answer::HeldBack {
            call: ask.call(),
            answers: owed,
            was_done: !was_cut,
        }));
    }
    let Some(words) = words else {
        return Ok(None);
    };
    let Goes { at, reply_to, link } = goes(ctx, record)?;
    let text = match link {
        Some(link) => format!("{words}\n\n{link}"),
        None => words,
    };
    let input = json!({ "at": at, "reply_to": reply_to, "text": text, "owed": owed });
    Ok(Some(Answer::Posted {
        call: ask.call(),
        input: input.to_string(),
    }))
}

/// What the agent is told of a text that is held back.
pub(crate) fn held_back(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    answers: &[u64],
    was_done: bool,
) -> Result<Body, Error> {
    if was_done {
        asked_once_more(ctx, answers)?;
    }
    Ok(writes_again(ctx, thread, call, answers, WRITTEN_BEHIND))
}

fn writes_again(ctx: &ExecCtx, thread: u64, call: &str, answers: &[u64], why: &str) -> Body {
    WRITES_AGAIN.put(ctx, &thread, &answers.to_vec());
    Body::Arrived {
        call: call.to_owned(),
        tool: crate::post_input::POST.to_owned(),
        text: format!("{}. {SAME_PLACE}", not_posted_since(why)),
        failed: true,
    }
}

/// The text that was to be written again is written, and what comes next goes where it was heard.
pub(crate) fn is_written(ctx: &ExecCtx, thread: u64) {
    WRITES_AGAIN.remove(ctx, &thread);
}

fn not_posted_since(why: &str) -> String {
    format!("what you wrote was not posted: {why}")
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
pub(crate) fn not_posted(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    input: &str,
    why: &str,
) -> Result<Body, Error> {
    let answers = owed_in(input);
    Ok(match asked_once_more(ctx, &answers)? {
        true => writes_again(ctx, thread, call, &answers, why),
        false => Body::Notice {
            text: not_posted_since(why),
        },
    })
}

/// Whether any of the messages had not been put to the agent a second time before.
fn asked_once_more(ctx: &ExecCtx, answers: &[u64]) -> Result<bool, Error> {
    let mut is_the_second_time = false;
    for id in answers {
        let Some(mut record) = RECORDS.get(ctx, id)?.filter(|record| !record.asked) else {
            continue;
        };
        record.asked = true;
        RECORDS.put(ctx, id, &record);
        is_the_second_time = true;
    }
    Ok(is_the_second_time)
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
    let tools = match ASKED.get(ctx, &thread)? {
        Some(ask) => Some(ask.tools),
        None => NAMED.get(ctx, &thread)?,
    };
    let Some(tools) = tools else {
        return Ok(None);
    };
    let is_named = tools.iter().any(|name| name == tool);
    Ok((!is_named).then(|| match tools.is_empty() {
        true => format!("you have no tool named {tool}, nor any other: answer in words"),
        false => format!(
            "you have no tool named {tool}: yours are {}",
            tools.join(", ")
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
