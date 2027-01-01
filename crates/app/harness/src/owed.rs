//! The answers each agent owes, as harness records them: a message that gave an agent the turn is
//! held by the conversation that heard it until the agent answers it where it was said, by posting
//! there or marking it answered. A turn that ends with one open and nothing left to move it is asked
//! again once and ended unanswered after, a page of them at a time and each end in a run of its own,
//! so no run grows with how many there are; a closing conversation hands its records to the live one.
//! What an agent harness doesn't run owes is held by a conversation it keeps itself, and ends with
//! the last of them. Words another conversation of the agent wrote for a place (`errands.rs`) are owed
//! there in the same way, by the one that talks there: until it says them, or leaves them
//! unsaid (`LeaveUnsaid`).
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, Range, code, invalid, wrong_state};
pub(crate) use harness_contract::Owed;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::ControlFlow;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use messaging_trait::message::Status;
use messaging_trait::{Address, Message, Notice};

use identity_role::AccountNumber;
use scheduler_role::run_apart;
use serde_json::{Value, json};

use store::{Item, LISTED, Map, PageRequest, PageResponse, Set};
use subscriptions_trait::{Went, announcement};

use crate::agents::{harnessed_agent, places_of, running, sender_words, thread};

use crate::conversations::route;
use crate::errands::Errand;
use crate::notice::UnansweredCall;
use crate::own_runs;
use crate::posted::Part;
use crate::resting::{Rest, rest_of};
use crate::state::{PLACES, THREADS};
use crate::tools::Write;
use crate::tools::deeds::Deeds;
use crate::turns::{hears_next, say};
use crate::{
    Body, Closed, Envelope, HarnessNotice, HeardInput, HeardWhy, Op, OwnRun, Place, Settlement,
    ThreadRow, Via,
};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Record {
    pub agent: AccountNumber,
    pub root_key: String,
    pub channel: String,
    pub root: Option<u64>,
    pub seq: u64,
    pub discussion: Option<u64>,
    pub in_room: bool,
    pub message_id: String,
    pub envelope: Envelope,
    pub held_by: Option<u64>,
    pub closed: Option<Closed>,
    pub asked: bool,
}

/// The seq of words to say, which no message has: messages are numbered from 1.
const NO_MESSAGE: u64 = 0;

impl Record {
    /// Words to say aren't a message that was said. A post that doesn't name them says something else, so
    /// they are owed still.
    pub(crate) fn is_to_say(&self) -> bool {
        matches!(self.envelope.why, HeardWhy::ToSay { .. })
    }

    fn answered_at(&self, root_key: &str, thread: Option<u64>, seq: u64) -> bool {
        let same_place = self.root_key == root_key;
        let mut answers_it = answered_in(self.discussion, self.in_room);
        same_place && self.seq <= seq && answers_it.any(|its| its == thread)
    }
}

/// The threads of its place a message is answered in: its own discussion, and the top level where it
/// was said there.
fn answered_in(discussion: Option<u64>, in_room: bool) -> impl Iterator<Item = Option<u64>> {
    [discussion].into_iter().chain(in_room.then_some(None))
}

fn discussed(threads: bool, thread: Option<u64>, seq: u64) -> (Option<u64>, bool) {
    let discussion = threads.then(|| thread.unwrap_or(seq));
    (discussion, threads && thread.is_none())
}

fn discussion_of(said: &Message) -> (Option<u64>, bool) {
    discussed(said.takes_threads(), said.thread(), said.seq)
}

/// Where a post answers this input: nowhere for one that is owed no answer.
pub(crate) fn answered_at(input: &HeardInput) -> Vec<Place> {
    let HeardInput { envelope, via } = input;
    let is_owed = matches!(via, Via::Owed { .. });
    let (true, Some(at), Some(seq)) = (is_owed, &envelope.place.post, envelope.seq) else {
        return Vec::new();
    };
    let (discussion, in_room) = discussed(envelope.threads, envelope.thread, seq);
    answered_in(discussion, in_room)
        .map(|thread| Place::of(at.clone(), thread))
        .collect()
}

pub const RECORDS: Map<u64, Record> = Map::new("records/");
pub(crate) const SETTLED: Map<u64, Settlement> = Map::new("records-settled/");
pub const RECORD_COUNT: Item<u64> = Item::new("record-count");
pub const RECORDS_AT: Set<(AccountNumber, String, u64, u64)> = Set::new("records-at/");
pub const RECORDS_BY: Set<(u64, u64)> = Set::new("records-by/");
pub const RECORDS_UNHEARD: Set<(AccountNumber, u64)> = Set::new("records-unheard/");
/// The answers on their way: what a conversation was told to answer and has ended no turn on since.
pub(crate) const ON_THEIR_WAY: Set<(u64, u64)> = Set::new("records-on-their-way/");
pub(crate) const UNANNOUNCED: Map<u64, Unannounced> = Map::new("records-over/");

/// An answer that is over, which nobody was told of yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Unannounced {
    agent: AccountNumber,
    author: Option<AccountNumber>,
    how: How,
}

/// How an answer is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) enum How {
    Given,
    NeverCame,
    OwedNoMore,
}

impl How {
    fn went(self) -> Went {
        match self {
            How::Given => Went::Ended,
            How::NeverCame => Went::Errored,
            How::OwedNoMore => Went::Withdrawn,
        }
    }
}

pub(crate) fn schema() -> Value {
    json!({
        "type": "array",
        "items": { "type": "integer" },
        "description": "the answers this post gives: each owed=<n> of a message you heard that gave you the turn, said in that message's thread (reply_to its thread's root, the message itself when it was said at a top level that keeps threads), or, where that thread is buried, at its place's top level with the thread's link in the text. Harness closes each once the post is sent. Words said in another room or place go there and answer none of them: what you owe stands until you say it where you were asked. An op that posts nothing closes none either"
    })
}

pub(crate) fn owed_in(input: &str) -> Vec<u64> {
    let Ok(value) = serde_json::from_str::<Value>(input) else {
        return Vec::new();
    };
    let owed = value.get("owed").cloned().unwrap_or(Value::Null);
    serde_json::from_value(owed).unwrap_or_default()
}

pub(crate) fn owed_for(
    ctx: &QueryCtx,
    agent: AccountNumber,
    said: &Message,
) -> Result<bool, Error> {
    let asks_for_words = said.notice().is_none() && takes_answers(said);
    Ok(asks_for_words && reads(ctx, agent, &said.message_id)?)
}

fn takes_answers(said: &Message) -> bool {
    let place = said.place.as_ref();
    !place.is_some_and(|place| place.sealed || place.closed)
}

/// Whether a message can still be answered: by a post, or in an encrypted talk by the text of a turn.
fn can_be_answered(ctx: &QueryCtx, record: &Record) -> Result<bool, Error> {
    let said = read_by(ctx, record.agent, &record.message_id)?;
    let in_a_talk = match record.held_by {
        Some(by) => crate::talks::is_talk(ctx, by),
        None => false,
    };
    Ok(said.is_some_and(|said| in_a_talk || takes_answers(&said)))
}

fn reads(ctx: &QueryCtx, agent: AccountNumber, message_id: &str) -> Result<bool, Error> {
    Ok(read_by(ctx, agent, message_id)?.is_some())
}

fn read_by(
    ctx: &QueryCtx,
    agent: AccountNumber,
    message_id: &str,
) -> Result<Option<Message>, Error> {
    match crate::messages::said_to(ctx, agent, message_id) {
        Ok(said) => Ok(said.filter(|said| !said.deleted)),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(None),
        Err(failed) => Err(failed),
    }
}

pub(crate) fn next_id(ctx: &ExecCtx) -> Result<u64, Error> {
    let id = RECORD_COUNT.get(ctx)?.unwrap_or(0) + 1;
    RECORD_COUNT.put(ctx, &id);
    Ok(id)
}

/// An owed answer as a reader is told it: its place by the address it has now.
pub(crate) fn told(ctx: &QueryCtx, id: u64, record: Record) -> Result<Owed, Error> {
    let at = crate::timelines::address_of(&record.channel)?;
    let at = crate::place_names::now_at(ctx, &at)?;
    Ok(Owed {
        id,
        at: crate::timelines::thread_at(at, record.root),
        seq: record.seq,
        message_id: record.message_id,
        author: record.envelope.author,
    })
}

pub(crate) fn owed_by(
    ctx: &QueryCtx,
    agent: AccountNumber,
    page: &PageRequest,
) -> Result<PageResponse<Owed>, Error> {
    let held = RECORDS_AT.range_of(ctx, &agent, page)?;
    let mut items = Vec::new();
    for (_, _, _, id) in held.items {
        let Some(record) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        items.push(told(ctx, id, record)?);
    }
    Ok(PageResponse {
        items,
        next: held.next,
        height: held.height,
    })
}

pub(crate) struct Waiting {
    pub(crate) id: u64,
    pub(crate) record: Record,
    pub(crate) person: Option<AccountNumber>,
}

pub(crate) fn held_by(ctx: &QueryCtx, thread: u64) -> Result<Vec<(u64, Record)>, Error> {
    let mut held = Vec::new();
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&thread))? {
        held.extend(RECORDS.get(ctx, &id)?.map(|record| (id, record)));
    }
    Ok(held)
}

pub(crate) fn waited_for(ctx: &QueryCtx, thread: u64) -> Result<Vec<Waiting>, Error> {
    let mut waiting = Vec::new();
    let mut people = BTreeMap::new();
    for (id, record) in held_by(ctx, thread)? {
        let author = record.envelope.author.account();
        let person = match author {
            Some(author) => match people.get(&author) {
                Some(is_person) => *is_person,
                None => {
                    let is_person = crate::posted::is_person(ctx, author)?;
                    people.insert(author, is_person);
                    is_person
                }
            },
            None => false,
        };
        let person = author.filter(|_| person);
        waiting.push(Waiting { id, record, person });
    }
    Ok(waiting)
}

pub(crate) fn to_people(
    ctx: &QueryCtx,
    thread: u64,
) -> Result<Vec<(AccountNumber, Record)>, Error> {
    let waiting = waited_for(ctx, thread)?.into_iter();
    Ok(waiting
        .filter_map(|waiting| Some((waiting.person?, waiting.record)))
        .collect())
}

/// What people asked at a room's top level that the conversation was told to answer and has ended no turn on
/// since.
pub(crate) fn asked_in_a_room(ctx: &QueryCtx, thread: u64) -> Result<Vec<Waiting>, Error> {
    let mut asked = waited_for(ctx, thread)?;
    asked.retain(|waiting| {
        let was_told = ON_THEIR_WAY.has(ctx, &(thread, waiting.id));
        was_told && waiting.person.is_some() && waiting.record.in_room
    });
    Ok(asked)
}

/// Notes the answers an input asks the model for, as it goes into the conversation.
pub(crate) fn heard(ctx: &ExecCtx, thread: u64, body: &Body) {
    for owed in asks_for(body) {
        ON_THEIR_WAY.insert(ctx, &(thread, owed));
    }
}

/// The answers an input asks the model for.
pub(crate) fn asks_for(body: &Body) -> Vec<u64> {
    match body {
        Body::Heard { items } => {
            let owed = items.iter().filter_map(|item| match item.via {
                Via::Owed { owed, .. } => Some(owed),
                Via::Heard | Via::Wait { .. } | Via::Queue { .. } => None,
            });
            owed.collect()
        }
        Body::Harness {
            notice: HarnessNotice::Unanswered { calls },
        } => calls.iter().map(|call| call.owed).collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn is_held_by(ctx: &QueryCtx, conversation: u64, owed: u64) -> Result<bool, Error> {
    Ok(held(ctx, conversation, owed)?.is_some())
}

/// What a turn read and left as it ended is owed an answer still, but none is on its way. What came while it
/// was being written is asked next.
pub(crate) fn turn_ended(ctx: &ExecCtx, thread: &ThreadRow) -> Result<(), Error> {
    let on_their_way = ON_THEIR_WAY.scan(ctx, ON_THEIR_WAY.prefix_of(&thread.id))?;
    if on_their_way.is_empty() {
        return Ok(());
    }
    let mut asked_next = BTreeSet::new();
    let mut back = crate::state::FRAMES.back_from(thread.id, thread.frames);
    while let Some(frame) = back.next(ctx)?.filter(|frame| frame.seq > thread.seen) {
        asked_next.extend(asks_for(&frame.body));
    }
    for read in on_their_way {
        if !asked_next.contains(&read.1) {
            ON_THEIR_WAY.remove(ctx, &read);
        }
    }
    Ok(())
}

/// Whether an answer to a person is on its way that can still be given where they asked, or words they
/// are to read.
pub(crate) fn a_persons_answer_is_on_its_way(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let newest_first = ON_THEIR_WAY.prefix_of(&thread).reverse();
    for (_, id) in ON_THEIR_WAY.scan(ctx, newest_first)? {
        let Some(asked) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        if asked.is_to_say() {
            return Ok(true);
        }
        if !from_a_person(ctx, &asked)? {
            continue;
        }
        if can_be_answered(ctx, &asked).unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Ends answers that never come. Whoever waits is told after it, since what is said there hands a
/// turn back only to who is owed nothing more there.
pub(crate) fn never_came(ctx: &ExecCtx, waiting: &[Waiting]) -> Result<(), Error> {
    let answers = waiting
        .iter()
        .map(|Waiting { id, record, .. }| (*id, record));
    over(ctx, answers, Settlement::Unanswered)
}

/// Ends the turns handed over for answers nobody could be told of, which a post there would end.
pub(crate) fn untold(ctx: &ExecCtx, waiting: &[Waiting]) -> Result<(), Error> {
    handed_over(ctx, waiting.iter().map(|waiting| &waiting.record))
}

pub(crate) fn hold(
    ctx: &ExecCtx,
    id: u64,
    agent: AccountNumber,
    said: &Message,
    envelope: &Envelope,
    by: u64,
) -> Result<(), Error> {
    let held = Carried {
        envelope: envelope.clone(),
        held_by: Some(by),
        closed: None,
        asked: false,
    };
    carry(ctx, id, agent, said, held)
}

pub(crate) struct Carried {
    pub(crate) envelope: Envelope,
    pub(crate) held_by: Option<u64>,
    pub(crate) closed: Option<Closed>,
    pub(crate) asked: bool,
}

pub(crate) fn carry(
    ctx: &ExecCtx,
    id: u64,
    agent: AccountNumber,
    said: &Message,
    held: Carried,
) -> Result<(), Error> {
    let root_key = said.root_key();
    let head = (agent, root_key.clone(), said.seq);
    for (_, _, _, before) in RECORDS_AT.scan(ctx, RECORDS_AT.prefix_of(&head))? {
        let record = RECORDS.get(ctx, &before)?;
        if let Some(record) = record.filter(|record| !record.is_to_say()) {
            over(ctx, [(before, &record)], Settlement::Withdrawn)?;
        }
    }
    let (discussion, in_room) = discussion_of(said);
    let record = Record {
        agent,
        root_key,
        channel: crate::timelines::room(said),
        root: said.thread(),
        seq: said.seq,
        discussion,
        in_room,
        message_id: said.message_id.clone(),
        envelope: held.envelope,
        held_by: held.held_by,
        closed: held.closed,
        asked: held.asked,
    };
    keep(ctx, id, &record);
    let author = record.envelope.author.account();
    announce(ctx, id, agent, author, Went::Asked)
}

/// Has whoever talks at a place owe it what another conversation of its agent wrote for it, together with
/// what that one owes there itself, and answers which one it is. An agent that has none there yet has
/// one from now on.
pub(crate) fn to_say(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    errand: Errand,
) -> Result<Option<u64>, Error> {
    let Errand {
        at,
        message_id,
        text,
    } = errand;
    let id = next_id(ctx)?;
    let root = at.thread();
    let channel = crate::timelines::of(&at);
    let timeline = crate::timelines::address_of(&channel)?;
    let author = Principal::Account(agent);
    let envelope = Envelope {
        name: crate::agents::bare_name(ctx, &author),
        author,
        client: None,
        why: HeardWhy::ToSay {
            conversation: writer,
            opened_for: crate::speaks::opened_for(ctx, writer)?,
        },
        threads: crate::agents::takes_threads(ctx, &timeline.resource),
        place: crate::agents::spot(ctx, timeline.resource.clone(), Some(timeline)),
        seq: None,
        thread: root,
        text,
        names: None,
    };
    let record = Record {
        agent,
        root_key: at.root_key(),
        channel,
        root,
        seq: NO_MESSAGE,
        discussion: root,
        in_room: false,
        message_id,
        envelope,
        held_by: None,
        closed: None,
        asked: false,
    };
    keep(ctx, id, &record);
    announce(ctx, id, agent, Some(agent), Went::Asked)?;
    let talks = || crate::conversations::talking_at(ctx, agent, &at);
    if talks()?.is_none() {
        deliver(ctx, agent)?;
    }
    let Some(talks) = talks()? else {
        return Ok(None);
    };
    passed_on(ctx, writer, &talks, &Place::of(at, root))?;
    Ok(Some(talks.id))
}

fn who_waits(ctx: &QueryCtx, author: Option<AccountNumber>) -> Result<&'static str, Error> {
    let Some(author) = author else {
        return Ok("others");
    };
    let of_another_network = author & identity_role::FOREIGN != 0;
    Ok(match of_another_network {
        true => "linked",
        false if crate::posted::is_person(ctx, author)? => "people",
        false => "others",
    })
}

fn announce(
    ctx: &ExecCtx,
    id: u64,
    agent: AccountNumber,
    author: Option<AccountNumber>,
    went: Went,
) -> Result<(), Error> {
    let who = who_waits(ctx, author)?;
    let (agent, number) = (agent.to_string(), id.to_string());
    let Some(address) = ducklink::path(&ctx.env().program, &["owed", &agent, who, &number]) else {
        return Ok(());
    };
    let how = match went {
        Went::Asked | Went::Started => "is owed",
        Went::Ended => "was given, or needed no words",
        Went::Errored => "never came: its turn ended without one",
        Went::Withdrawn => {
            "is owed no more: what it answers is gone or was heard anew, or its agent stopped taking turns"
        }
    };
    let announced = went.at(address, format!("answer {id} of agent {agent} {how}"));
    if let Some((subscriptions, announce)) = announcement(ctx, announced) {
        run_apart(ctx, subscriptions, announce);
    }
    Ok(())
}

/// Lets go of answers that are over and tells of them: of a page now, and of the rest in runs that
/// follow, so a post that answers however many messages costs its writer no more than a page.
fn over<'a>(
    ctx: &ExecCtx,
    answers: impl IntoIterator<Item = (u64, &'a Record)>,
    settled: Settlement,
) -> Result<(), Error> {
    let how = match settled {
        Settlement::Replied { .. } | Settlement::Marked => How::Given,
        Settlement::Unanswered => How::NeverCame,
        Settlement::Withdrawn => How::OwedNoMore,
    };
    let mut told = 0;
    let mut some_are_left = false;
    for (id, record) in answers {
        SETTLED.put(ctx, &id, &settled);
        let_go(ctx, id, record);
        let (agent, author) = (record.agent, record.envelope.author.account());
        if told < LISTED {
            announce(ctx, id, agent, author, how.went())?;
            told += 1;
            continue;
        }
        UNANNOUNCED.put(ctx, &id, &Unannounced { agent, author, how });
        some_are_left = true;
    }
    if some_are_left {
        own_runs::follow(ctx, OwnRun::AnswersOver);
    }
    Ok(())
}

pub(crate) fn announce_ended(ctx: &ExecCtx) -> Result<(), Error> {
    for (id, over) in unannounced(ctx)? {
        announce(ctx, id, over.agent, over.author, over.how.went())?;
    }
    Ok(())
}

pub(crate) fn let_go_unannounced(ctx: &ExecCtx) -> Result<(), Error> {
    unannounced(ctx)?;
    Ok(())
}

// takes the next page off the list, and has the one behind it follow
fn unannounced(ctx: &ExecCtx) -> Result<Vec<(u64, Unannounced)>, Error> {
    let page = UNANNOUNCED.batch(ctx, None, LISTED)?;
    for (id, _) in &page.rows {
        UNANNOUNCED.remove(ctx, id);
    }
    if page.next.is_some() {
        own_runs::follow(ctx, OwnRun::AnswersOver);
    }
    Ok(page.rows)
}

/// Ends answers, and with each the turn that was handed over for it.
fn end(ctx: &ExecCtx, answers: &[(u64, Record)], settled: Settlement) -> Result<(), Error> {
    let each = answers.iter().map(|(id, record)| (*id, record));
    over(ctx, each, settled)?;
    handed_over(ctx, answers.iter().map(|(_, record)| record))
}

fn keep(ctx: &ExecCtx, id: u64, record: &Record) {
    RECORDS.put(ctx, &id, record);
    let at = (record.agent, record.root_key.clone(), record.seq, id);
    RECORDS_AT.insert(ctx, &at);
    match record.held_by {
        Some(by) => {
            RECORDS_BY.insert(ctx, &(by, id));
            RECORDS_UNHEARD.remove(ctx, &(record.agent, id));
        }
        None => RECORDS_UNHEARD.insert(ctx, &(record.agent, id)),
    }
}

fn let_go(ctx: &ExecCtx, id: u64, record: &Record) {
    RECORDS.remove(ctx, &id);
    let at = (record.agent, record.root_key.clone(), record.seq, id);
    RECORDS_AT.remove(ctx, &at);
    RECORDS_UNHEARD.remove(ctx, &(record.agent, id));
    if let Some(by) = record.held_by {
        RECORDS_BY.remove(ctx, &(by, id));
        ON_THEIR_WAY.remove(ctx, &(by, id));
    }
}

pub(crate) fn respell(ctx: &ExecCtx, page: &PageRequest) -> Result<Option<Vec<u8>>, Error> {
    let batch = RECORDS.range(ctx, page)?;
    for (id, mut record) in batch.items {
        let spelled = crate::place_names::root_key(ctx, &record.root_key)?;
        if spelled == record.root_key {
            continue;
        }
        let at = (record.agent, record.root_key.clone(), record.seq, id);
        RECORDS_AT.remove(ctx, &at);
        record.root_key = spelled;
        keep(ctx, id, &record);
    }
    Ok(batch.next)
}

pub(crate) fn answered(
    ctx: &ExecCtx,
    agent: AccountNumber,
    root_key: &str,
    thread: Option<u64>,
    seq: u64,
    settled: Settlement,
) -> Result<bool, Error> {
    let mut closed = owed_at(ctx, agent, root_key)?;
    closed.retain(|(_, record)| !record.is_to_say() && record.answered_at(root_key, thread, seq));
    end(ctx, &closed, settled)?;
    Ok(!closed.is_empty())
}

fn owed_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    root_key: &str,
) -> Result<Vec<(u64, Record)>, Error> {
    let head = (agent, root_key.to_owned());
    let mut owed = Vec::new();
    for (_, _, _, id) in RECORDS_AT.scan(ctx, RECORDS_AT.prefix_of(&head))? {
        owed.extend(RECORDS.get(ctx, &id)?.map(|record| (id, record)));
    }
    Ok(owed)
}

/// Closes what one conversation owes in this part of a place, answered elsewhere.
pub(crate) fn answered_by(
    ctx: &ExecCtx,
    agent: AccountNumber,
    conversation: u64,
    part: &Part,
) -> Result<(), Error> {
    let held = held_there(ctx, conversation, part)?;
    let answered: Vec<u64> = held.into_iter().map(|(id, _)| id).collect();
    mark(ctx, agent, &answered)
}

/// The accounts whose messages in this part of a place its agent still owes an answer, but for
/// those `answered` names.
pub(crate) fn still_waiting(
    ctx: &QueryCtx,
    agent: AccountNumber,
    (root_key, discussion): &Part,
    answered: &[u64],
) -> Result<Vec<AccountNumber>, Error> {
    let owed = owed_at(ctx, agent, root_key)?.into_iter();
    let open = owed.filter(|(id, _)| !answered.contains(id));
    let there = open.filter(|(_, record)| !record.is_to_say() && record.discussion == *discussion);
    Ok(there
        .filter_map(|(_, record)| record.envelope.author.account())
        .collect())
}

/// The messages in this part of a place that a conversation owes an answer, and who wrote each.
pub(crate) fn held_there(
    ctx: &QueryCtx,
    conversation: u64,
    (root_key, discussion): &Part,
) -> Result<Vec<(u64, Option<AccountNumber>)>, Error> {
    let held = held_by(ctx, conversation)?.into_iter();
    let messages = held.filter(|(_, record)| !record.is_to_say());
    let there = messages
        .filter(|(_, record)| record.root_key == *root_key && record.discussion == *discussion);
    Ok(there
        .map(|(id, record)| (id, record.envelope.author.account()))
        .collect())
}

pub(crate) fn owes_at(
    ctx: &QueryCtx,
    conversation: u64,
    channel: &str,
    thread: Option<u64>,
) -> Result<bool, Error> {
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&conversation))? {
        let record = RECORDS.get(ctx, &id)?;
        let answered_there = record.is_some_and(|record| {
            record.channel == channel && record.answered_at(&record.root_key, thread, u64::MAX)
        });
        if answered_there {
            return Ok(true);
        }
    }
    Ok(false)
}

fn handed_over<'a>(
    ctx: &ExecCtx,
    answered: impl IntoIterator<Item = &'a Record>,
) -> Result<(), Error> {
    let mut places: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for record in answered {
        let place = (record.agent, &record.root_key);
        places.entry(place).or_default().insert(record.discussion);
    }
    for ((agent, root_key), discussions) in places {
        handoffs_over(ctx, agent, root_key, discussions)?;
    }
    Ok(())
}

fn handoffs_over(
    ctx: &ExecCtx,
    agent: AccountNumber,
    root_key: &str,
    mut answered: BTreeSet<Option<u64>>,
) -> Result<bool, Error> {
    for (_, still_owed) in owed_at(ctx, agent, root_key)? {
        if !still_owed.is_to_say() {
            answered.remove(&still_owed.discussion);
        }
    }
    crate::posted::over(ctx, root_key, answered, agent)
}

pub(crate) fn marked(
    ctx: &ExecCtx,
    agent: AccountNumber,
    at: &Address,
    seq: u64,
) -> Result<(), Error> {
    let (root_key, thread) = (at.root_key(), at.thread());
    let closed_one = answered(ctx, agent, &root_key, thread, seq, Settlement::Marked)?;
    let its_own_discussion = thread.or(Some(seq));
    let there = BTreeSet::from([thread, its_own_discussion]);
    let ended_one = handoffs_over(ctx, agent, &root_key, there)?;
    match closed_one | ended_one {
        true => Ok(()),
        false => Err(owes_nothing(ctx, agent, at, seq)?),
    }
}

pub(crate) fn left_unsaid(ctx: &ExecCtx, agent: AccountNumber, owed: u64) -> Result<(), Error> {
    let record = RECORDS.get(ctx, &owed)?;
    let words = record.filter(|record| record.agent == agent && record.is_to_say());
    let Some(words) = words else {
        return Err(wrong_state(format!(
            "nothing was left unsaid: owed={owed} is no words another conversation of yours wrote for you to say. What was heard as why=to-say is, until it is said (harness Owed lists it with you as its author); a message somebody else wrote is marked with Answered"
        )));
    };
    end(ctx, &[(owed, words)], Settlement::Withdrawn)
}

fn owes_nothing(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
    seq: u64,
) -> Result<Error, Error> {
    let mut owed = Vec::new();
    for (_, _, _, id) in RECORDS_AT.scan(ctx, RECORDS_AT.prefix_of(&agent))? {
        let Some(record) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        if record.is_to_say() {
            continue;
        }
        let its_place = Address::of_root_key(&record.root_key);
        if let Some(place) = its_place.filter(|place| place.resource == at.resource) {
            let stands_at = crate::timelines::thread_at(place, record.root);
            let stands_at = spelled(ctx, &stands_at)?;
            owed.push(format!("seq {} at {stands_at}", record.seq));
        }
    }
    let instead = match owed.is_empty() {
        true => "you owe none in that conversation at all".to_owned(),
        false => format!("what you owe in that conversation is {}", owed.join(", ")),
    };
    Ok(wrong_state(format!(
        "nothing was marked: you owe no answer at {} up to seq {seq}, and {instead} (harness Owed lists every answer you owe, each as Answered takes it)",
        spelled(ctx, at)?
    )))
}

fn spelled(ctx: &QueryCtx, at: &Address) -> Result<String, Error> {
    let at = crate::place_names::now_at(ctx, at)?;
    Ok(serde_json::to_string(&at).unwrap_or_default())
}

pub(crate) enum Answering {
    Hands { owed: Vec<u64>, to: u64 },
    Says { closes: Vec<u64>, leaves: Vec<u64> },
}

pub(crate) fn answering(
    ctx: &QueryCtx,
    writer: &ThreadRow,
    owed: Option<Vec<u64>>,
    writes: &[Write],
    does: &[Deeds],
) -> Result<Answering, Error> {
    let agent = writer.agent;
    let owed = owed.unwrap_or_default();
    if owed.is_empty() {
        return Ok(Answering::Says {
            closes: owed,
            leaves: Vec::new(),
        });
    }
    if let Some(to) = handed_in(ctx, writes) {
        return Ok(Answering::Hands { owed, to });
    }
    let Some(said) = does.iter().find_map(Deeds::says_now) else {
        return Ok(Answering::Says {
            closes: Vec::new(),
            leaves: owed,
        });
    };
    let mut said_at = crate::buried::spoken_for(ctx, agent, said.at, said.links, None);
    said_at.push(said.at.clone());
    let mut closes = Vec::new();
    let mut leaves = Vec::new();
    let mut misplaced = Vec::new();
    let mut instead = Vec::new();
    for id in owed {
        let Some(record) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        let answers_there =
            |at: &Address| record.answered_at(&at.root_key(), at.thread(), u64::MAX);
        let is_its_own = record.agent == agent;
        let its_place = crate::timelines::address_of(&record.channel)?;
        let is_said_near = record.is_to_say() && its_place.resource == said.at.resource;
        if is_its_own && (is_said_near || said_at.iter().any(answers_there)) {
            closes.push(id);
            continue;
        }
        // words in another conversation are for whoever reads that one, so they go there and answer nobody here
        if is_its_own && its_place.resource != said.at.resource {
            leaves.push(id);
            continue;
        }
        misplaced.push(id);
        if !is_its_own {
            continue;
        }
        let its_thread = crate::timelines::thread_at(its_place, record.discussion);
        if crate::buried::is_buried(ctx, agent, &its_thread, crate::buried::When::Now)? {
            let link = crate::buried::instead(ctx, &its_thread)?;
            instead.push(format!(". For owed {id}: {link}"));
        } else if let Some(root) = record.discussion {
            instead.push(format!(". Owed {id} is answered with reply_to {root}"));
        }
    }
    match misplaced.is_empty() {
        true => Ok(Answering::Says { closes, leaves }),
        false => Err(invalid(format!(
            "nothing was sent: a post at {} does not answer owed {misplaced:?}. An answer goes in its message's thread, and words that answer nobody go without owed{}",
            crate::place_names::now_at(ctx, said.at)?.root_key(),
            instead.concat()
        ))),
    }
}

pub(crate) fn mark(ctx: &ExecCtx, agent: AccountNumber, owed: &[u64]) -> Result<(), Error> {
    let mut answered = Vec::new();
    for &id in owed.iter().collect::<BTreeSet<_>>() {
        let record = RECORDS.get(ctx, &id)?;
        let its_own = record.filter(|record| record.agent == agent);
        answered.extend(its_own.map(|record| (id, record)));
    }
    end(
        ctx,
        &answered,
        Settlement::Replied {
            time: ctx.env().time,
        },
    )
}

// what an op whose words, if any, went to another place says of the answers it named: they stand
pub(crate) fn left(ctx: &QueryCtx, thread: u64, owed: &[u64]) -> Result<Option<String>, Error> {
    let mut standing = Vec::new();
    for &id in owed {
        let record = RECORDS.get(ctx, &id)?;
        if record.is_some_and(|record| record.held_by == Some(thread)) {
            standing.push(id);
        }
    }
    let said = format!(
        "nobody has heard an answer where they asked: owed {standing:?} stands until you post one there, or close it with harness Answered where no words are needed"
    );
    Ok((!standing.is_empty()).then_some(said))
}

pub(crate) fn closing(ctx: &ExecCtx, closed: u64) -> Result<(), Error> {
    let by = sender_words(ctx);
    let height = ctx.env().height;
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&closed))? {
        let Some(mut record) = RECORDS.get(ctx, &id)? else {
            RECORDS_BY.remove(ctx, &(closed, id));
            continue;
        };
        record.closed = Some(Closed {
            thread: closed,
            by: by.clone(),
            height,
        });
        RECORDS.put(ctx, &id, &record);
    }
    Ok(())
}

/// Ends the turn handed with a message to an agent harness doesn't run that is never told of it, so
/// whoever handed it on waits for nothing.
pub(crate) fn untold_outside(
    ctx: &ExecCtx,
    agent: AccountNumber,
    said: &Message,
) -> Result<(), Error> {
    let (discussion, _) = discussion_of(said);
    let there = BTreeSet::from([discussion]);
    handoffs_over(ctx, agent, &said.root_key(), there)?;
    Ok(())
}

/// What an agent harness doesn't run owes, as a conversation it keeps itself closes: another one it
/// keeps open holds it, and with none left it is owed no more.
pub(crate) fn closing_outside(ctx: &ExecCtx, closed: &ThreadRow) -> Result<(), Error> {
    let harness_runs_it = harnessed_agent(ctx, closed.agent)?.is_some();
    if harness_runs_it {
        return Ok(());
    }
    if let Some(other) = crate::external::open_one(ctx, closed.agent)? {
        return moved(ctx, closed.id, other);
    }
    end(ctx, &held_by(ctx, closed.id)?, Settlement::Withdrawn)
}

pub(crate) fn moved(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&from))? {
        let Some(record) = RECORDS.get(ctx, &id)? else {
            RECORDS_BY.remove(ctx, &(from, id));
            continue;
        };
        let_go(ctx, id, &record);
        taken_over(ctx, id, record, to);
    }
    Ok(())
}

pub(crate) fn to_work(
    ctx: &ExecCtx,
    from: u64,
    to: &ThreadRow,
    place: &Place,
) -> Result<(), Error> {
    for (id, record) in owed_there(ctx, from, to, place)? {
        let_go(ctx, id, &record);
        taken_over(ctx, id, record, to.id);
    }
    Ok(())
}

/// Whoever owes an answer from now on has not been asked for it, however often the one before was.
fn taken_over(ctx: &ExecCtx, id: u64, record: Record, to: u64) {
    let owes = Record {
        held_by: Some(to),
        asked: false,
        ..record
    };
    keep(ctx, id, &owes);
}

/// What one conversation owes at a place that another has now is owed by whoever hears it there, who
/// hears the messages themselves.
pub(crate) fn passed_on(
    ctx: &ExecCtx,
    from: u64,
    to: &ThreadRow,
    place: &Place,
) -> Result<(), Error> {
    for (id, mut record) in owed_there(ctx, from, to, place)? {
        let_go(ctx, id, &record);
        record.held_by = None;
        record.asked = false;
        keep(ctx, id, &record);
    }
    deliver(ctx, to.agent)
}

/// What `from` owes at a place that went to `to` and is answered where `to` hears now: a thread there
/// may be another's still.
fn owed_there(
    ctx: &QueryCtx,
    from: u64,
    to: &ThreadRow,
    place: &Place,
) -> Result<Vec<(u64, Record)>, Error> {
    let (root_key, root) = (place.address().root_key(), place.root());
    let mut there = Vec::new();
    for (id, record) in held_by(ctx, from)? {
        let in_its_thread = root.is_none_or(|root| record.discussion == Some(root));
        let was_said_there = record.root_key == root_key && in_its_thread;
        if !was_said_there {
            continue;
        }
        let places = places_of(&record.channel, record.discussion)?;
        let hears = crate::conversations::hearer(ctx, to.agent, &places)?;
        if hears.is_some_and(|row| row.id == to.id) {
            there.push((id, record));
        }
    }
    Ok(there)
}

fn handed_in(ctx: &QueryCtx, writes: &[Write]) -> Option<u64> {
    let me = &ctx.env().program;
    let to_harness = writes.iter().filter(|write| write.target == *me);
    to_harness
        .filter_map(|write| abi::decode::<Op>(&write.payload).ok())
        .find_map(|op| match op {
            Op::Hand { to, .. } => Some(to),
            _ => None,
        })
}

pub(crate) fn hand(
    ctx: &ExecCtx,
    agent: AccountNumber,
    owed: &[u64],
    to: u64,
) -> Result<(), Error> {
    let mut to = to;
    if thread(ctx, to)?.closed
        && let Some(heir) = crate::conversations::heir(ctx, to)?
    {
        to = heir.id;
    }
    for &id in owed {
        let Some(mut record) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        let goes_along = record.agent == agent && !record.is_to_say();
        if goes_along {
            let_go(ctx, id, &record);
            record.held_by = Some(to);
            keep(ctx, id, &record);
            ON_THEIR_WAY.insert(ctx, &(to, id));
        }
    }
    Ok(())
}

pub(crate) fn returned(ctx: &ExecCtx, closed: &ThreadRow) -> Result<(), Error> {
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&closed.id))? {
        let Some(mut record) = RECORDS.get(ctx, &id)? else {
            RECORDS_BY.remove(ctx, &(closed.id, id));
            continue;
        };
        let_go(ctx, id, &record);
        record.held_by = None;
        keep(ctx, id, &record);
    }
    deliver(ctx, closed.agent)
}

/// Says to an agent what was said to it while it heard nothing, a page at a time.
pub(crate) fn deliver(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    let page = RECORDS_UNHEARD.prefix_of(&agent).limit(LISTED);
    let unheard = RECORDS_UNHEARD.scan(ctx, page)?;
    if unheard.is_empty() {
        return Ok(());
    }
    let Some(runs) = running(ctx, agent)? else {
        return Ok(());
    };
    if unheard.len() as u64 == LISTED {
        own_runs::follow(ctx, OwnRun::Unheard { agent });
    }
    let mut reached: BTreeMap<u64, Vec<(u64, Record)>> = BTreeMap::new();
    let mut gone = Vec::new();
    for (_, id) in unheard {
        let Some(mut record) = RECORDS.get(ctx, &id)? else {
            RECORDS_UNHEARD.remove(ctx, &(agent, id));
            continue;
        };
        let said = read_by(ctx, record.agent, &record.message_id)?;
        let is_gone = said.is_none() && !record.is_to_say();
        if is_gone {
            gone.push((id, record));
            continue;
        }
        let in_a_talk = match &said {
            Some(said) => crate::talks::hears(ctx, &runs, said)?,
            None => None,
        };
        let (row, at) = match in_a_talk {
            Some(heard) => {
                record.envelope.text = heard.words;
                (heard.by, heard.at)
            }
            None => {
                let places = places_of(&record.channel, record.discussion)?;
                let place = Place::at(&record.channel, None)?.key();
                let (row, at, _) = route(ctx, &runs, &places, place)?;
                (row, at)
            }
        };
        THREADS.put(ctx, &row.id, &row);
        PLACES.put(ctx, &(agent, at), &row.id);
        reached.entry(row.id).or_default().push((id, record));
    }
    end(ctx, &gone, Settlement::Withdrawn)?;
    for (conversation, items) in reached {
        let mut row = thread(ctx, conversation)?;
        tell(ctx, &mut row, items)?;
        THREADS.put(ctx, &conversation, &row);
        crate::resume::heard(ctx, conversation)?;
        let resume = Op::Resume {
            thread: conversation,
        };
        ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    }
    Ok(())
}

/// A fresh talk needs the unanswered words themselves, not just the duty to answer them.
pub(crate) fn retold(ctx: &ExecCtx, from: u64, heir: &mut ThreadRow) -> Result<(), Error> {
    let mut items = Vec::new();
    let mut gone = Vec::new();
    for (id, record) in held_by(ctx, from)? {
        if is_gone(ctx, &record)? {
            gone.push((id, record));
        } else {
            items.push((id, record));
        }
    }
    end(ctx, &gone, Settlement::Withdrawn)?;
    if items.is_empty() {
        return Ok(());
    }
    tell(ctx, heir, items)
}

fn tell(ctx: &ExecCtx, row: &mut ThreadRow, items: Vec<(u64, Record)>) -> Result<(), Error> {
    let told = items
        .iter()
        .map(|(id, record)| HeardInput {
            envelope: record.envelope.clone(),
            via: Via::Owed {
                owed: *id,
                wait: None,
                closed: record.closed.clone(),
            },
        })
        .collect();
    say(ctx, row, Body::Heard { items: told })?;
    for (id, mut record) in items {
        let_go(ctx, id, &record);
        record.held_by = Some(row.id);
        record.closed = None;
        record.asked = false;
        keep(ctx, id, &record);
    }
    Ok(())
}

/// Whether the message was taken back, or its agent reads it no more.
fn is_gone(ctx: &QueryCtx, record: &Record) -> Result<bool, Error> {
    Ok(!record.is_to_say() && !reads(ctx, record.agent, &record.message_id)?)
}

fn from_a_person(ctx: &QueryCtx, record: &Record) -> Result<bool, Error> {
    match record.envelope.author.account() {
        Some(author) => crate::posted::is_person(ctx, author),
        None => Ok(false),
    }
}

pub(crate) async fn rested(ctx: &Ctx, id: u64) -> Result<(), Error> {
    looked_through(ctx, id, None).await
}

/// Looks through a page of the answers a conversation at rest owes, newest first. What is gone is let
/// go of, and what the model was not asked for once more it is asked for now. Where nothing is left to
/// ask, each that never came ends in a run of its own, since a room may refuse to hear of it, and the
/// page behind is looked through in another.
pub(crate) async fn looked_through(ctx: &Ctx, id: u64, below: Option<u64>) -> Result<(), Error> {
    let over = match rest_of(ctx, &thread(ctx, id)?)? {
        Rest::WorkGoesOn => return Ok(()),
        Rest::OnlyBooked => false,
        Rest::Over => true,
    };
    let page = newest(ctx, id, below)?;
    let is_whole = page.len() as u64 == LISTED;
    let behind = page.last().copied().filter(|_| is_whole);
    let answers = crate::light::answering_all(ctx, id)?;
    let mut unasked = Vec::new();
    let mut never_came = Vec::new();
    let mut gone = Vec::new();
    for owed in page {
        let Some(record) = RECORDS.get(ctx, &owed)? else {
            RECORDS_BY.remove(ctx, &(id, owed));
            continue;
        };
        if is_gone(ctx, &record)? {
            gone.push((owed, record));
            continue;
        }
        let asks_now = over || record.is_to_say() || from_a_person(ctx, &record)?;
        match was_asked(&record, owed, answers.as_deref()) {
            true if over => never_came.push(owed),
            false if asks_now => unasked.push((owed, record)),
            true | false => {}
        }
    }
    end(ctx, &gone, Settlement::Withdrawn)?;
    if unasked.is_empty() {
        for owed in never_came {
            own_runs::apart(ctx, OwnRun::Unanswered { thread: id, owed }).await;
        }
        if let Some(below) = behind {
            own_runs::apart(ctx, OwnRun::OwedBelow { thread: id, below }).await;
        }
        return Ok(());
    }
    unasked.reverse();
    let mut row = thread(ctx, id)?;
    let unasked = match crate::light::put_again(ctx, id, unasked)? {
        ControlFlow::Break(again) => return hears_next(ctx, &mut row, again),
        ControlFlow::Continue(by_posts) => by_posts,
    };
    let (words, messages): (Vec<_>, Vec<_>) =
        (unasked.into_iter()).partition(|(_, record): &(u64, Record)| record.is_to_say());
    if !messages.is_empty() {
        hears_next(ctx, &mut row, asked_to_answer(ctx, messages))?;
    }
    if !words.is_empty() {
        hears_next(ctx, &mut row, told_again(ctx, words))?;
    }
    Ok(())
}

fn newest(ctx: &QueryCtx, conversation: u64, below: Option<u64>) -> Result<Vec<u64>, Error> {
    let whole = RECORDS_BY.prefix_of(&conversation);
    let end = below.map_or(whole.end, |below| {
        Some(RECORDS_BY.key(&(conversation, below)))
    });
    let page = Range::new(whole.start, end).reverse().limit(LISTED);
    let held = RECORDS_BY.scan(ctx, page)?.into_iter();
    Ok(held.map(|(_, id)| id).collect())
}

fn was_asked(record: &Record, owed: u64, answers: Option<&[u64]>) -> bool {
    record.asked && answers.is_none_or(|ids| ids.contains(&owed))
}

/// The page of what a conversation owes that a refused run was to look through waits for the
/// conversation's next rest.
pub(crate) async fn unread(ctx: &Ctx, id: u64, why: &str) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    let line = format!(
        "thread {} ({}, agent {}): harness could not look through the answers it owes ({why}), and tries again once its next turn ends",
        row.id, row.title, row.agent
    );
    reported(ctx, &row, line).await
}

async fn reported(ctx: &Ctx, row: &ThreadRow, line: String) -> Result<(), Error> {
    if crate::resume::queue_report(ctx, row.manager, row.id, line)? {
        crate::resume::book_report(ctx, row.manager).await;
    }
    Ok(())
}

pub(crate) fn asked_to_answer(ctx: &ExecCtx, unasked: Vec<(u64, Record)>) -> Body {
    let mut calls = Vec::new();
    for (owed, mut record) in unasked {
        calls.push(UnansweredCall {
            owed,
            author: record.envelope.author.clone(),
            name: record.envelope.name.clone(),
            place: record.envelope.place.clone(),
            seq: record.envelope.seq,
        });
        record.asked = true;
        RECORDS.put(ctx, &owed, &record);
    }
    let notice = HarnessNotice::Unanswered { calls };
    Body::Harness { notice }
}

/// Words to say are told whole again, since what the conversation first heard may be summed up by now.
fn told_again(ctx: &ExecCtx, words: Vec<(u64, Record)>) -> Body {
    let items = words.into_iter().map(|(owed, mut record)| {
        record.asked = true;
        RECORDS.put(ctx, &owed, &record);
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

/// Ends one answer that was asked for once more, where its conversation rests still.
pub(crate) async fn ends(ctx: &Ctx, id: u64, owed: u64) -> Result<(), Error> {
    let Some(record) = held(ctx, id, owed)? else {
        return Ok(());
    };
    let row = thread(ctx, id)?;
    let rests_for_good = matches!(rest_of(ctx, &row)?, Rest::Over);
    let answers = crate::light::answering_all(ctx, id)?;
    let never_came = rests_for_good && was_asked(&record, owed, answers.as_deref());
    if !never_came {
        return Ok(());
    }
    over(ctx, [(owed, &record)], Settlement::Unanswered)?;
    if crate::light::is_said_in_its_talk(ctx, &row, &record)? {
        handed_over(ctx, [&record])?;
        crate::talks::ended_silent(ctx, id)?;
        let left = "says so to the person of that encrypted conversation";
        return reported(ctx, &row, lets_it_go(&row, &record, left)).await;
    }
    let left = match record.is_to_say() {
        true => "says nothing there".to_owned(),
        false => leaves_a_notice(ctx, owed, &record).await?,
    };
    reported(ctx, &row, lets_it_go(&row, &record, &left)).await
}

async fn leaves_a_notice(ctx: &Ctx, owed: u64, record: &Record) -> Result<String, Error> {
    let at = crate::timelines::address_of(&record.channel)?;
    let notice = Notice {
        kind: ENDED_UNANSWERED.into(),
        group: record.message_id.clone(),
        subject: "ended its turn without answering".into(),
        link: None,
        status: Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let at = crate::timelines::thread_at(at, record.discussion);
    let message_id = format!("{ENDED_UNANSWERED}-{}-{owed}", record.agent);
    let ended = crate::messages::notice(ctx, &at, message_id, notice)?;
    let sent = messaging_trait::post_as(ctx, record.agent, ended).await;
    Ok(match &sent {
        Ok(_) => "left an ended-unanswered notice there".to_owned(),
        Err(refused) => {
            handed_over(ctx, [record])?;
            could_not_say_so(&crate::calls::refusal(refused))
        }
    })
}

fn held(ctx: &QueryCtx, conversation: u64, owed: u64) -> Result<Option<Record>, Error> {
    let record = RECORDS.get(ctx, &owed)?;
    Ok(record.filter(|record| record.held_by == Some(conversation)))
}

fn could_not_say_so(why: &str) -> String {
    format!("could not leave a notice there ({why})")
}

fn lets_it_go(row: &ThreadRow, record: &Record, left: &str) -> String {
    let undone = match &record.envelope.why {
        HeardWhy::ToSay { conversation, .. } => format!(
            "saying at {} what thread {conversation} wrote for it",
            record.channel
        ),
        _ => format!(
            "answering {}'s message {} at {}",
            record.envelope.name, record.seq, record.channel
        ),
    };
    format!(
        "thread {} ({}, agent {}): its turn ended twice without {undone}; harness {left} and lets it go",
        row.id, row.title, row.agent
    )
}

/// Lets go of an answer that never came where the run that was to say so there was refused.
pub(crate) async fn let_go_untold(ctx: &Ctx, id: u64, owed: u64, why: &str) -> Result<(), Error> {
    let Some(record) = held(ctx, id, owed)? else {
        return Ok(());
    };
    let row = thread(ctx, id)?;
    let line = lets_it_go(&row, &record, &could_not_say_so(why));
    end(ctx, &[(owed, record)], Settlement::Unanswered)?;
    reported(ctx, &row, line).await
}

pub const ENDED_UNANSWERED: &str = "ended-unanswered";
