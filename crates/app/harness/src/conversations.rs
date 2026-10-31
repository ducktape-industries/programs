//! An agent's conversations: a canonical thread, threads anyone binds to a place (`OpenThread`),
//! and branches of the canonical one that a new chat thread opens. The agent or its manager renews
//! the canonical one, its manager forks it, and it closes once idle and no longer current.
use ::program::{
    Error, ExecCtx, Principal, QueryCtx, Range, already_exists, not_found, unauthorized,
    unexpected_reply, wrong_state,
};
use abi::role::identity::AccountNumber;
use forge_review_chat::{Query as MirrorQuery, Reply as MirrorReply};
use store::PageRequest;

use crate::agents::{Agent, agent_named, managed, thread};
use crate::state::{
    ALSO, BOUND, BY_AGENT, Binding, CONVERSATIONS, COUNT, CURRENT, Conversations, FRAMES, HEIRS,
    OPENERS, PLACES, TALLIES, THREADS, TOPICS, VACATED, WITHHELD, newest_first,
};
use crate::state::{ANSWERED, LANES};
use crate::{Asking, Body, Context, Frame, Place, Said, Tally, ThreadRow};

pub(crate) fn current(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<ThreadRow>, Error> {
    let Some(id) = CURRENT.get(ctx, &agent)? else {
        return adopted(ctx, agent);
    };
    let row = thread(ctx, id)?;
    Ok((!row.closed).then_some(row))
}

pub(crate) fn binding(ctx: &QueryCtx, row: &ThreadRow) -> Result<Option<Place>, Error> {
    let bound = BOUND.get(ctx, &(row.agent, row.place.clone()))?;
    Ok(bound
        .filter(|bound| bound.thread == row.id)
        .map(|bound| bound.place))
}

fn adopted(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<ThreadRow>, Error> {
    let mut newest: Option<ThreadRow> = None;
    for (_, key) in BY_AGENT.scan(ctx, BY_AGENT.prefix_of(&agent))? {
        let row = thread(ctx, u64::MAX - key)?;
        let canonical = binding(ctx, &row)?.is_none();
        let open_and_idle = !row.closed && row.asking == Asking::Idle;
        let later = newest
            .as_ref()
            .is_none_or(|newest| row.last_height > newest.last_height);
        let harness_runs_it = !crate::external::is_external(ctx, row.id);
        let adoptable = canonical && open_and_idle && later && harness_runs_it;
        if adoptable {
            newest = Some(row);
        }
    }
    Ok(newest)
}

pub(crate) fn conversation(ctx: &ExecCtx, agent: &Agent, place: &str) -> Result<ThreadRow, Error> {
    match current(ctx, agent.number)? {
        Some(row) => {
            CURRENT.put(ctx, &agent.number, &row.id);
            Ok(row)
        }
        None => open(ctx, agent, place.to_owned(), &Opening::Fresh),
    }
}

pub(crate) fn route(
    ctx: &ExecCtx,
    agent: &Agent,
    places: &[String],
    place: String,
    branch_at: Option<Place>,
) -> Result<(ThreadRow, String), Error> {
    if crate::agents::keeps_one(ctx, &agent.path) {
        let row = conversation(ctx, agent, &place)?;
        return Ok((row, place));
    }
    if let Some(found) = bound_at(ctx, agent.number, places)? {
        return Ok(found);
    }
    if let Some(found) = opener(ctx, agent.number, places)? {
        return Ok(found);
    }
    if let Some((row, _)) = bound_at(ctx, agent.number, &mirrored(ctx, &place)?)? {
        return Ok((row, place));
    }
    let branched = match branch_at {
        Some(at) => branch(ctx, agent, at)?,
        None => None,
    };
    if let Some(found) = branched {
        return Ok(found);
    }
    let row = conversation(ctx, agent, &place)?;
    Ok((row, place))
}

fn branch(
    ctx: &ExecCtx,
    agent: &Agent,
    place: Place,
) -> Result<Option<(ThreadRow, String)>, Error> {
    if !crate::agents::opens_branches(ctx, &agent.path) {
        return Ok(None);
    }
    let Some(main) = current(ctx, agent.number)? else {
        return Ok(None);
    };
    let key = place.key();
    let opening = Opening::Branch {
        from: main.id,
        place: place.clone(),
    };
    let mut row = open(ctx, agent, key.clone(), &opening)?;
    let from_summary = main.summary.map_or(1, |_| main.base);
    copied(ctx, &main, &mut row, from_summary)?;
    crate::routes::inherited(ctx, main.id, row.id)?;
    crate::branches::begun(ctx, &mut row, main.id, &place)?;
    TALLIES.put(ctx, &row.id, &Tally::default());
    crate::branches::opened(ctx, row.id, main.id);
    THREADS.put(ctx, &row.id, &row);
    Ok(Some((row, key)))
}

pub(crate) fn review_requested(
    ctx: &ExecCtx,
    agent: &Agent,
    row: &chat::MsgRow,
) -> Result<Option<(ThreadRow, String)>, Error> {
    if crate::agents::keeps_one(ctx, &agent.path) {
        return Ok(None);
    }
    let Some((repo, n)) = forge::change_of_room(&row.channel_id) else {
        return Ok(None);
    };
    let Some(notice) = row.notice() else {
        return Ok(None);
    };
    let requested = chat::namespace::is_of(&row.message_id, forge::PROGRAM)
        && notice.kind == forge::NOTICE
        && notice.concerns.contains(&agent.number)
        && (notice.group == format!("opened {repo} {n}")
            || notice.group == format!("requested {repo} {n}"));
    if !requested {
        return Ok(None);
    }
    let asked = forge::Query::Change {
        repo: repo.to_owned(),
        n,
        page: PageRequest::default(),
    };
    let change = match ctx.query(forge::PROGRAM, &asked)? {
        forge::Reply::Change { change, .. } => change,
        other => return Err(unexpected_reply(forge::PROGRAM, "Change", &other)),
    };
    if !change.reviewers.contains(&Principal::Account(agent.number)) {
        return Ok(None);
    }
    let place = Place::Channel {
        channel: row.channel_id.clone(),
    };
    let key = place.key();
    if let Some(found) = bound_at(ctx, agent.number, std::slice::from_ref(&key))? {
        return Ok(Some(found));
    }
    let row = open(ctx, agent, key.clone(), &Opening::Bound(place))?;
    Ok(Some((row, key)))
}

pub(crate) fn opened_change(ctx: &ExecCtx, agent: AccountNumber, thread: u64, repo: &str, n: u64) {
    let room = Place::Channel {
        channel: forge::room_of(repo, n),
    };
    OPENERS.put(ctx, &(agent, room.key()), &thread);
}

fn opener(
    ctx: &QueryCtx,
    agent: AccountNumber,
    places: &[String],
) -> Result<Option<(ThreadRow, String)>, Error> {
    for key in places {
        let Some(id) = OPENERS.get(ctx, &(agent, key.clone()))? else {
            continue;
        };
        if let Some(row) = reaching(ctx, id)? {
            return Ok(Some((row, key.clone())));
        }
    }
    Ok(None)
}

fn mirrored(ctx: &QueryCtx, place: &str) -> Result<Vec<String>, Error> {
    let room = place
        .strip_prefix(chat::PROGRAM)
        .and_then(|rest| rest.strip_prefix('/'))
        .and_then(forge::change_of_room);
    let Some((repo, n)) = room else {
        return Ok(Vec::new());
    };
    let asked = MirrorQuery::Room {
        repo: repo.to_owned(),
        n,
    };
    let into = match ctx.query(forge_review_chat::PROGRAM, &asked) {
        Ok(MirrorReply::Room(into)) => into,
        Ok(_) | Err(_) => None,
    };
    Ok(into
        .map(|channel| Place::Channel { channel }.key())
        .into_iter()
        .collect())
}

pub(crate) fn bound_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    places: &[String],
) -> Result<Option<(ThreadRow, String)>, Error> {
    for key in places {
        let Some(bound) = BOUND.get(ctx, &(agent, key.clone()))? else {
            continue;
        };
        let row = thread(ctx, bound.thread)?;
        if !row.closed {
            return Ok(Some((row, key.clone())));
        }
    }
    Ok(None)
}

pub(crate) enum Opening {
    Fresh,
    Fork { from: u64 },
    Bound(Place),
    Branch { from: u64, place: Place },
    External,
}

pub(crate) fn open(
    ctx: &ExecCtx,
    agent: &Agent,
    place: String,
    opening: &Opening,
) -> Result<ThreadRow, Error> {
    let id = COUNT.get(ctx)?.unwrap_or(0) + 1;
    crate::state::INHERITED_THROUGH.put(ctx, &id, &0);
    let title = match opening {
        Opening::Fresh => format!("conversation {id}"),
        Opening::Fork { from } => format!("conversation {id}, forked from conversation {from}"),
        Opening::Bound(bound) => format!("conversation {id}, bound to {}", bound.words()),
        Opening::Branch { from, place } => format!(
            "conversation {id}, a branch of conversation {from}, bound to {}",
            place.words()
        ),
        Opening::External => format!("conversation {id}, kept outside harness by its agent"),
    };
    let row = ThreadRow {
        id,
        agent: agent.number,
        manager: agent.manager,
        place,
        title,
        opened: ctx.env().height,
        closed: false,
        frames: 0,
        last_input: 0,
        seen: 0,
        last_stop: None,
        asking: Asking::Idle,
        open_calls: 0,
        held: 0,
        sealed: 0,
        base: 1,
        tail_from: 1,
        summary: None,
        context: Context::Measured(0),
        compact_before: None,
        last_height: 0,
        last_time: 0,
    };
    COUNT.put(ctx, &id);
    let harness_runs_it = !matches!(opening, Opening::External);
    if harness_runs_it {
        crate::kept::opened(ctx, agent, id)?;
    }
    BY_AGENT.insert(ctx, &(agent.number, newest_first(id)));
    crate::sessions::opened(ctx, agent.number, id);
    let predecessor = match opening {
        Opening::Fresh | Opening::Fork { .. } => {
            let replaced = CURRENT.get(ctx, &agent.number)?;
            CURRENT.put(ctx, &agent.number, &id);
            replaced
        }
        Opening::Bound(bound) | Opening::Branch { place: bound, .. } => {
            let binding = Binding {
                thread: id,
                place: bound.clone(),
            };
            let key = (agent.number, bound.key());
            BOUND.put(ctx, &key, &binding);
            let vacated = VACATED.get(ctx, &key)?;
            VACATED.remove(ctx, &key);
            vacated
        }
        Opening::External => None,
    };
    if let Some(from) = predecessor {
        took_over(ctx, from, id)?;
    }
    Ok(row)
}

fn took_over(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    HEIRS.put(ctx, &from, &to);
    crate::waits::carried(ctx, from, to)
}

pub(crate) fn heir(ctx: &QueryCtx, id: u64) -> Result<Option<ThreadRow>, Error> {
    let mut from = id;
    while let Some(next) = HEIRS.get(ctx, &from)? {
        let row = thread(ctx, next)?;
        if !row.closed {
            return Ok(Some(row));
        }
        from = next;
    }
    Ok(None)
}

pub(crate) fn reaching(ctx: &QueryCtx, id: u64) -> Result<Option<ThreadRow>, Error> {
    match THREADS.get(ctx, &id)? {
        Some(row) if !row.closed => Ok(Some(row)),
        Some(_) => heir(ctx, id),
        None => Ok(None),
    }
}

pub(crate) fn carry_to_heir(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let Some(taken_by) = heir(ctx, id)? else {
        return Ok(());
    };
    crate::waits::carried(ctx, id, taken_by.id)
}

pub(crate) fn retire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let mut row = thread(ctx, id)?;
    if binding(ctx, &row)?.is_some() {
        return Ok(());
    }
    let superseded = CURRENT.get(ctx, &row.agent)? != Some(id);
    let idle = row.asking == Asking::Idle && row.open_calls == 0;
    if superseded && idle && !row.closed {
        row.closed = true;
        crate::sessions::closed(ctx, &row);
        crate::routes::released(ctx, row.id)?;
        crate::unanswered::closing(ctx, id)?;
        crate::turns::let_go(ctx, &mut row)?;
        THREADS.put(ctx, &id, &row);
    }
    Ok(())
}

pub(crate) fn claim(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let agent = agent_named(ctx, number)?;
    let by = ctx.sender_account()?;
    if by != agent.manager {
        return Err(unauthorized(format!(
            "only agent {number}'s manager, account {}, claims who starts its conversations",
            agent.manager
        )));
    }
    if CONVERSATIONS.has(ctx, &number) {
        return Ok(());
    }
    let row = Conversations {
        manager: by,
        rev: 0,
    };
    CONVERSATIONS.put(ctx, &number, &row);
    Ok(())
}

pub(crate) fn new_thread(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let agent = managed(ctx, number)?;
    if !crate::gate::sent_by_agent(ctx, number) {
        crate::gate::stewarded(ctx, number, agent.manager)?;
    }
    let previous = current(ctx, number)?;
    if previous.is_some() {
        single(ctx, &agent, "second conversation")?;
    }
    let row = open(ctx, &agent, String::new(), &Opening::Fresh)?;
    THREADS.put(ctx, &row.id, &row);
    if let Some(previous) = previous {
        retire(ctx, previous.id)?;
    }
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

pub(crate) fn fork_thread(ctx: &ExecCtx, number: AccountNumber) -> Result<(), Error> {
    let agent = managed(ctx, number)?;
    crate::gate::stewarded(ctx, number, agent.manager)?;
    single(ctx, &agent, "fork")?;
    let Some(from) = current(ctx, number)? else {
        return Err(not_found(format!(
            "agent {number} has no conversation to fork: open a conversation before forking it"
        )));
    };
    let opening = Opening::Fork { from: from.id };
    let mut row = open(ctx, &agent, from.place.clone(), &opening)?;
    copied(ctx, &from, &mut row, 1)?;
    crate::tallies::kept(ctx, row.id)?;
    THREADS.put(ctx, &row.id, &row);
    crate::unanswered::moved(ctx, from.id, row.id)?;
    retire(ctx, from.id)?;
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

pub(crate) fn open_thread(ctx: &ExecCtx, number: AccountNumber, place: Place) -> Result<(), Error> {
    let agent = agent_named(ctx, number)?;
    single(ctx, &agent, "conversation bound to a place")?;
    located(ctx, &agent, &place)?;
    let key = place.key();
    if let Some(bound) = BOUND.get(ctx, &(number, key.clone()))? {
        return Err(already_exists(format!(
            "agent {number} already has conversation {} open in {}; close it first",
            bound.thread,
            place.words()
        )));
    }
    let row = open(ctx, &agent, key.clone(), &Opening::Bound(place))?;
    THREADS.put(ctx, &row.id, &row);
    PLACES.put(ctx, &(number, key), &row.id);
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

pub(crate) fn rebound(ctx: &ExecCtx, old: &ThreadRow, place: Place) -> Result<ThreadRow, Error> {
    let agent = agent_named(ctx, old.agent)?;
    let key = (old.agent, place.key());
    BOUND.remove(ctx, &key);
    VACATED.put(ctx, &key, &old.id);
    let row = open(ctx, &agent, place.key(), &Opening::Bound(place))?;
    THREADS.put(ctx, &row.id, &row);
    PLACES.put(ctx, &key, &row.id);
    for ((_, at), place) in ALSO.scan(ctx, ALSO.prefix_of(&old.id))? {
        ALSO.remove(ctx, &(old.id, at.clone()));
        ALSO.put(ctx, &(row.id, at.clone()), &place);
        let at = (old.agent, at);
        let binding = Binding {
            thread: row.id,
            place,
        };
        BOUND.put(ctx, &at, &binding);
        PLACES.put(ctx, &at, &row.id);
    }
    crate::unanswered::moved(ctx, old.id, row.id)?;
    Ok(row)
}

pub(crate) fn renewed(ctx: &ExecCtx, old: &ThreadRow) -> Result<ThreadRow, Error> {
    let now = current(ctx, old.agent)?.map(|row| row.id);
    if now != Some(old.id) {
        return Err(wrong_state(format!(
            "conversation {} is bound to no place and is not its agent's current conversation: only a current or a bound conversation renews",
            old.id
        )));
    }
    let agent = agent_named(ctx, old.agent)?;
    let row = open(ctx, &agent, old.place.clone(), &Opening::Fresh)?;
    THREADS.put(ctx, &row.id, &row);
    crate::unanswered::moved(ctx, old.id, row.id)?;
    Ok(row)
}

pub(crate) fn bind(ctx: &ExecCtx, id: u64, place: Place) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    if row.closed {
        return Err(wrong_state(format!(
            "conversation {id} is closed: OpenThread opens a conversation in {}",
            place.words()
        )));
    }
    if binding(ctx, &row)?.is_none() {
        return Err(wrong_state(format!(
            "conversation {id} is bound to no place: a canonical conversation hears every place \
             no other conversation is bound to already"
        )));
    }
    if !crate::gate::sent_by_agent(ctx, row.agent) {
        crate::gate::stewarded(ctx, row.agent, row.manager)?;
    }
    let agent = agent_named(ctx, row.agent)?;
    single(ctx, &agent, "binding to a place")?;
    located(ctx, &agent, &place)?;
    let key = (row.agent, place.key());
    if let Some(bound) = BOUND.get(ctx, &key)? {
        return Err(already_exists(format!(
            "agent {} already has conversation {} open in {}; close it first",
            row.agent,
            bound.thread,
            place.words()
        )));
    }
    ALSO.put(ctx, &(id, key.1.clone()), &place);
    if crate::branches::canonical_of(ctx, id)?.is_some() {
        let mut row = row;
        crate::branches::also_bound(ctx, &mut row, &place)?;
        THREADS.put(ctx, &id, &row);
    }
    let binding = Binding { thread: id, place };
    BOUND.put(ctx, &key, &binding);
    PLACES.put(ctx, &key, &id);
    if let Some(from) = VACATED.get(ctx, &key)? {
        VACATED.remove(ctx, &key);
        took_over(ctx, from, id)?;
    }
    Ok(())
}

pub(crate) fn also(ctx: &QueryCtx, id: u64) -> Result<Vec<Place>, Error> {
    let places = ALSO.scan(ctx, ALSO.prefix_of(&id))?;
    Ok(places.into_iter().map(|(_, place)| place).collect())
}

pub(crate) fn vacate(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let mut places: Vec<Place> = binding(ctx, row)?.into_iter().collect();
    for ((_, at), place) in ALSO.scan(ctx, ALSO.prefix_of(&row.id))? {
        ALSO.remove(ctx, &(row.id, at));
        places.push(place);
    }
    for place in places {
        let key = (row.agent, place.key());
        BOUND.remove(ctx, &key);
        VACATED.put(ctx, &key, &row.id);
    }
    Ok(())
}

pub(crate) fn in_place(
    ctx: &QueryCtx,
    row: &ThreadRow,
    writes: &[crate::tools::Write],
) -> Result<(), Error> {
    let mut places: Vec<Place> = binding(ctx, row)?.into_iter().collect();
    places.extend(also(ctx, row.id)?);
    let mut also: Option<Vec<String>> = None;
    for write in writes {
        let Some((channel, thread, posting)) = written_in(ctx, write) else {
            continue;
        };
        if posting {
            held_elsewhere(ctx, row, &channel, thread)?;
        }
        if places.is_empty() || places.iter().any(|place| place.channel() == channel) {
            continue;
        }
        let room = Place::Channel {
            channel: channel.clone(),
        };
        let opened = match OPENERS.get(ctx, &(row.agent, room.key()))? {
            Some(id) => reaching(ctx, id)?.is_some_and(|found| found.id == row.id),
            None => false,
        };
        if opened {
            continue;
        }
        if posting {
            if also.is_none() {
                also = Some(posts_also_in(ctx, row.agent)?);
            }
            if also.as_ref().is_some_and(|rooms| rooms.contains(&channel)) {
                continue;
            }
        }
        let own: Vec<&Place> = places.iter().collect();
        return Err(wrong_state(format!(
            "conversation {} is bound to {}: it posts, listens and waits there alone, not in chat channel {channel}, and besides posts only in the channels its agent's also_posts_in names; the agent's canonical conversation speaks wherever no other conversation is bound",
            row.id,
            crate::agents::listed(&own)
        )));
    }
    Ok(())
}

fn held_elsewhere(
    ctx: &QueryCtx,
    row: &ThreadRow,
    channel: &str,
    thread: Option<u64>,
) -> Result<(), Error> {
    let whole = Place::Channel {
        channel: channel.to_owned(),
    };
    let mut places = vec![whole];
    if let Some(seq) = thread {
        let within = Place::Thread {
            channel: channel.to_owned(),
            root: root_of(ctx, row.agent, channel, seq),
        };
        places.insert(0, within);
    }
    let keys: Vec<String> = places.iter().map(Place::key).collect();
    let Some((bound, key)) = bound_at(ctx, row.agent, &keys)? else {
        return Ok(());
    };
    if bound.id == row.id {
        return Ok(());
    }
    let single = match crate::agents::running(ctx, row.agent)? {
        Some(found) => crate::agents::keeps_one(ctx, &found.path),
        None => false,
    };
    if single {
        return Ok(());
    }
    let place = places
        .iter()
        .find(|place| place.key() == key)
        .map_or(key, Place::words);
    Err(wrong_state(format!(
        "{place} is bound to conversation {} of agent {}: post there from that conversation, not from conversation {}",
        bound.id, row.agent, row.id
    )))
}

fn root_of(ctx: &QueryCtx, agent: AccountNumber, channel: &str, seq: u64) -> u64 {
    let asked = chat::Query::Thread {
        channel_id: channel.to_owned(),
        root_seq: seq,
        viewer: vec![Principal::Account(agent)],
        page: PageRequest::first(1),
    };
    let opened = match crate::reading::chat_for(ctx, agent, &asked) {
        Ok(chat::Reply::Thread { root, .. }) => root,
        _ => None,
    };
    opened.and_then(|row| row.thread).unwrap_or(seq)
}

fn posts_also_in(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<String>, Error> {
    Ok(match crate::agents::running(ctx, agent)? {
        Some(found) => crate::agents::also_posts_in(ctx, &found.path),
        None => Vec::new(),
    })
}

fn written_in(ctx: &QueryCtx, write: &crate::tools::Write) -> Option<(String, Option<u64>, bool)> {
    if write.target == chat::PROGRAM {
        return chat_channel(&write.payload);
    }
    if write.target != ctx.env().program {
        return None;
    }
    match abi::decode(&write.payload).ok()? {
        crate::Op::Wait {
            event: crate::WaitFor::Message { channel, .. },
            ..
        } => Some((channel, None, false)),
        crate::Op::Book {
            target, payload, ..
        } if target == chat::PROGRAM => chat_channel(&payload),
        _ => None,
    }
}

fn chat_channel(payload: &[u8]) -> Option<(String, Option<u64>, bool)> {
    let op: chat::Op = abi::decode(payload).ok()?;
    match op {
        chat::Op::PostMessage {
            channel_id, thread, ..
        }
        | chat::Op::Post {
            channel_id, thread, ..
        }
        | chat::Op::PostSealed {
            channel_id, thread, ..
        } => Some((channel_id, thread, true)),
        chat::Op::PostAlsoInChannel {
            channel_id, thread, ..
        }
        | chat::Op::PostSealedAlsoInChannel {
            channel_id, thread, ..
        } => Some((channel_id, Some(thread), true)),
        chat::Op::EditMessage {
            channel_id, seq, ..
        }
        | chat::Op::DeleteMessage { channel_id, seq } => Some((channel_id, Some(seq), true)),
        chat::Op::AddReaction { channel_id, .. }
        | chat::Op::RemoveReaction { channel_id, .. }
        | chat::Op::Notify { channel_id, .. }
        | chat::Op::NotifyWith { channel_id, .. }
        | chat::Op::Listen { channel_id, .. }
        | chat::Op::SetNotices { channel_id, .. }
        | chat::Op::ChooseForMany { channel_id, .. }
        | chat::Op::Watch { channel_id, .. } => Some((channel_id, None, false)),
        _ => None,
    }
}

fn single(ctx: &QueryCtx, agent: &Agent, what: &str) -> Result<(), Error> {
    if !crate::agents::keeps_one(ctx, &agent.path) {
        return Ok(());
    }
    let renews = match current(ctx, agent.number)? {
        Some(row) => format!(": Renew {{ thread: {} }} starts it afresh", row.id),
        None => String::new(),
    };
    Err(wrong_state(format!(
        "agent {} keeps a single conversation (single_conversation in its configuration), so it takes no {what}{renews}",
        agent.number
    )))
}

fn located(ctx: &QueryCtx, agent: &Agent, place: &Place) -> Result<(), Error> {
    let channel = place.channel().to_owned();
    let asked = chat::Query::Channel {
        channel_id: channel.clone(),
    };
    let found = match ctx.query(chat::PROGRAM, &asked)? {
        chat::Reply::Channel(found) => found,
        other => return Err(unexpected_reply(chat::PROGRAM, "Channel", &other)),
    };
    if found.is_none() {
        return Err(not_found(format!("there is no chat channel {channel}")));
    }
    let Place::Thread { root, .. } = place else {
        return Ok(());
    };
    let asked = chat::Query::Thread {
        channel_id: channel.clone(),
        root_seq: *root,
        viewer: vec![Principal::Account(agent.number)],
        page: PageRequest::every(),
    };
    let opened = match crate::reading::chat_for(ctx, agent.number, &asked)? {
        chat::Reply::Thread { root, .. } => root,
        other => return Err(unexpected_reply(chat::PROGRAM, "Thread", &other)),
    };
    let is_root = opened.is_some_and(|row| row.thread.is_none());
    if !is_root {
        return Err(not_found(format!(
            "message {root} is no thread's first message in chat channel {channel}: read the thread and use its root message"
        )));
    }
    Ok(())
}

fn whole(ctx: &ExecCtx, id: u64, first: u64) -> Result<Vec<Frame>, Error> {
    let every = FRAMES.prefix_of(&id);
    let frames = FRAMES.scan(ctx, Range::new(FRAMES.key(&(id, first)), every.end))?;
    Ok(frames.into_iter().map(|(_, frame)| frame).collect())
}

fn answered(frames: &[Frame]) -> usize {
    let back: Vec<&str> = frames
        .iter()
        .filter_map(|frame| match &frame.body {
            Body::Result { call, .. }
            | Body::Read { call, .. }
            | Body::Refused { call, .. }
            | Body::Arrived { call, .. } => Some(call.as_str()),
            Body::Post { .. }
            | Body::Light { .. }
            | Body::Turn { .. }
            | Body::Receipt { .. }
            | Body::Notice { .. }
            | Body::Compaction { .. } => None,
        })
        .collect();
    let still_out = |said: &Said| match said {
        Said::ToolUse { id, .. } => !back.contains(&id.as_str()),
        Said::Text(_)
        | Said::Thinking { .. }
        | Said::RedactedThinking(_)
        | Said::ServerToolUse { .. }
        | Said::ServerToolResult(_)
        | Said::Cited { .. } => false,
    };
    let waits = |frame: &Frame| match &frame.body {
        Body::Turn { said, .. } => said.iter().any(still_out),
        Body::Post { .. }
        | Body::Light { .. }
        | Body::Refused { .. }
        | Body::Result { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. } => false,
    };
    frames.iter().position(waits).unwrap_or(frames.len())
}

fn copied(ctx: &ExecCtx, from: &ThreadRow, row: &mut ThreadRow, first: u64) -> Result<(), Error> {
    let mut frames = whole(ctx, from.id, first)?;
    frames.truncate(answered(&frames));
    let cut = frames.last().map_or(0, |frame| frame.seq);
    crate::state::INHERITED_THROUGH.put(ctx, &row.id, &cut);
    for frame in &frames {
        FRAMES.put(ctx, &(row.id, frame.seq), frame)?;
        if WITHHELD.has(ctx, &(from.id, frame.seq)) {
            WITHHELD.insert(ctx, &(row.id, frame.seq));
        }
        if let Some(lane) = LANES.get(ctx, &(from.id, frame.seq))? {
            LANES.put(ctx, &(row.id, frame.seq), &lane);
        }
        if let Some(answerer) = ANSWERED.get(ctx, &(from.id, frame.seq))? {
            ANSWERED.put(ctx, &(row.id, frame.seq), &answerer);
        }
    }
    crate::pictures::forked(ctx, from.id, row.id, &frames)?;
    let inputs = frames
        .iter()
        .filter(|frame| crate::calls::input(ctx, from.id, &frame.body));
    let mut stops = frames.iter().filter_map(|frame| match &frame.body {
        Body::Turn { stop, .. } => Some(*stop),
        Body::Post { .. }
        | Body::Light { .. }
        | Body::Refused { .. }
        | Body::Result { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. } => None,
    });
    if let Some(topic) = TOPICS.get(ctx, &from.id)? {
        TOPICS.put(ctx, &row.id, &topic);
    }
    let turned = frames
        .iter()
        .rev()
        .find(|frame| matches!(frame.body, Body::Turn { .. }));
    if let Some(turn) = turned {
        crate::state::LAST_TURNS.put(ctx, &row.id, &turn.height);
    }
    let summary = from.summary.filter(|seq| *seq <= cut);
    row.frames = cut;
    row.last_input = inputs.map(|frame| frame.seq).next_back().unwrap_or(0);
    row.seen = from.seen.min(cut);
    row.last_stop = stops.next_back();
    row.summary = summary;
    row.base = summary.map_or(1, |_| from.base);
    row.tail_from = row.base;
    row.context = from.context;
    row.last_height = ctx.env().height;
    row.last_time = ctx.env().time;
    Ok(())
}
