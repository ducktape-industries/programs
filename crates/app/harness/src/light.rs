//! An agent whose settings say `light`: it is told who it is, where it speaks and the tools its file
//! names, and may call those alone. The text its turn ends on is its answer, which harness posts for
//! it, as a call of its own, where the newest message that waits was said. So does the text of an agent
//! whose turns are whole (whole_turns.rs), and an agent whose settings say `tools` has those alone too.
//! A text a person wrote behind before anybody could read a word of it is held back once, so that
//! whoever writes twice reads one answer; one that somebody may be reading is finished and posted. The
//! text of a whole turn woken by work goes where that work began. In an encrypted talk (talks) the
//! text goes to the talk alone, whatever waits elsewhere: nobody could read it there.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::Address;
use rooms_trait::direct;
use serde_json::json;
use std::ops::ControlFlow;
use store::Map;

use crate::agents::{Agent, listed};
use crate::config::Light;
use crate::owed::{RECORDS, Record, held_by, owed_in, waited_for};
use crate::post_input::posting;
use crate::state::{CALLS, FRAMES, POST_ORIGINS};
use crate::threads::lasting;
use crate::tools::turn_end::goes_with_an_answer;
use crate::unsettled::{Between, Stretch};
use crate::{
    Body, CallState, HarnessNotice, HeardInput, Place, Said, Stop, ThreadRow, Via, Waiter, wire,
};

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
const BROKEN_OFF: &str = "your turn was broken off in the middle, through nothing you did. What you had done until then is done, and what you posted stands, so go on from there.";
const HAD_ANSWERED: &str = "You had answered by then, so the text you end on next goes nowhere, but to a message that came since.";
const NOT_READ: &str = "Nobody has read what you wrote beside that.";
const SAME_PLACE: &str =
    "The text you end on next goes to the same place, whatever you hear from elsewhere before it.";

impl LightAsk {
    /// The call that posts words of this ask that came first at `height`.
    pub(crate) fn call_from(&self, height: u64) -> String {
        format!("{ANSWER}{}-{height}", self.upto)
    }

    /// The call the text of this ask is posted by.
    fn call(&self, ctx: &QueryCtx, thread: u64) -> Result<String, Error> {
        let written = crate::unsettled::written_now(ctx, thread)?;
        Ok(written.map_or_else(|| answer_call(self.upto), |words| words.call))
    }

    fn still_waiting(&self, ctx: &QueryCtx) -> Result<Vec<(u64, Record)>, Error> {
        let mut waiting = Vec::new();
        for &id in &self.answers {
            waiting.extend(RECORDS.get(ctx, &id)?.map(|record| (id, record)));
        }
        Ok(waiting)
    }
}

/// The call that posts the whole text of a turn asked at the frame `upto`.
pub(crate) fn answer_call(upto: u64) -> String {
    format!("{ANSWER}{upto}")
}

/// Whether one of the messages was put to the agent a second time, which each is once.
fn were_put_again(waiting: &[(u64, Record)]) -> bool {
    waiting.iter().any(|(_, record)| record.asked)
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
        if crate::whole_turns::asks(ctx, thread.id) {
            let key = thread.id;
            match origin(ctx, thread, &ask)? {
                Some(place) => ANSWERING_AT.put(ctx, &key, &place),
                None => ANSWERING_AT.remove(ctx, &key),
            }
        }
        ASKED.put(ctx, &thread.id, &ask);
    } else if let Some(tools) = tools {
        NAMED.put(ctx, &thread.id, &tools);
    }
    Ok(())
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    ANSWERING_AT.remove(ctx, &thread);
    ASKED.remove(ctx, &thread);
    NAMED.remove(ctx, &thread);
    WRITES_AGAIN.remove(ctx, &thread);
    crate::unsettled::let_go(ctx, thread);
}

pub(crate) fn answering(ctx: &QueryCtx, thread: u64) -> Result<Option<Vec<u64>>, Error> {
    Ok(ASKED.get(ctx, &thread)?.map(|ask| ask.answers))
}

/// As `answering`, where a text of the conversation's answers whatever waits, wherever that was said.
/// None for an encrypted talk, which answers what was said elsewhere by posting there.
pub(crate) fn answering_all(ctx: &QueryCtx, thread: u64) -> Result<Option<Vec<u64>>, Error> {
    match crate::talks::is_talk(ctx, thread) {
        true => Ok(None),
        false => answering(ctx, thread),
    }
}

/// The messages that wait where the text of an encrypted talk goes.
fn said_there(
    ctx: &QueryCtx,
    waiting: &[(u64, Record)],
    there: Option<&Destination>,
) -> Result<Vec<u64>, Error> {
    let mut said_there = Vec::new();
    for (id, record) in waiting {
        let is_there = Some(&Destination::of(ctx, record)?) == there;
        said_there.extend(is_there.then_some(*id));
    }
    Ok(said_there)
}

// the newest message that waits, or the one a text is to be written again for, and those said where
// its answer goes, whose authors read it too
fn answers(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Vec<u64>, Error> {
    let waiting = held_by(ctx, thread.id)?;
    if crate::talks::is_talk(ctx, thread.id) {
        return said_there(ctx, &waiting, Destination::of_a_talk(ctx, thread)?.as_ref());
    }
    let again = WRITES_AGAIN.get(ctx, &thread.id)?.unwrap_or_default();
    let first = match waiting.iter().rfind(|(id, _)| again.contains(id)) {
        Some(said) => Some(said),
        None => heard_last(ctx, thread, &waiting)?,
    };
    let Some((newest, record)) = first else {
        return Ok(Vec::new());
    };
    let there = Destination::of(ctx, record)?;
    let mut answers = vec![*newest];
    for (id, other) in waiting.iter().filter(|(id, _)| id != newest) {
        let is_beside = Destination::of(ctx, other)? == there;
        answers.extend(is_beside.then_some(*id));
    }
    Ok(answers)
}

/// Whether a person wrote where the text of an ask goes since the model was asked.
fn is_written_behind(
    ctx: &QueryCtx,
    thread: u64,
    ask: &LightAsk,
    there: &Destination,
) -> Result<bool, Error> {
    for came in waited_for(ctx, thread)? {
        let is_unread = came.person.is_some() && !ask.answers.contains(&came.id);
        if !is_unread {
            continue;
        }
        if Destination::of(ctx, &came.record)? == *there {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether an answer that begins now stands behind a person's message where it goes, so that one text is
/// to answer both.
pub(crate) fn answers_both(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let Some(ask) = ASKED.get(ctx, &id)? else {
        return Ok(false);
    };
    let thread = crate::agents::thread(ctx, id)?;
    let said = crate::replies::read(ctx, id)?.map_or_else(Vec::new, |partial| partial.said);
    let Some(there) = Destination::of_the_text(ctx, &thread, &ask, &said)? else {
        return Ok(false);
    };
    let may_wait = !were_put_again(&ask.still_waiting(ctx)?);
    Ok(may_wait && is_written_behind(ctx, id, &ask, &there)?)
}

/// Where a text goes, whether or not a word may be written in that thread by now.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Destination {
    at: Address,
    thread: Option<u64>,
}

impl Destination {
    /// Where a message is answered.
    fn of(ctx: &QueryCtx, record: &Record) -> Result<Destination, Error> {
        Ok(Destination {
            at: crate::timelines::address_of(&record.channel)?,
            thread: goes_in(ctx, record)?,
        })
    }

    /// The place of an encrypted talk.
    fn of_a_talk(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<Destination>, Error> {
        let place = crate::conversations::binding(ctx, thread)?;
        Ok(place.map(|place| Destination {
            at: place.address(),
            thread: None,
        }))
    }

    /// Where the text a turn ends on goes, if anywhere.
    fn of_the_text(
        ctx: &QueryCtx,
        thread: &ThreadRow,
        ask: &LightAsk,
        said: &[Said],
    ) -> Result<Option<Destination>, Error> {
        if crate::talks::is_talk(ctx, thread.id) {
            return Destination::of_a_talk(ctx, thread);
        }
        if ask.answers.is_empty() {
            return Destination::unasked(ctx, thread, said);
        }
        match ask.still_waiting(ctx)?.first() {
            Some((_, record)) => Ok(Some(Destination::of(ctx, record)?)),
            None => Ok(None),
        }
    }

    /// Where the text of a turn goes that answers no message, as one that work of the agent's own woke
    /// when it was over: back to where it started the work. It goes
    /// nowhere where a post of the turn itself was said there, or the turn is the rest of one that had
    /// answered before it broke off, nor for an agent asked reply by reply, whose post it is to say so.
    fn unasked(
        ctx: &QueryCtx,
        thread: &ThreadRow,
        said: &[Said],
    ) -> Result<Option<Destination>, Error> {
        if !crate::whole_turns::asks(ctx, thread.id) {
            return Ok(None);
        }
        if crate::whole_turns::had_answered(ctx, thread.id)? {
            return Ok(None);
        }
        let Some(place) = begun_at(ctx, thread)? else {
            return Ok(None);
        };
        let before = crate::turn_pages::before(ctx, thread.id)?.posts;
        let posts = posts_where_it_answers(ctx, thread, before, said)?;
        Ok(posts.is_empty().then(|| Destination {
            at: place.address(),
            thread: place.root(),
        }))
    }
}

fn begun_at(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<Place>, Error> {
    let origin = ANSWERING_AT.get(ctx, &thread.id)?;
    Ok(origin.or_else(|| crate::channels::opened_bound(&thread.place, &thread.title)))
}

pub(crate) fn posts_where_it_answers(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    before: Vec<String>,
    said: &[Said],
) -> Result<Vec<String>, Error> {
    let Some(place) = begun_at(ctx, thread)? else {
        return Ok(Vec::new());
    };
    let mut posts = before;
    for said in said {
        let Said::ToolUse { id, name, input } = said else {
            continue;
        };
        let Some((at, text)) = posting(name, input) else {
            continue;
        };
        let at = crate::place_names::place_named(ctx, at)?;
        if is_said_in(ctx, thread, &place, &at, &text)? {
            posts.push(id.clone());
        }
    }
    let mut may_stand = Vec::new();
    for call in posts {
        let made = CALLS.get(ctx, &(thread.id, call.clone()))?;
        match made.map(|made| made.state) {
            Some(CallState::Done { failed: true, .. }) => {}
            Some(CallState::Done { failed: false, .. }) => return Ok(vec![call]),
            _ => may_stand.push(call),
        }
    }
    Ok(may_stand)
}

fn is_said_in(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    place: &Place,
    at: &Place,
    text: &str,
) -> Result<bool, Error> {
    if at == place {
        return Ok(true);
    }
    let links = crate::messages::links_said(text);
    let at = at.thread_address(at.root());
    let spoken_for = crate::buried::spoken_for(ctx, thread.agent, &at, &links, None);
    let mut spoken_for = spoken_for.into_iter();
    Ok(spoken_for.any(|thread| Place::of(thread.clone(), thread.thread()) == *place))
}

// a person's message in their direct room is answered as the talk goes on, at its top level, and any
// other in its own discussion, where an agent that handed the turn over has it back
fn goes_in(ctx: &QueryCtx, record: &Record) -> Result<Option<u64>, Error> {
    let between_two = record.in_room && direct::peers(&record.channel).is_some();
    reply_in(
        ctx,
        between_two,
        record.envelope.author.account(),
        record.discussion,
    )
}

fn reply_in(
    ctx: &QueryCtx,
    between_two: bool,
    author: Option<AccountNumber>,
    discussion: Option<u64>,
) -> Result<Option<u64>, Error> {
    let in_a_talk = match author {
        Some(author) if between_two => crate::posted::is_person(ctx, author)?,
        _ => false,
    };
    Ok(match in_a_talk {
        true => None,
        false => discussion,
    })
}

pub(crate) const ANSWERING_AT: Map<u64, Place> = Map::new("whole-turns-answering-at/");
pub(crate) const CALLED_AT: Map<(u64, u64), Place> = Map::new("whole-turns-called-at/");
pub(crate) const BOOKED_AT: Map<u64, Place> = Map::new("whole-turns-booked-at/");

pub(crate) fn booked(ctx: &ExecCtx, thread: u64, entry: u64) -> Result<(), Error> {
    if let Some(place) = ANSWERING_AT.get(ctx, &thread)? {
        BOOKED_AT.put(ctx, &entry, &place);
    }
    Ok(())
}

pub(crate) fn called(ctx: &ExecCtx, thread: u64, turn: u64) -> Result<(), Error> {
    if let Some(place) = ANSWERING_AT.get(ctx, &thread)? {
        CALLED_AT.put(ctx, &(thread, turn), &place);
    }
    Ok(())
}

fn origin(ctx: &QueryCtx, thread: &ThreadRow, ask: &LightAsk) -> Result<Option<Place>, Error> {
    if let Some((_, record)) = ask.still_waiting(ctx)?.first() {
        let to = Destination::of(ctx, record)?;
        return Ok(Some(Place::of(to.at, to.thread)));
    }
    let told = crate::whole_turns::TOLD.get(ctx, &thread.id)?.unwrap_or(0);
    let mut back = FRAMES.back_from(thread.id, ask.upto);
    while let Some(frame) = back.next(ctx)? {
        if frame.seq <= told {
            break;
        }
        let call = match &frame.body {
            Body::Heard { items } => {
                for item in items.iter().rev() {
                    let Some(place) = crate::whole_turns::discussion(item) else {
                        continue;
                    };
                    let direct = direct::peers(&place.room()).is_some();
                    let root = reply_in(ctx, direct, item.envelope.author.account(), place.root())?;
                    return Ok(Some(Place::of(place.address(), root)));
                }
                continue;
            }
            Body::Harness { notice } => match notice {
                HarnessNotice::Call { call, .. } => {
                    let made = crate::private_work::MADE_IN.get(ctx, &(thread.id, call.clone()))?;
                    (made.unwrap_or(thread.id), call.as_str())
                }
                HarnessNotice::Ran { entry, .. } => {
                    return BOOKED_AT.get(ctx, entry);
                }
                HarnessNotice::WorkEnded { of, .. } => match &of.waiter {
                    Waiter::Call { thread, call, .. } => (*thread, call.as_str()),
                    Waiter::Run { entry } => return BOOKED_AT.get(ctx, entry),
                },
                _ => continue,
            },
            Body::Turn { .. } => break,
            body => match body.ends() {
                Some(call) if is_answer(call) => {
                    return ANSWERING_AT.get(ctx, &thread.id);
                }
                Some(call) => (thread.id, call),
                None => continue,
            },
        };
        let (owner, call) = call;
        let position = crate::state::CALL_POSITIONS.get(ctx, &(owner, call.to_owned()))?;
        let place = match position {
            Some((turn, _)) => CALLED_AT.get(ctx, &(owner, turn))?,
            None => None,
        };
        return match place {
            Some(place) => Ok(Some(place)),
            None => crate::speaks::opened_for(ctx, owner),
        };
    }
    Ok(crate::channels::opened_bound(&thread.place, &thread.title))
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

fn goes(ctx: &QueryCtx, thread: &ThreadRow, to: Destination) -> Result<Goes, Error> {
    let Destination {
        at,
        thread: reply_to,
    } = to;
    let its_thread = crate::timelines::thread_at(at.clone(), reply_to);
    let is_buried =
        crate::buried::is_buried(ctx, thread.agent, &its_thread, crate::buried::When::Now);
    if !is_buried.unwrap_or(false) {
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

pub(crate) fn answers_at(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    ask: &LightAsk,
    said: &[Said],
) -> Result<Option<Place>, Error> {
    let Some(there) = Destination::of_the_text(ctx, thread, ask, said)? else {
        return Ok(None);
    };
    let Goes { at, reply_to, .. } = goes(ctx, thread, there)?;
    Ok(Some(Place::of(at, reply_to)))
}

/// What something a conversation's reply said does to the words before it.
pub(crate) fn between(ctx: &QueryCtx, thread: u64) -> fn(&Said) -> Between {
    match crate::whole_turns::asks(ctx, thread) {
        true => crate::whole_turns::between_words,
        false => between_words,
    }
}

/// The words a conversation's reply wrote last.
pub(crate) fn last_stretch(ctx: &QueryCtx, thread: u64, said: &[Said]) -> Option<Stretch> {
    crate::unsettled::last_stretch(said, between(ctx, thread))
}

/// The text that answers as a conversation's reply stands so far.
pub(crate) fn last_words(ctx: &QueryCtx, thread: u64, said: &[Said]) -> Option<String> {
    let last = last_stretch(ctx, thread, said).filter(|last| last.is_last);
    last.map(|last| last.text)
}

/// What answers is the text behind the last tool the reply's provider ran, and none where it calls a tool
/// but one that goes with an answer.
fn between_words(said: &Said) -> Between {
    match said {
        Said::ServerToolUse { .. } | Said::ServerToolResult(_) => Between::Passes,
        Said::ToolUse { name, .. } if goes_with_an_answer(name) => Between::Nothing,
        Said::ToolUse { .. } => Between::EndsWords,
        Said::Text(_) | Said::Cited { .. } | Said::Thinking { .. } | Said::RedactedThinking(_) => {
            Between::Nothing
        }
    }
}

/// What becomes of a light agent's text.
pub(crate) enum Answer {
    /// The post harness makes of it.
    Posted { call: String, input: String },
    /// It is not posted, since a person wrote behind it and one text is to answer all. Where it had
    /// words, no later text is held back for these messages.
    HeldBack {
        call: String,
        answers: Vec<u64>,
        had_words: bool,
    },
    /// It is not posted, since the turn broke off and is asked on: the text that one ends on answers for
    /// both, where a post of the turn had not done so.
    GoesOn {
        call: String,
        answers: Vec<u64>,
        had_answered: bool,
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
    let was_cut = crate::whole_turns::was_cut(ctx, thread.id, reply);
    let goes_on = reply.stop == Stop::Pause || was_cut;
    let words = last_words(ctx, thread.id, &reply.said).filter(|_| !goes_on);
    let says_nothing = words.is_none() && !was_cut;
    if says_nothing {
        return Ok(None);
    }
    let waiting = ask.still_waiting(ctx)?;
    let Some(there) = Destination::of_the_text(ctx, thread, &ask, &reply.said)? else {
        return Ok(None);
    };
    let owed: Vec<u64> = waiting.iter().map(|(id, _)| *id).collect();
    let is_posted_as_it_is =
        were_put_again(&waiting) || crate::unsettled::are_read(ctx, thread.id)?;
    let may_wait = !thread.closed && (was_cut || !is_posted_as_it_is);
    let gives_way = may_wait && is_written_behind(ctx, thread.id, &ask, &there)?;
    if gives_way {
        return Ok(Some(Answer::HeldBack {
            call: ask.call(ctx, thread.id)?,
            answers: owed,
            had_words: crate::unsettled::written_now(ctx, thread.id)?.is_some(),
        }));
    }
    let Some(words) = words else {
        return Ok(None);
    };
    let Goes { at, reply_to, link } = goes(ctx, thread, there)?;
    let text = match link {
        Some(link) => format!("{words}\n\n{link}"),
        None => words,
    };
    let input = json!({ "at": at, "reply_to": reply_to, "text": text, "owed": owed });
    Ok(Some(Answer::Posted {
        call: ask.call(ctx, thread.id)?,
        input: input.to_string(),
    }))
}

pub(crate) fn cut_off(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    said: &[Said],
    again: bool,
) -> Result<bool, Error> {
    let Some(ask) = ASKED.get(ctx, &thread.id)? else {
        return Ok(false);
    };
    crate::unsettled::let_go(ctx, thread.id);
    if !again {
        WRITES_AGAIN.remove(ctx, &thread.id);
        return Ok(false);
    }
    let there = Destination::of_the_text(ctx, thread, &ask, said)?;
    WRITES_AGAIN.put(ctx, &thread.id, &ask.answers);
    Ok(there.is_none())
}

/// What becomes of the text of a turn that broke off and is asked on.
pub(crate) fn asked_on(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    said: &[Said],
) -> Result<Option<Answer>, Error> {
    let Some(ask) = ASKED.get(ctx, &thread.id)? else {
        return Ok(None);
    };
    let there = Destination::of_the_text(ctx, thread, &ask, said)?;
    let waiting = ask.still_waiting(ctx)?.into_iter();
    let call = ask.call(ctx, thread.id)?;
    crate::unsettled::broke_off(ctx, thread.id, &ask, said)?;
    Ok(Some(Answer::GoesOn {
        call,
        answers: waiting.map(|(id, _)| id).collect(),
        had_answered: there.is_none(),
    }))
}

/// What the agent is told of a turn of its that broke off, as it is asked on.
pub(crate) fn goes_on(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    answers: &[u64],
    had_answered: bool,
) -> Body {
    crate::whole_turns::ASKED_ON.put(ctx, &thread, &had_answered);
    let its_text = match had_answered {
        true => HAD_ANSWERED.to_owned(),
        false => {
            WRITES_AGAIN.put(ctx, &thread, &answers.to_vec());
            format!("{NOT_READ} {SAME_PLACE}")
        }
    };
    Body::Arrived {
        call: call.to_owned(),
        tool: crate::post_input::POST.to_owned(),
        text: format!("{BROKEN_OFF} {its_text}"),
        failed: !had_answered,
    }
}

/// What the agent is told of a text that is held back.
pub(crate) fn held_back(
    ctx: &ExecCtx,
    thread: u64,
    call: &str,
    answers: &[u64],
    had_words: bool,
) -> Result<Body, Error> {
    if had_words {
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
pub(crate) fn is_written(ctx: &ExecCtx, thread: u64) -> Result<(), Error> {
    WRITES_AGAIN.remove(ctx, &thread);
    crate::unsettled::answered(ctx, thread)
}

fn not_posted_since(why: &str) -> String {
    format!("what you wrote was not posted: {why}")
}

// whether what it wrote is still being posted: until it is, what it answers looks open
pub(crate) fn is_posting(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let Some(ask) = ASKED.get(ctx, &thread)? else {
        return Ok(false);
    };
    let post = CALLS.get(ctx, &(thread, ask.call(ctx, thread)?))?;
    Ok(post.is_some_and(|post| {
        !matches!(
            post.state,
            CallState::Done { .. } | CallState::Voided { .. }
        )
    }))
}

/// The messages a post of an agent answers, where it is a light agent's: those its text names, since one
/// that came while the text was written stands before it and was not read, and none where a tool of its
/// says something on the way.
pub(crate) fn names(
    ctx: &QueryCtx,
    agent: AccountNumber,
    message_id: &String,
) -> Result<Option<Vec<u64>>, Error> {
    let Some((thread, call)) = POST_ORIGINS.get(ctx, message_id)? else {
        return Ok(None);
    };
    let is_its_own = lasting(ctx, thread)?.is_some_and(|one| one.agent == agent);
    if !is_its_own {
        return Ok(None);
    }
    if is_answer(&call) {
        let post = CALLS.get(ctx, &(thread, call))?;
        return Ok(post.map(|post| owed_in(&post.input)));
    }
    let answers_with_a_text = ASKED.has(ctx, &thread) && !crate::whole_turns::asks(ctx, thread);
    Ok(answers_with_a_text.then(Vec::new))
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

/// Asks a conversation once more for the answers its text gives, or answers those that posts give. An
/// encrypted talk gives both, and is asked for its text first.
pub(crate) fn put_again(
    ctx: &ExecCtx,
    id: u64,
    unasked: Vec<(u64, Record)>,
) -> Result<ControlFlow<Body, Vec<(u64, Record)>>, Error> {
    let Some(answers) = answering(ctx, id)? else {
        return Ok(ControlFlow::Continue(unasked));
    };
    if !crate::talks::is_talk(ctx, id) {
        return Ok(ControlFlow::Break(for_its_text(ctx, &answers, unasked)));
    }
    let (its_own, elsewhere): (Vec<_>, Vec<_>) =
        (unasked.into_iter()).partition(|(id, _)| answers.contains(id));
    Ok(match its_own.is_empty() {
        true => ControlFlow::Continue(elsewhere),
        false => ControlFlow::Break(for_its_text(ctx, &answers, its_own)),
    })
}

/// Whether a message was said in the conversation's own encrypted talk, which its text answers.
pub(crate) fn is_said_in_its_talk(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    record: &Record,
) -> Result<bool, Error> {
    if !crate::talks::is_talk(ctx, thread.id) {
        return Ok(false);
    }
    let there = Destination::of_a_talk(ctx, thread)?;
    Ok(there == Some(Destination::of(ctx, record)?))
}

// what waits is put again one place at a time, since one text goes to one place: first what the last
// ask was to answer, which is its second chance, then the newest of the rest
fn for_its_text(ctx: &ExecCtx, answers: &[u64], waiting: Vec<(u64, Record)>) -> Body {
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

pub(crate) fn conversation_words(bound: Option<&Place>, also: &[Place]) -> String {
    let mut places: Vec<&Place> = bound.into_iter().collect();
    places.extend(also.iter().filter(|place| Some(*place) != bound));
    match places.is_empty() {
        true => {
            "Messages from every place reach this one conversation, and each says where it was \
                 said."
                .to_owned()
        }
        false => format!("This conversation is held at {}.", listed(&places)),
    }
}

pub(crate) fn manual(agent: &Agent, network: &Result<String, String>, light: &Light) -> String {
    let network = match network {
        Ok(network) => format!("the ducktape network {network}"),
        Err(_) => "this ducktape network".to_owned(),
    };
    let mut manual = format!(
        "- You are {name}, account {number} on {network}, managed by account {manager}.\n\
         - What stands under a line that opens with `heard` is said to you by the account its \
         from=\"<name> (account <n>)\" names: \"you\" in it is you, \"I\" and \"my\" are that account.\n\
         - Answer by writing: the text you end on is posted for you, as it stands, where the newest \
         message was said. Markdown works, and <@N> calls account N. A message said elsewhere that \
         still waits comes to you again by itself. {who_can_read}",
        who_can_read = crate::agents::WHO_CAN_READ,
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
