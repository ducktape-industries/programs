//! The answers each agent owes, as harness records them: a message that gave an agent the turn is
//! held by the conversation that heard it until the agent answers it where it was said, by posting
//! there or marking it answered. A turn that ends with one open and nothing left to move it is asked
//! again once and ended unanswered after; a closing conversation hands its records to the live one.
//! What an agent harness doesn't run owes is held by a conversation it keeps itself, and ends with
//! the last of them.
use ::program::{Ctx, Error, ExecCtx, QueryCtx, code, invalid, unexpected_reply, wrong_state};
pub(crate) use harness_contract::Owed;
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use conversations_contract::{Address, MsgRow};

use identity_contract::AccountNumber;
use scheduler_contract::run_apart;
use serde_json::{Value, json};

use store::{Item, Map, PageRequest, PageResponse, Set};
use subscriptions_contract::Went;

use crate::agents::{harnessed_agent, places_of, running, sender_words, thread};

use crate::conversations::route;
use crate::notice::UnansweredCall;
use crate::posted::Part;
use crate::resting::{Rest, rest_of};
use crate::state::{PLACES, THREADS};
use crate::tools::Write;
use crate::turns::{hears_next, say};
use crate::{Body, Closed, Envelope, HarnessNotice, HeardInput, Op, Place, ThreadRow, Via};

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

impl Record {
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

fn discussion_of(ctx: &QueryCtx, row: &MsgRow) -> Result<(Option<u64>, bool), Error> {
    let threads = match conversations_contract::Resource::of_key(&row.root_key) {
        Some(resource) => crate::agents::takes_threads(ctx, &resource.program)?,
        None => false,
    };
    Ok(discussed(threads, row.thread, row.seq))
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
pub const RECORD_COUNT: Item<u64> = Item::new("record-count");
pub const RECORDS_AT: Set<(AccountNumber, String, u64, u64)> = Set::new("records-at/");
pub const RECORDS_BY: Set<(u64, u64)> = Set::new("records-by/");
pub const RECORDS_UNHEARD: Set<(AccountNumber, u64)> = Set::new("records-unheard/");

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

pub(crate) fn owed_for(ctx: &QueryCtx, agent: AccountNumber, row: &MsgRow) -> Result<bool, Error> {
    if row.notice().is_some() {
        return Ok(false);
    }
    let Some(resource) = conversations_contract::Resource::of_key(&row.root_key) else {
        return Ok(false);
    };
    let sealing = ::conversations_contract::Query::Sealing {
        resources: vec![resource.clone()],
    };
    match crate::place_names::ask(ctx, &sealing)? {
        ::conversations_contract::Reply::Sealing(sealed) if sealed.is_empty() => {}
        ::conversations_contract::Reply::Sealing(_) => return Ok(false),
        other => {
            return Err(::program::unexpected_reply(
                ::conversations_contract::PROGRAM,
                "Sealing",
                &other,
            ));
        }
    }
    let asked = ::conversations_contract::Query::Access { resource };
    match crate::place_names::ask(ctx, &asked)? {
        ::conversations_contract::Reply::Access(access) => Ok(access.is_none_or(|access| {
            let is_open = !matches!(access.posting, ::conversations_contract::Posting::Closed);
            is_open & access.readers.admit(agent)
        })),
        other => Err(::program::unexpected_reply(
            ::conversations_contract::PROGRAM,
            "Access",
            &other,
        )),
    }
}

pub(crate) fn next_id(ctx: &ExecCtx) -> Result<u64, Error> {
    let id = RECORD_COUNT.get(ctx)?.unwrap_or(0) + 1;
    RECORD_COUNT.put(ctx, &id);
    Ok(id)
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
        let at = crate::rooms::address_of(&record.channel)?;
        items.push(Owed {
            id,
            at: crate::rooms::thread_at(at, record.root),
            seq: record.seq,
            message_id: record.message_id,
            author: record.envelope.author,
        });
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
    for (id, record) in held_by(ctx, thread)? {
        let author = record.envelope.author.account();
        let person = match from_a_person(ctx, &record)? {
            true => author,
            false => None,
        };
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

/// Ends answers that never come. Whoever waits is told after it, since what is said there hands a
/// turn back only to who is owed nothing more there.
pub(crate) fn never_came(ctx: &ExecCtx, waiting: &[Waiting]) -> Result<(), Error> {
    for Waiting { id, record, .. } in waiting {
        over(ctx, *id, record, Went::Errored)?;
    }
    Ok(())
}

/// Ends the turns handed over for answers nobody could be told of, which a post there would end.
pub(crate) fn untold(ctx: &ExecCtx, waiting: &[Waiting]) -> Result<(), Error> {
    for Waiting { record, .. } in waiting {
        handoffs_over(ctx, record.agent, &record.root_key, vec![record.discussion])?;
    }
    Ok(())
}

pub(crate) fn hold(
    ctx: &ExecCtx,
    id: u64,
    agent: AccountNumber,
    row: &MsgRow,
    envelope: &Envelope,
    by: u64,
) -> Result<(), Error> {
    let held = Carried {
        envelope: envelope.clone(),
        held_by: Some(by),
        closed: None,
        asked: false,
    };
    carry(ctx, id, agent, row, held)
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
    row: &MsgRow,
    held: Carried,
) -> Result<(), Error> {
    let head = (agent, row.root_key.clone(), row.seq);
    for (_, _, _, before) in RECORDS_AT.scan(ctx, RECORDS_AT.prefix_of(&head))? {
        if let Some(record) = RECORDS.get(ctx, &before)? {
            over(ctx, before, &record, Went::Withdrawn)?;
        }
    }
    let (discussion, in_room) = discussion_of(ctx, row)?;
    let record = Record {
        agent,
        root_key: row.root_key.clone(),
        channel: crate::rooms::room(row),
        root: row.thread,
        seq: row.seq,
        discussion,
        in_room,
        message_id: row.message_id.clone(),
        envelope: held.envelope,
        held_by: held.held_by,
        closed: held.closed,
        asked: held.asked,
    };
    keep(ctx, id, &record);
    announce(ctx, id, &record, Went::Asked)
}

fn who_waits(ctx: &QueryCtx, record: &Record) -> Result<&'static str, Error> {
    let Some(author) = record.envelope.author.account() else {
        return Ok("others");
    };
    let of_another_network = author & identity_contract::FOREIGN != 0;
    Ok(match of_another_network {
        true => "linked",
        false if crate::posted::is_person(ctx, author)? => "people",
        false => "others",
    })
}

fn announce(ctx: &ExecCtx, id: u64, record: &Record, went: Went) -> Result<(), Error> {
    let Some(subscriptions) = subscriptions_contract::seated(ctx.env()) else {
        return Ok(());
    };
    let who = who_waits(ctx, record)?;
    let (agent, number) = (record.agent.to_string(), id.to_string());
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
    let announce = subscriptions_contract::Op::Announce(announced);
    run_apart(ctx, subscriptions, abi::encode(&announce));
    Ok(())
}

fn over(ctx: &ExecCtx, id: u64, record: &Record, went: Went) -> Result<(), Error> {
    let_go(ctx, id, record);
    announce(ctx, id, record, went)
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
) -> Result<bool, Error> {
    let mut closed = Vec::new();
    for (id, record) in owed_at(ctx, agent, root_key)? {
        if record.answered_at(root_key, thread, seq) {
            over(ctx, id, &record, Went::Ended)?;
            closed.push(record.discussion);
        }
    }
    let closed_one = !closed.is_empty();
    handoffs_over(ctx, agent, root_key, closed)?;
    Ok(closed_one)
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
    let there = open.filter(|(_, record)| record.discussion == *discussion);
    Ok(there
        .filter_map(|(_, record)| record.envelope.author.account())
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

fn handoffs_over(
    ctx: &ExecCtx,
    agent: AccountNumber,
    root_key: &str,
    answered: Vec<Option<u64>>,
) -> Result<bool, Error> {
    let mut ended_one = false;
    let still_owed = owed_at(ctx, agent, root_key)?;
    for discussion in answered {
        let owes_there = still_owed
            .iter()
            .any(|(_, record)| record.discussion == discussion);
        if !owes_there {
            let part = (root_key.to_owned(), discussion);
            ended_one |= crate::posted::over(ctx, &part, agent)?;
        }
    }
    Ok(ended_one)
}

pub(crate) fn marked(
    ctx: &ExecCtx,
    agent: AccountNumber,
    at: &Address,
    seq: u64,
) -> Result<(), Error> {
    let (root_key, thread) = (at.root_key(), at.thread());
    let closed_one = answered(ctx, agent, &root_key, thread, seq)?;
    let its_own_discussion = thread.or(Some(seq));
    let ended_one = handoffs_over(ctx, agent, &root_key, vec![thread, its_own_discussion])?;
    match closed_one | ended_one {
        true => Ok(()),
        false => Err(owes_nothing(ctx, agent, at, seq)?),
    }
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
        let its_place = Address::of_root_key(&record.root_key);
        if let Some(place) = its_place.filter(|place| place.resource == at.resource) {
            let stands_at = crate::rooms::thread_at(place, record.root);
            owed.push(format!("seq {} at {}", record.seq, spelled(&stands_at)));
        }
    }
    let instead = match owed.is_empty() {
        true => "you owe none in that conversation at all".to_owned(),
        false => format!("what you owe in that conversation is {}", owed.join(", ")),
    };
    Ok(wrong_state(format!(
        "nothing was marked: you owe no answer at {} up to seq {seq}, and {instead} (harness Owed lists every answer you owe, each as Answered takes it)",
        spelled(at)
    )))
}

fn spelled(at: &Address) -> String {
    serde_json::to_string(at).unwrap_or_default()
}

pub(crate) enum Answering {
    Hands { owed: Vec<u64>, to: u64 },
    Says { closes: Vec<u64>, leaves: Vec<u64> },
}

pub(crate) fn answering(
    ctx: &QueryCtx,
    agent: AccountNumber,
    owed: Option<Vec<u64>>,
    writes: &[Write],
) -> Result<Answering, Error> {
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
    let Some(said) = crate::buried::said_first(ctx, writes)? else {
        return Ok(Answering::Says {
            closes: Vec::new(),
            leaves: owed,
        });
    };
    let mut said_at = crate::buried::carried_on(ctx, agent, &said.at, &said.blocks, None)?;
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
        if is_its_own && said_at.iter().any(answers_there) {
            closes.push(id);
            continue;
        }
        let its_place = crate::rooms::address_of(&record.channel)?;
        // words in another conversation are for whoever reads that one, so they go there and answer nobody here
        if is_its_own && its_place.resource != said.at.resource {
            leaves.push(id);
            continue;
        }
        misplaced.push(id);
        let its_thread = crate::rooms::thread_at(its_place, record.discussion);
        if is_its_own && crate::buried::is_buried(ctx, agent, &its_thread, None)? {
            let link = crate::buried::instead(ctx, agent, &its_thread)?;
            instead.push(format!(". For owed {id}: {link}"));
        } else if let Some(root) = record.discussion.filter(|_| is_its_own) {
            instead.push(format!(". Owed {id} is answered with reply_to {root}"));
        }
    }
    match misplaced.is_empty() {
        true => Ok(Answering::Says { closes, leaves }),
        false => Err(invalid(format!(
            "nothing was sent: a post at {} does not answer owed {misplaced:?}. An answer goes in its message's thread, and words that answer nobody go without owed{}",
            said.at.root_key(),
            instead.concat()
        ))),
    }
}

pub(crate) fn mark(ctx: &ExecCtx, agent: AccountNumber, owed: &[u64]) -> Result<(), Error> {
    for &id in owed {
        let Some(record) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        if record.agent == agent {
            over(ctx, id, &record, Went::Ended)?;
            handoffs_over(ctx, agent, &record.root_key, vec![record.discussion])?;
        }
    }
    Ok(())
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

fn its_agent_still_reads_it(ctx: &QueryCtx, record: &Record) -> Result<bool, Error> {
    let asked = conversations_contract::Query::MessageById {
        message_id: record.message_id.clone(),
    };
    match crate::reading::said_for(ctx, record.agent, &asked) {
        Ok(conversations_contract::Reply::Message(row)) => Ok(row.is_some_and(|row| !row.deleted)),
        Ok(other) => Err(unexpected_reply(
            conversations_contract::PROGRAM,
            "MessageById",
            &other,
        )),
        Err(refused) if refused.code == code::UNAUTHORIZED => Ok(false),
        Err(failed) => Err(failed),
    }
}

fn over_unanswered(ctx: &ExecCtx, id: u64, record: &Record) -> Result<(), Error> {
    over(ctx, id, record, Went::Withdrawn)?;
    handoffs_over(ctx, record.agent, &record.root_key, vec![record.discussion])?;
    Ok(())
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
    row: &MsgRow,
) -> Result<(), Error> {
    let (discussion, _) = discussion_of(ctx, row)?;
    handoffs_over(ctx, agent, &row.root_key, vec![discussion])?;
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
    for (id, record) in held_by(ctx, closed.id)? {
        over_unanswered(ctx, id, &record)?;
    }
    Ok(())
}

pub(crate) fn moved(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&from))? {
        let Some(mut record) = RECORDS.get(ctx, &id)? else {
            RECORDS_BY.remove(ctx, &(from, id));
            continue;
        };
        let_go(ctx, id, &record);
        record.held_by = Some(to);
        keep(ctx, id, &record);
    }
    Ok(())
}

pub(crate) fn to_work(ctx: &ExecCtx, from: u64, to: u64, place: &Place) -> Result<(), Error> {
    let (root_key, root) = (place.address().root_key(), place.root());
    for (_, id) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&from))? {
        let Some(mut record) = RECORDS.get(ctx, &id)? else {
            continue;
        };
        let in_its_thread = root.is_none_or(|root| record.discussion == Some(root));
        if record.root_key == root_key && in_its_thread {
            let_go(ctx, id, &record);
            record.held_by = Some(to);
            keep(ctx, id, &record);
        }
    }
    Ok(())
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
        if record.agent == agent {
            let_go(ctx, id, &record);
            record.held_by = Some(to);
            keep(ctx, id, &record);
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

pub(crate) fn deliver(ctx: &ExecCtx, agent: AccountNumber) -> Result<(), Error> {
    let unheard = RECORDS_UNHEARD.scan(ctx, RECORDS_UNHEARD.prefix_of(&agent))?;
    if unheard.is_empty() {
        return Ok(());
    }
    let Some(runs) = running(ctx, agent)? else {
        return Ok(());
    };
    let mut reached: BTreeMap<u64, Vec<(u64, Record)>> = BTreeMap::new();
    for (_, id) in unheard {
        let Some(record) = RECORDS.get(ctx, &id)? else {
            RECORDS_UNHEARD.remove(ctx, &(agent, id));
            continue;
        };
        if !its_agent_still_reads_it(ctx, &record)? {
            over_unanswered(ctx, id, &record)?;
            continue;
        }
        let places = places_of(&record.channel, record.root)?;
        let place = Place::at(&record.channel, None)?.key();
        let (row, at, _) = route(ctx, &runs, &places, place)?;
        THREADS.put(ctx, &row.id, &row);
        PLACES.put(ctx, &(agent, at), &row.id);
        reached.entry(row.id).or_default().push((id, record));
    }
    for (conversation, items) in reached {
        let mut row = thread(ctx, conversation)?;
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
        say(ctx, &mut row, Body::Heard { items: told })?;
        THREADS.put(ctx, &conversation, &row);
        crate::resume::heard(ctx, conversation)?;
        for (id, mut record) in items {
            let_go(ctx, id, &record);
            record.held_by = Some(conversation);
            record.closed = None;
            record.asked = false;
            keep(ctx, id, &record);
        }
        let resume = Op::Resume {
            thread: conversation,
        };
        ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    }
    Ok(())
}

fn from_a_person(ctx: &QueryCtx, record: &Record) -> Result<bool, Error> {
    match record.envelope.author.account() {
        Some(author) => crate::posted::is_person(ctx, author),
        None => Ok(false),
    }
}

pub(crate) async fn rested(ctx: &Ctx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    let over = match rest_of(ctx, &row)? {
        Rest::WorkGoesOn => return Ok(()),
        Rest::OnlyBooked => false,
        Rest::Over => true,
    };
    let answers = crate::light::answering(ctx, id)?;
    let mut unasked = Vec::new();
    let mut ended = Vec::new();
    for (_, owed) in RECORDS_BY.scan(ctx, RECORDS_BY.prefix_of(&id))? {
        let Some(record) = RECORDS.get(ctx, &owed)? else {
            RECORDS_BY.remove(ctx, &(id, owed));
            continue;
        };
        if !its_agent_still_reads_it(ctx, &record)? {
            over_unanswered(ctx, owed, &record)?;
            continue;
        }
        let just_asked = answers.as_ref().is_none_or(|ids| ids.contains(&owed));
        match record.asked && just_asked {
            true if over => ended.push((owed, record)),
            false if over || from_a_person(ctx, &record)? => unasked.push((owed, record)),
            _ => {}
        }
    }
    for (owed, record) in ended {
        end_unanswered(ctx, &row, owed, &record).await?;
    }
    if unasked.is_empty() {
        return Ok(());
    }
    let asks = match answers {
        Some(answers) => crate::light::put_again(ctx, &answers, unasked),
        None => asked_to_answer(ctx, unasked),
    };
    let mut row = thread(ctx, id)?;
    hears_next(ctx, &mut row, asks)
}

fn asked_to_answer(ctx: &ExecCtx, unasked: Vec<(u64, Record)>) -> Body {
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

async fn end_unanswered(
    ctx: &Ctx,
    row: &ThreadRow,
    owed: u64,
    record: &Record,
) -> Result<(), Error> {
    over(ctx, owed, record, Went::Errored)?;
    let at = crate::rooms::address_of(&record.channel)?;
    let notice = conversations_contract::Notice {
        kind: ENDED_UNANSWERED.into(),
        group: record.message_id.clone(),
        subject: "ended its turn without answering".into(),
        link: None,
        status: conversations_contract::message::Status::Note,
        detail: String::new(),
        concerns: Vec::new(),
    };
    let ended = conversations_contract::Op::Notify {
        at: crate::rooms::thread_at(at, record.discussion),
        message_id: format!("{ENDED_UNANSWERED}-{}-{owed}", record.agent),
        notice,
        by: None,
        text: None,
    };
    let payload = abi::encode(&ended);
    let sent = ctx
        .carry_raw_as(record.agent, ::conversations_contract::PROGRAM, payload)
        .await;
    let left = match &sent {
        Ok(_) => "left an ended-unanswered notice there".to_owned(),
        Err(refused) => {
            handoffs_over(ctx, record.agent, &record.root_key, vec![record.discussion])?;
            format!(
                "could not leave a notice there ({})",
                crate::calls::refusal(refused)
            )
        }
    };
    let line = format!(
        "thread {} ({}, agent {}): its turn ended twice without answering {}'s message {} at {}; harness {left} and lets it go",
        row.id, row.title, row.agent, record.envelope.name, record.seq, record.channel
    );
    if crate::resume::queue_report(ctx, row.manager, row.id, line)? {
        crate::resume::book_report(ctx, row.manager).await;
    }
    Ok(())
}

pub const ENDED_UNANSWERED: &str = "ended-unanswered";
