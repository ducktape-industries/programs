//! An agent's conversations: a canonical thread and threads anyone binds to a place
//! (`OpenThread`, which answers the canonical one for an agent that keeps one). The agent or its
//! manager renews the canonical one, its manager forks it, and it closes once idle and no longer current.
//!
//! What is said in a room that another network reads reaches a conversation bound to that room alone, so
//! that nothing said here, or by a third network, stands before the model while it answers there. It opens
//! at the first word the agent hears or says in the room, also for an agent that keeps one conversation.
use ::program::{
    Error, ExecCtx, Principal, QueryCtx, Range, already_exists, invalid, not_found, unauthorized,
    wrong_state,
};
use identity_role::AccountNumber;
use messaging_trait::message::Status;
use messaging_trait::{Address, Message, Notice, Resource};

use crate::agents::{Agent, agent_named, keeps_one, managed, thread};
use crate::audience::another_network_reads;
use crate::gate::Act;
use crate::place_names::room_named;
use crate::state::{
    ALSO, ASKED_IN, BOUND, Binding, CONVERSATIONS, COUNT, CURRENT, Conversations, FRAMES, HEIRS,
    PLACES, READ_LATER, THREADS, TOPICS, VACATED, WITHHELD, WORK,
};
use crate::state::{ANSWERED, LANES};
use crate::threads::Lasting;
use crate::tools::deeds::Deeds;
use crate::{Asking, Body, Context, Frame, Place, Said, ThreadRow};

pub(crate) fn current(ctx: &QueryCtx, agent: AccountNumber) -> Result<Option<ThreadRow>, Error> {
    let Some(id) = CURRENT.get(ctx, &agent)? else {
        return Ok(None);
    };
    let row = thread(ctx, id)?;
    Ok((!row.closed).then_some(row))
}

pub(crate) fn is_current(ctx: &QueryCtx, one: &Lasting) -> Result<bool, Error> {
    Ok(!one.closed && CURRENT.get(ctx, &one.agent)? == Some(one.id))
}

pub(crate) fn binding(ctx: &QueryCtx, row: &ThreadRow) -> Result<Option<Place>, Error> {
    bound_as(ctx, row.id, row.agent, &row.place)
}

pub(crate) fn binding_of(ctx: &QueryCtx, one: &Lasting) -> Result<Option<Place>, Error> {
    bound_as(ctx, one.id, one.agent, &one.place)
}

fn bound_as(
    ctx: &QueryCtx,
    id: u64,
    agent: AccountNumber,
    place: &str,
) -> Result<Option<Place>, Error> {
    let bound = BOUND.get(ctx, &(agent, place.to_owned()))?;
    let its_own = bound.filter(|bound| bound.thread == id);
    Ok(its_own.map(|bound| bound.place))
}

pub(crate) fn is_bound(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    if binding(ctx, row)?.is_some() {
        return Ok(true);
    }
    for ((_, at), _) in ALSO.scan(ctx, ALSO.prefix_of(&row.id))? {
        let bound = BOUND.get(ctx, &(row.agent, at))?;
        if bound.is_some_and(|bound| bound.thread == row.id) {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) fn conversation(ctx: &ExecCtx, agent: &Agent, place: &str) -> Result<ThreadRow, Error> {
    match current(ctx, agent.number)? {
        Some(row) => {
            CURRENT.put(ctx, &agent.number, &row.id);
            Ok(row)
        }
        None => open(ctx, agent, place.to_owned(), &Opening::Continue),
    }
}

pub(crate) fn route(
    ctx: &ExecCtx,
    agent: &Agent,
    places: &[String],
    place: String,
) -> Result<(ThreadRow, String, bool), Error> {
    let bound = bound_for(ctx, agent, places)?;
    or_canonical(ctx, agent, bound, place)
}

pub(crate) fn bound_for(
    ctx: &ExecCtx,
    agent: &Agent,
    places: &[String],
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    if keeps_one(ctx, &agent.path) && !another_network_reads_at(ctx, places) {
        return Ok(None);
    }
    heard_at(ctx, agent.number, places)
}

/// Whether an agent hears what is said at a place in the one conversation it keeps.
pub(crate) fn keeps_one_for(ctx: &QueryCtx, agent: &Agent, place: &Resource) -> bool {
    keeps_one(ctx, &agent.path) && !another_network_reads(ctx, place)
}

/// `places` as `heard_at` takes them, which are all of one resource.
fn another_network_reads_at(ctx: &QueryCtx, places: &[String]) -> bool {
    places
        .last()
        .is_some_and(|place| shared_room(ctx, place).is_some())
}

/// The whole room a place is in, where another network reads it.
fn shared_room(ctx: &QueryCtx, place: &str) -> Option<Place> {
    let room = Place::of_key(place)?.whole();
    another_network_reads(ctx, &room.resource()).then_some(room)
}

pub(crate) fn or_canonical(
    ctx: &ExecCtx,
    agent: &Agent,
    bound: Option<(ThreadRow, String, bool)>,
    place: String,
) -> Result<(ThreadRow, String, bool), Error> {
    if let Some(found) = bound {
        return Ok(found);
    }
    let row = match shared_room(ctx, &place) {
        Some(room) => opened_at(ctx, agent, room)?,
        None => conversation(ctx, agent, &place)?,
    };
    Ok((row, place, false))
}

/// The conversation that hears what is said at a place, and whether its resource takes that place in.
/// `places` run from the closest one out. At each comes the one bound to it, then the one the thread
/// belongs to, then one whose resource takes it in.
pub(crate) fn heard_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    places: &[String],
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    let mut taken = None;
    for key in places {
        if let Some((row, key)) = bound_at(ctx, agent, std::slice::from_ref(key))? {
            return Ok(Some((row, key, false)));
        }
        if taken.is_none() {
            taken = Some(crate::covers::taken_in(ctx, places)?);
        }
        let taken = taken.as_ref().into_iter().flatten();
        let covering = crate::covers::covering(ctx, agent, taken, key)?;
        if let Some(row) = crate::speaks::at(ctx, agent, key)? {
            let covered = covering.is_some_and(|covers| covers.id == row.id);
            return Ok(Some((row, key.clone(), covered)));
        }
        if let Some(row) = covering {
            return Ok(Some((row, key.clone(), true)));
        }
    }
    Ok(None)
}

/// The conversation a word at a place reaches now, `places` running as for `heard_at`. None, where another
/// network reads and the next word opens it.
pub(crate) fn hearer(
    ctx: &QueryCtx,
    agent: AccountNumber,
    places: &[String],
) -> Result<Option<ThreadRow>, Error> {
    match heard_at(ctx, agent, places)? {
        Some((row, _, _)) => Ok(Some(row)),
        None if another_network_reads_at(ctx, places) => Ok(None),
        None => current(ctx, agent),
    }
}

pub(crate) fn talking_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
) -> Result<Option<ThreadRow>, Error> {
    let places = crate::agents::places_of(&crate::timelines::of(at), at.thread())?;
    hearer(ctx, agent, &places)
}

pub(crate) fn carrying_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    place: &str,
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    let place = place.to_owned();
    if let Some(found) = heard_at(ctx, agent, std::slice::from_ref(&place))? {
        return Ok(Some(found));
    }
    let unbound = current(ctx, agent)?;
    let carries = unbound.filter(|row| crate::given::carries(ctx, row.id, &place));
    Ok(carries.map(|row| (row, place, false)))
}

fn canonical_bound_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    place: &str,
) -> Result<Option<ThreadRow>, Error> {
    let Some(canonical) = current(ctx, agent)? else {
        return Ok(None);
    };
    let is_bound = crate::given::is_bound_canonical(ctx, &canonical, place)?;
    Ok(is_bound.then_some(canonical))
}

/// The conversation of the agent bound at a resource, opened where there is none, for a notice there
/// in which the resource's own program tags the agent over something still running: how a program
/// asks an agent to take a part in its resource, as a change asks its reviewers.
pub(crate) fn asked_there(
    ctx: &ExecCtx,
    agent: &Agent,
    said: &Message,
    actor: &Principal,
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    let is_running = |notice: &Notice| notice.status == Status::Running;
    let asks = said.at.anchor.is_empty()
        && said.notice().is_some_and(is_running)
        && crate::hearing::tags(said, agent.number);
    if !asks || !by_its_program(ctx, said)? {
        return Ok(None);
    }
    let place = Place::Resource {
        resource: said.at.resource.clone(),
        root: None,
    };
    given_at(ctx, agent, place, actor)
}

/// The conversation of the agent bound at a resource that is a talk with it alone, opened with the
/// first words said there: what one person says to the agent there is mixed with no other talk.
pub(crate) fn kept_apart(
    ctx: &ExecCtx,
    agent: &Agent,
    said: &Message,
    actor: &Principal,
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    let resource = &said.at.resource;
    if !is_a_talk_with(ctx, agent.number, resource)? {
        return Ok(None);
    }
    let place = Place::Resource {
        resource: resource.clone(),
        root: None,
    };
    given_at(ctx, agent, place, actor)
}

/// Whether its program says that this is a talk with the agent alone, answered out of a conversation
/// that is kept for it.
pub(crate) fn is_a_talk_with(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: &Resource,
) -> Result<bool, Error> {
    let access = crate::messages::access(ctx, resource)?.flatten();
    Ok(access.is_some_and(|access| {
        let owner = access.hearing.and_then(|hearing| hearing.owner);
        access.apart && owner == Some(agent)
    }))
}

fn by_its_program(ctx: &QueryCtx, said: &Message) -> Result<bool, Error> {
    let kept = &said.at.resource.program;
    let now = crate::place_names::now_named(ctx, &said.at.resource)?.program;
    Ok([kept, &now]
        .into_iter()
        .any(|program| messaging_trait::is_named_by(&said.message_id, program)))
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
    Continue,
    Fresh,
    Fork { from: u64 },
    Bound(Place),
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
        Opening::Continue | Opening::Fresh => format!("conversation {id}"),
        Opening::Fork { from } => format!("conversation {id}, forked from conversation {from}"),
        Opening::Bound(bound) => crate::channels::bound_title(id, bound),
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
    if !harness_runs_it {
        crate::external::begun(ctx, &row);
    }
    crate::private_work::begun(ctx, &row);
    if harness_runs_it {
        crate::kept::opened(ctx, agent, id, &row.place)?;
    }
    crate::sessions::opened(ctx, agent.number, id)?;
    let predecessor = match opening {
        Opening::Continue | Opening::Fresh | Opening::Fork { .. } => {
            let replaced = CURRENT.get(ctx, &agent.number)?;
            if let Some(previous) = replaced {
                crate::whole_turns::succeeded(ctx, agent, id, previous, opening)?;
            }
            CURRENT.put(ctx, &agent.number, &id);
            replaced
        }
        Opening::Bound(bound) => {
            let binding = Binding {
                thread: id,
                place: bound.clone(),
            };
            let key = (agent.number, bound.key());
            BOUND.put(ctx, &key, &binding);
            crate::channels::bound(ctx, bound, id);
            let vacated = VACATED.get(ctx, &key)?;
            VACATED.remove(ctx, &key);
            vacated
        }
        Opening::External => None,
    };
    if let Some(from) = predecessor {
        took_over(ctx, from, id)?;
        let left = thread(ctx, from)?;
        let is_given_a_reply_still = left.closed && !crate::agents::is_over(&left);
        if is_given_a_reply_still {
            let next = crate::Op::Resume { thread: from };
            ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
        }
    }
    Ok(row)
}

fn took_over(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    HEIRS.put(ctx, &from, &to);
    crate::given::carried(ctx, from, to)?;
    crate::under_way::carried(ctx, from, to)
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

pub(crate) fn carry_to_heir(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let Some(taken_by) = heir(ctx, id)? else {
        return Ok(());
    };
    crate::given::carried(ctx, id, taken_by.id)?;
    crate::under_way::carried(ctx, id, taken_by.id)
}

pub(crate) fn retire(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let mut row = thread(ctx, id)?;
    if is_bound(ctx, &row)? {
        return Ok(());
    }
    let superseded = CURRENT.get(ctx, &row.agent)? != Some(id);
    let idle = row.asking == Asking::Idle && row.open_calls == 0;
    if superseded && idle && !row.closed {
        row.closed = true;
        crate::sessions::closed(ctx, &row)?;
        crate::extensions::settled(ctx, row.id)?;
        crate::routes::released(ctx, row.id);
        crate::owed::closing(ctx, id)?;
        crate::turns::let_go(ctx, &mut row)?;
        THREADS.put(ctx, &id, &row);
    }
    Ok(())
}

/// Older versions opened a binding at the first message of every whole-turn discussion.
pub(crate) fn shared_talks_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let since = crate::cut_off::SINCE.get(ctx)?.unwrap_or(ctx.env().height);
    let open = crate::state::OPEN_BY_AGENT
        .pairs()
        .batch(ctx, after.as_deref(), limit)?;
    for ((number, newest), _) in open.rows {
        let id = u64::MAX - newest;
        let row = thread(ctx, id)?;
        if row.opened >= since {
            continue;
        }
        let Some(place) = binding(ctx, &row)? else {
            continue;
        };
        let separate = WORK.has(ctx, &id)
            || crate::external::is_external(ctx, id)
            || crate::given::carries_work(ctx, id)?
            || !also(ctx, id)?.is_empty()
            || !opened_at_message(ctx, &row, &place)?;
        if separate {
            continue;
        }
        let Some(agent) = crate::agents::harnessed_agent(ctx, number)? else {
            continue;
        };
        let shared = (crate::whole_turns::asks(ctx, id) || crate::whole_turns::does(ctx, &agent)?)
            && !is_a_talk_with(ctx, number, &place.resource())?;
        if !shared {
            continue;
        }
        unbound(ctx, &row, &place)?;
        crate::answering::say(ctx, number, &place, false)?;
        let places = crate::agents::places_of(&place.room(), place.root())?;
        let to = match bound_at(ctx, number, &places)? {
            Some((row, _)) => row,
            None => conversation(ctx, &agent, "")?,
        };
        THREADS.put(ctx, &to.id, &to);
        took_over(ctx, id, to.id)?;
        crate::speaks::passed_on(ctx, &to, &place.thread_address(place.root()));
        retire(ctx, id)?;
    }
    Ok(open.next)
}

fn opened_at_message(ctx: &QueryCtx, row: &ThreadRow, place: &Place) -> Result<bool, Error> {
    for seq in 1..=row.frames {
        let Some(frame) = FRAMES.get(ctx, &(row.id, seq))? else {
            break;
        };
        if frame.height != row.opened {
            break;
        }
        match &frame.body {
            Body::Harness {
                notice: crate::HarnessNotice::Rules { .. },
            } => continue,
            Body::Heard { items } if items.iter().any(|item| item.envelope.seq.is_some()) => {
                let mut at = Vec::new();
                crate::whole_turns::places_of(&frame.body, &mut at);
                return Ok(at.contains(place));
            }
            _ => break,
        }
    }
    Ok(false)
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
        crate::gate::stewarded(ctx, number, None, Act::Run)?;
    }
    let previous = current(ctx, number)?;
    if let Some(open) = &previous {
        let is_blank = open.frames == 0;
        let is_as_fresh = is_blank && crate::kept::as_configured(ctx, &agent, open.id)?;
        if is_as_fresh {
            ctx.set_return_data(abi::encode(&open.id));
            return Ok(());
        }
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
    crate::gate::stewarded(ctx, number, None, Act::Run)?;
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
    crate::owed::moved(ctx, from.id, row.id)?;
    retire(ctx, from.id)?;
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

fn bound_anew(ctx: &ExecCtx, agent: &Agent, place: Place) -> Result<ThreadRow, Error> {
    if !another_network_reads(ctx, &place.resource()) {
        single(ctx, agent, "conversation bound to a place")?;
    }
    located(ctx, agent, &place)?;
    let key = place.key();
    if let Some(bound) = BOUND.get(ctx, &(agent.number, key.clone()))? {
        return Err(taken(agent.number, &bound));
    }
    opened_to_answer(ctx, agent, place)
}

/// A conversation that has its agent answer what people say at a place to nobody in particular. One that a
/// word opened by itself (`or_canonical`) doesn't: who answers in that room stays as it was.
fn opened_to_answer(ctx: &ExecCtx, agent: &Agent, place: Place) -> Result<ThreadRow, Error> {
    crate::answering::say(ctx, agent.number, &place, true)?;
    opened_at(ctx, agent, place)
}

fn opened_at(ctx: &ExecCtx, agent: &Agent, place: Place) -> Result<ThreadRow, Error> {
    let key = place.key();
    let row = open(ctx, agent, key.clone(), &Opening::Bound(place))?;
    THREADS.put(ctx, &row.id, &row);
    PLACES.put(ctx, &(agent.number, key), &row.id);
    Ok(row)
}

/// A conversation for a place alone, also for an agent that keeps one, in the place of what was bound
/// there: that one goes on at its other places, or closes as it next rests, and hands nothing on.
pub(crate) fn opened_apart(ctx: &ExecCtx, agent: &Agent, place: Place) -> Result<ThreadRow, Error> {
    let key = (agent.number, place.key());
    if let Some(bound) = BOUND.get(ctx, &key)? {
        let row = thread(ctx, bound.thread)?;
        unbound(ctx, &row, &place)?;
        retire(ctx, row.id)?;
    }
    VACATED.remove(ctx, &key);
    opened_to_answer(ctx, agent, place)
}

fn taken(agent: AccountNumber, bound: &Binding) -> Error {
    already_exists(format!(
        "agent {agent} already has conversation {} open in {}: it, or the agent's manager, passes that place on to another with harness Bind",
        bound.thread,
        bound.place.words()
    ))
}

pub(crate) fn open_thread(ctx: &ExecCtx, number: AccountNumber, place: Place) -> Result<(), Error> {
    let agent = agent_named(ctx, number)?;
    crate::asked::bound(ctx, number, &place, &ctx.sender()?)?;
    let one = keeps_one_for(ctx, &agent, &place.resource());
    let open_here = BOUND.get(ctx, &(number, place.key()))?;
    let row = match open_here {
        _ if one => {
            located(ctx, &agent, &place)?;
            let row = conversation(ctx, &agent, "")?;
            THREADS.put(ctx, &row.id, &row);
            row
        }
        Some(bound) => {
            crate::answering::say(ctx, number, &place, true)?;
            ctx.set_return_data(abi::encode(&bound.thread));
            return Ok(());
        }
        None => bound_anew(ctx, &agent, place)?,
    };
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

pub(crate) fn given(
    ctx: &ExecCtx,
    resource: Resource,
    agent: AccountNumber,
    by: AccountNumber,
) -> Result<Option<u64>, Error> {
    let Some(agent) = crate::agents::running(ctx, agent)? else {
        return Ok(None);
    };
    let place = Place::Resource {
        resource: resource.clone(),
        root: None,
    };
    let key = place.key();
    let gave_it_to_itself = by == agent.number;
    let by = Principal::Account(by);
    crate::asked::bound(ctx, agent.number, &place, &by)?;
    let hears = carrying_at(ctx, agent.number, &key)?.map(|(row, _, _)| row);
    let goes_on_in = match hears {
        None if gave_it_to_itself => canonical_bound_at(ctx, agent.number, &key)?,
        hears => hears,
    };
    if let Some(conversation) = goes_on_in {
        crate::given::given(ctx, &conversation, &key);
        return Ok(None);
    }
    let Some((mut row, heard_at_key, _)) = given_at(ctx, &agent, place, &by)? else {
        return Ok(None);
    };
    crate::given::given(ctx, &row, &key);
    let text = "given to you: it is yours to work".to_owned();
    crate::agents::start_given(ctx, &mut row, resource, &by, heard_at_key, text)?;
    Ok(Some(row.id))
}

pub(crate) fn told(
    ctx: &ExecCtx,
    resource: Resource,
    agent: AccountNumber,
    by: AccountNumber,
    text: String,
) -> Result<(), Error> {
    if !crate::gate::from_its_program(ctx, &resource)? {
        let resource = crate::place_names::now_named(ctx, &resource)?;
        return Err(unauthorized(format!(
            "only {} tells an agent what happened at {}",
            resource.program,
            resource.key()
        )));
    }
    if text.trim().is_empty() {
        return Err(invalid("a tell carries text: say what happened"));
    }
    let Some(running) = crate::agents::running(ctx, agent)? else {
        return Err(wrong_state(format!(
            "account {agent} is no active agent harness runs"
        )));
    };
    let place = Place::Resource {
        resource: resource.clone(),
        root: None,
    };
    let key = place.key();
    let by = Principal::Account(by);
    let found = match carrying_at(ctx, running.number, &key)? {
        Some(found) => Some(found),
        None => given_at(ctx, &running, place, &by)?,
    };
    let Some((mut row, heard_at_key, _)) = found else {
        return Err(wrong_state(format!(
            "agent {agent} hears no conversation at {key} and opens none there: it keeps a single conversation or does not answer {by:?}"
        )));
    };
    if crate::external::is_external(ctx, row.id) {
        return Err(wrong_state(format!(
            "conversation {} is kept outside harness, which gives it no input",
            row.id
        )));
    }
    crate::given::given(ctx, &row, &key);
    crate::agents::start_given(ctx, &mut row, resource, &by, heard_at_key, text)?;
    let next = crate::Op::Resume { thread: row.id };
    ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
    Ok(())
}

pub(crate) fn given_at(
    ctx: &ExecCtx,
    agent: &Agent,
    place: Place,
    by: &Principal,
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    if keeps_one_for(ctx, agent, &place.resource()) {
        return Ok(None);
    }
    let key = place.key();
    if let Some(found) = carrying_at(ctx, agent.number, &key)? {
        return Ok(Some(found));
    }
    let its_own_act = *by == Principal::Account(agent.number);
    if !its_own_act && !crate::agents::answers(ctx, agent.number, by)? {
        return Ok(None);
    }
    crate::asked::bound(ctx, agent.number, &place, by)?;
    let row = bound_anew(ctx, agent, place)?;
    Ok(Some((row, key, false)))
}

pub(crate) fn open_work(
    ctx: &ExecCtx,
    from: u64,
    place: Place,
    handoff: String,
) -> Result<(), Error> {
    let opener = thread(ctx, from)?;
    let by = ctx.sender_account()?;
    if opener.agent != by {
        return Err(unauthorized(format!(
            "conversation {from} is not account {by}'s: an agent opens work from a conversation of its own"
        )));
    }
    if opener.closed {
        return Err(wrong_state(format!(
            "conversation {from} is closed: open work from an open one"
        )));
    }
    if handoff.trim().is_empty() {
        return Err(invalid(
            "a work conversation starts from its handoff: say what it is to do",
        ));
    }
    let agent = agent_named(ctx, by)?;
    let at = place.clone();
    let author = Principal::Account(by);
    crate::asked::bound(ctx, by, &at, &author)?;
    let had_it = having(ctx, &agent, &at)?;
    if let Some(has) = &had_it {
        leaves(ctx, has, &at)?;
    }
    let mut row = bound_anew(ctx, &agent, place)?;
    if let Some(has) = &had_it {
        crate::given::passed_on(ctx, has.id, &row, &at.key());
    }
    WORK.put(ctx, &row.id, &from);
    crate::private_work::HANDOFF_FROM.put(ctx, &row.id, &from);
    crate::owed::to_work(ctx, from, &row, &at)?;
    crate::turns::say(
        ctx,
        &mut row,
        Body::Post {
            author,
            text: handoff,
        },
    )?;
    THREADS.put(ctx, &row.id, &row);
    let next = crate::Op::Resume { thread: row.id };
    ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
    ctx.set_return_data(abi::encode(&row.id));
    Ok(())
}

pub(crate) fn work_closed(ctx: &ExecCtx, row: &ThreadRow) -> Result<Option<u64>, Error> {
    let Some(opener) = WORK.get(ctx, &row.id)? else {
        return Ok(None);
    };
    WORK.remove(ctx, &row.id);
    let mut told = thread(ctx, opener)?;
    if told.closed {
        let Some(heir) = heir(ctx, opener)? else {
            return Ok(None);
        };
        told = heir;
    }
    let notice = crate::HarnessNotice::WorkClosed {
        conversation: row.id,
        place: crate::channels::opened_bound(&row.place, &row.title),
        height: ctx.env().height,
        topic: TOPICS.get(ctx, &row.id)?,
    };
    crate::turns::say(ctx, &mut told, Body::Harness { notice })?;
    THREADS.put(ctx, &told.id, &told);
    Ok(Some(told.id))
}

pub(crate) fn hand(ctx: &ExecCtx, from: u64, to: u64, text: String) -> Result<(), Error> {
    let sender = thread(ctx, from)?;
    let by = ctx.sender_account()?;
    if sender.agent != by {
        return Err(unauthorized(format!(
            "conversation {from} is not account {by}'s: an agent hands text from a conversation of its own"
        )));
    }
    if sender.closed {
        return Err(wrong_state(format!(
            "conversation {from} is closed: hand text from an open one"
        )));
    }
    if text.trim().is_empty() {
        return Err(invalid(
            "a hand carries text: say what the other conversation is to hear",
        ));
    }
    let mut told = thread(ctx, to)?;
    if told.agent != by {
        return Err(unauthorized(format!(
            "conversation {to} is not account {by}'s: an agent hands text to a conversation of its own"
        )));
    }
    if told.closed {
        let Some(heir) = heir(ctx, to)? else {
            return Err(wrong_state(format!(
                "conversation {to} is closed and no conversation took its place"
            )));
        };
        told = heir;
    }
    if told.id == from {
        return Err(invalid(format!(
            "conversation {from} hands text to another conversation of its agent, not to itself: book harness note_to_self with schedule_run to wake yourself later"
        )));
    }
    if crate::external::is_external(ctx, told.id) {
        return Err(wrong_state(format!(
            "conversation {} is kept outside harness, which gives it no input",
            told.id
        )));
    }
    let notice = crate::HarnessNotice::Handed {
        from,
        place: crate::channels::opened_bound(&sender.place, &sender.title),
        height: ctx.env().height,
        text,
    };
    crate::turns::say(ctx, &mut told, Body::Harness { notice })?;
    THREADS.put(ctx, &told.id, &told);
    let next = crate::Op::Resume { thread: told.id };
    ctx.emit(&ctx.env().program, &next, ::program::Reply::None);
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
        crate::channels::bound(ctx, &place, row.id);
        let at = (old.agent, at);
        let binding = Binding {
            thread: row.id,
            place,
        };
        BOUND.put(ctx, &at, &binding);
        PLACES.put(ctx, &at, &row.id);
    }
    if let Some(opener) = WORK.get(ctx, &old.id)? {
        WORK.remove(ctx, &old.id);
        WORK.put(ctx, &row.id, &opener);
    }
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
    Ok(row)
}

pub(crate) fn bind(ctx: &ExecCtx, id: u64, place: Place) -> Result<(), Error> {
    let row = unclosed(ctx, id, &place)?;
    if !crate::gate::sent_by_agent(ctx, row.agent) {
        crate::gate::stewarded(ctx, row.agent, Some(row.manager), Act::Run)?;
    }
    crate::asked::bound(ctx, row.agent, &place, &ctx.sender()?)?;
    let key = place.key();
    let agent = agent_named(ctx, row.agent)?;
    let another_has = having(ctx, &agent, &place)?.filter(|has| has.id != id);
    match another_has {
        Some(has) => passed_on(ctx, &has, &row, place)?,
        None => attach(ctx, id, &row, place)?,
    }
    if is_canonical(ctx, &row)? {
        crate::given::canonical_was_bound(ctx, &row, key);
    }
    Ok(())
}

/// The one of its agent's several conversations that a place belongs to.
fn having(ctx: &QueryCtx, agent: &Agent, place: &Place) -> Result<Option<ThreadRow>, Error> {
    match keeps_one_for(ctx, agent, &place.resource()) {
        true => Ok(None),
        false => crate::speaks::holding(ctx, agent.number, &place.thread_address(place.root())),
    }
}

/// Gives a place that one conversation has to another, with the work it was given there and the answers
/// it owes there, whose messages the other hears now. What the first waits on stays with it.
fn passed_on(ctx: &ExecCtx, from: &ThreadRow, to: &ThreadRow, place: Place) -> Result<(), Error> {
    if crate::external::is_external(ctx, to.id) {
        return Err(wrong_state(format!(
            "conversation {} is kept outside harness, which gives it no input",
            to.id
        )));
    }
    leaves(ctx, from, &place)?;
    attach(ctx, to.id, to, place.clone())?;
    let hears_unbound = binding(ctx, to)?.is_none();
    if hears_unbound {
        crate::answering::say(ctx, to.agent, &place, false)?;
    }
    crate::speaks::passed_on(ctx, to, &place.thread_address(place.root()));
    crate::given::passed_on(ctx, from.id, to, &place.key());
    crate::owed::passed_on(ctx, from.id, to, &place)
}

/// Takes a place from a conversation, which goes on at its others.
fn leaves(ctx: &ExecCtx, row: &ThreadRow, place: &Place) -> Result<(), Error> {
    let opened_for = binding(ctx, row)?;
    if opened_for.is_some_and(|opened| opened.key() == place.key()) {
        return Err(wrong_state(format!(
            "conversation {id} was opened for {}, which says what it is called, who reads it and when it ends, so it keeps that place. Close it (harness {}), and the conversation bound there next takes over what it waits on",
            place.words(),
            serde_json::json!({ "close": { "thread": row.id } }),
            id = row.id,
        )));
    }
    unbound(ctx, row, place)
}

fn unbound(ctx: &ExecCtx, row: &ThreadRow, place: &Place) -> Result<(), Error> {
    let key = place.key();
    ALSO.remove(ctx, &(row.id, key.clone()));
    BOUND.remove(ctx, &(row.agent, key));
    let kept = binding(ctx, row)?.into_iter().chain(also(ctx, row.id)?);
    let is_in_its_room_still = kept.into_iter().any(|kept| kept.room() == place.room());
    if !is_in_its_room_still {
        crate::channels::left(ctx, place, row.id);
    }
    Ok(())
}

fn is_canonical(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    Ok(current(ctx, row.agent)?.is_some_and(|current| current.id == row.id))
}

pub(crate) fn bind_for(
    ctx: &ExecCtx,
    account: AccountNumber,
    id: u64,
    place: Place,
) -> Result<(), Error> {
    let resource = place.resource();
    if !crate::gate::from_its_program(ctx, &resource)? {
        return Err(unauthorized(format!(
            "only {} binds a conversation to {} for the account that sent it",
            crate::place_names::program_now(ctx, &resource.program)?,
            place.words()
        )));
    }
    let row = unclosed(ctx, id, &place)?;
    crate::gate::admits(ctx, account, &row)?;
    crate::asked::bound(ctx, row.agent, &place, &Principal::Account(account))?;
    let key = place.key();
    attach(ctx, id, &row, place)?;
    if is_canonical(ctx, &row)? {
        crate::given::given(ctx, &row, &key);
    }
    Ok(())
}

fn unclosed(ctx: &QueryCtx, id: u64, place: &Place) -> Result<ThreadRow, Error> {
    let row = thread(ctx, id)?;
    if row.closed {
        return Err(wrong_state(format!(
            "conversation {id} is closed: OpenThread opens a conversation in {}",
            place.words()
        )));
    }
    crate::talks::stays(ctx, id)?;
    Ok(row)
}

fn attach(ctx: &ExecCtx, id: u64, row: &ThreadRow, place: Place) -> Result<(), Error> {
    let agent = agent_named(ctx, row.agent)?;
    if keeps_one_for(ctx, &agent, &place.resource()) {
        return Ok(());
    }
    let key = (row.agent, place.key());
    if let Some(bound) = BOUND.get(ctx, &key)? {
        return match bound.thread == id {
            true => Ok(()),
            false => Err(taken(row.agent, &bound)),
        };
    }
    let opened_for = binding(ctx, row)?;
    let resource = place.resource();
    let is_its_own = opened_for
        .as_ref()
        .is_some_and(|its| its.resource() == resource);
    if !is_its_own && another_network_reads(ctx, &resource) {
        return Err(wrong_state(format!(
            "another network reads {}: what is said there reaches a conversation opened for that room alone, and conversation {id} knows more than that. OpenThread opens one there",
            place.words()
        )));
    }
    let hears_what_no_other_does = opened_for.is_none();
    if hears_what_no_other_does {
        return Ok(());
    }
    located(ctx, &agent, &place)?;
    ALSO.put(ctx, &(id, key.1.clone()), &place);
    crate::channels::bound(ctx, &place, id);
    crate::answering::say(ctx, row.agent, &place, true)?;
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

/// The resources in whose places it hears what is said there: those of the places it is bound to,
/// and of those among `places` that a resource it is bound to takes in.
pub(crate) fn hears_in(
    ctx: &QueryCtx,
    row: &ThreadRow,
    places: &[String],
) -> Result<Vec<Resource>, Error> {
    let bound: Vec<Place> = binding(ctx, row)?
        .into_iter()
        .chain(also(ctx, row.id)?)
        .collect();
    let wholes: Vec<String> = bound.iter().map(Place::key).collect();
    let mut resources: Vec<Resource> = bound.iter().map(Place::resource).collect();
    let taken = crate::covers::taken_in(ctx, places)?.into_iter();
    let here = taken.filter(|(_, by)| wholes.contains(by));
    resources.extend(here.filter_map(|(at, _)| Some(Place::of_key(&at)?.resource())));
    Ok(resources)
}

pub(crate) fn bound_in_resource(ctx: &QueryCtx, resource: &Resource) -> Result<Vec<u64>, Error> {
    let room = Place::Resource {
        resource: resource.clone(),
        root: None,
    }
    .room();
    let by_room = crate::channels::BY_CHANNEL;
    let mut open = Vec::new();
    for (_, id) in by_room.scan(ctx, by_room.prefix_of(&room))? {
        let Some(row) = THREADS.get(ctx, &id)? else {
            continue;
        };
        if row.closed {
            continue;
        }
        let places = binding(ctx, &row)?.into_iter().chain(also(ctx, id)?);
        let bound_here = places.into_iter().any(|place| place.room() == room);
        if bound_here {
            open.push(id);
        }
    }
    Ok(open)
}

pub(crate) fn let_go_of(ctx: &ExecCtx, id: u64, over: &Resource) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    let was_opened_for_it = binding(ctx, &row)?.is_some_and(|place| place.resource() == *over);
    if was_opened_for_it {
        return Ok(());
    }
    for place in also(ctx, id)? {
        if place.resource() != *over {
            continue;
        }
        unbound(ctx, &row, &place)?;
        crate::answering::say(ctx, row.agent, &place, false)?;
    }
    Ok(())
}

pub(crate) fn vacate(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let opened = binding(ctx, row)?.map(|place| (row.place.clone(), place));
    let mut kept: Vec<(String, Place)> = opened.into_iter().collect();
    for ((_, at), place) in ALSO.scan(ctx, ALSO.prefix_of(&row.id))? {
        ALSO.remove(ctx, &(row.id, at.clone()));
        kept.push((at, place));
    }
    for (at, place) in kept {
        let key = (row.agent, at);
        BOUND.remove(ctx, &key);
        VACATED.put(ctx, &key, &row.id);
        crate::answering::say(ctx, row.agent, &place, false)?;
    }
    Ok(())
}

pub(crate) fn in_place(ctx: &QueryCtx, row: &ThreadRow, does: &[Deeds]) -> Result<(), Error> {
    let mut places: Vec<Place> = binding(ctx, row)?.into_iter().collect();
    places.extend(also(ctx, row.id)?);
    let mut also: Option<Vec<String>> = None;
    let is_talk = crate::talks::is_talk(ctx, row.id);
    for does in does {
        let Some(at) = does.written_in() else {
            continue;
        };
        let written = match is_talk {
            true => written_from_a_talk(ctx, row, &places, &at)?,
            false => may_write(ctx, row, &places, &mut also, &at)?,
        };
        let Err(elsewhere) = written else {
            continue;
        };
        if speaks_for_a_buried_thread(ctx, row, &places, &mut also, does)? {
            continue;
        }
        let another_says_it_when_due = match does.says() {
            Some(said) => crate::errands::goes_to(ctx, row.agent, row.id, &said)?.is_some(),
            None => false,
        };
        if another_says_it_when_due {
            continue;
        }
        return Err(elsewhere);
    }
    Ok(())
}

/// Whether it writes at a place as its own, or answers there what it heard.
fn may_write(
    ctx: &QueryCtx,
    row: &ThreadRow,
    places: &[Place],
    also: &mut Option<Vec<String>>,
    at: &(String, Option<u64>, bool),
) -> Result<Result<(), Error>, Error> {
    let (channel, thread, posting) = at;
    let written = written_at(ctx, row, places, also, at);
    let answers_what_it_heard =
        written.is_err() && *posting && crate::owed::owes_at(ctx, row.id, channel, *thread)?;
    Ok(match answers_what_it_heard {
        true => Ok(()),
        false => written,
    })
}

/// An encrypted talk never posts in its own room, where the text its turn ends on answers. In any other it
/// posts as the canonical conversation does.
fn written_from_a_talk(
    ctx: &QueryCtx,
    row: &ThreadRow,
    places: &[Place],
    (channel, thread, posting): &(String, Option<u64>, bool),
) -> Result<Result<(), Error>, Error> {
    let is_its_own = places.iter().any(|place| place.room() == *channel);
    match (*posting, is_its_own) {
        (true, true) => Err(wrong_state(
            "a post in this conversation would stand open for everybody to read: the text your turn ends on is your answer, and is posted encrypted",
        )),
        (true, false) if !crate::owed::owes_at(ctx, row.id, channel, *thread)? => {
            Ok(held_elsewhere(ctx, row, channel, *thread))
        }
        _ => Ok(Ok(())),
    }
}

fn written_at(
    ctx: &QueryCtx,
    row: &ThreadRow,
    places: &[Place],
    also: &mut Option<Vec<String>>,
    (channel, thread, posting): &(String, Option<u64>, bool),
) -> Result<(), Error> {
    let its_thread = match *posting {
        true => thread_having(ctx, row, channel, *thread)?,
        false => None,
    };
    if its_thread.as_ref().is_some_and(|has| has.id == row.id) {
        return Ok(());
    }
    let (covered, within) = covers_post(ctx, row, places, channel, *thread)?;
    if *posting && !covered {
        held_elsewhere(ctx, row, channel, *thread)?;
    }
    let own_room = places.iter().any(|place| place.room() == *channel);
    if places.is_empty() || covered || within || own_room {
        return Ok(());
    }
    let reads_a_whole_place = !posting && whole_of(places, channel)?;
    if reads_a_whole_place {
        return Ok(());
    }
    if *posting {
        if also.is_none() {
            *also = Some(posts_also_in(ctx, row.agent)?);
        }
        if also.as_ref().is_some_and(|rooms| rooms.contains(channel)) {
            return Ok(());
        }
    }
    let own: Vec<&Place> = places.iter().collect();
    let taking = match *posting {
        true => taking_the_thread(ctx, row, channel, *thread)?,
        false => String::new(),
    };
    let speaks = match its_thread {
        Some(has) => Some(has),
        None => current(ctx, row.agent)?,
    };
    let who_speaks_there = match speaks.filter(|speaks| speaks.id != row.id) {
        Some(speaks) => format!(
            "Conversation {} speaks there. {}",
            speaks.id,
            handing(row.id, speaks.id)
        ),
        None => "The agent's canonical conversation speaks wherever no other is bound".to_owned(),
    };
    Err(wrong_state(format!(
        "conversation {} is bound to {}: it posts, listens and waits there alone, not in chat channel {channel}, and besides posts only in the channels its agent's also_posts_in names. {who_speaks_there}{taking}",
        row.id,
        crate::agents::listed(&own)
    )))
}

/// The conversation of its agent that the thread it writes in belongs to.
fn thread_having(
    ctx: &QueryCtx,
    row: &ThreadRow,
    channel: &str,
    thread: Option<u64>,
) -> Result<Option<ThreadRow>, Error> {
    let root = match thread {
        Some(seq) => Some(root_of(ctx, row.agent, channel, seq)?),
        None => None,
    };
    let at = Place::at(channel, root)?;
    crate::speaks::having(ctx, row.agent, &at.thread_address(root))
}

pub(crate) fn handing(from: u64, to: u64) -> String {
    let hand = serde_json::json!({ "hand": { "from": from, "to": to, "text": "what to do, or to say and where" } });
    format!("Hand it what it should do or say with harness: {hand}")
}

fn in_words_of_an_op(ctx: &QueryCtx, place: &Place) -> Result<serde_json::Value, Error> {
    let resource = |resource: &Resource| {
        let Resource { program, kind, id } = crate::place_names::now_named(ctx, resource)?;
        Ok::<_, Error>(serde_json::json!({ "program": program, "kind": kind, "id": id }))
    };
    Ok(match place {
        Place::Channel { channel } => serde_json::json!({ "channel": { "channel": channel } }),
        Place::Thread { channel, root } => {
            serde_json::json!({ "thread": { "channel": channel, "root": root } })
        }
        Place::Resource { resource: of, root } => {
            serde_json::json!({ "resource": { "resource": resource(of)?, "root": root } })
        }
        Place::Part { at, root } => {
            let anchor: Vec<serde_json::Value> = (at.anchor.iter())
                .map(|part| serde_json::json!({ "kind": part.kind, "id": part.id }))
                .collect();
            let at = serde_json::json!({ "resource": resource(&at.resource)?, "anchor": anchor });
            serde_json::json!({ "part": { "at": at, "root": root } })
        }
    })
}

fn taking_the_thread(
    ctx: &QueryCtx,
    row: &ThreadRow,
    channel: &str,
    thread: Option<u64>,
) -> Result<String, Error> {
    let Some(seq) = thread else {
        return Ok(String::new());
    };
    let binds_nowhere = binding(ctx, row)?.is_none();
    if binds_nowhere {
        return Ok(String::new());
    }
    if thread_having(ctx, row, channel, thread)?.is_some() {
        return Ok(String::new());
    }
    let place = Place::at(channel, Some(root_of(ctx, row.agent, channel, seq)?))?;
    if crate::audience::people_talk_in(ctx, &place.resource()) {
        return Ok(String::new());
    }
    let bind = serde_json::json!({ "bind": { "thread": row.id, "place": in_words_of_an_op(ctx, &place)? } });
    Ok(format!(
        " Or, where this thread is yours to answer, take it alone, and it is heard and answered here from then on: {bind}"
    ))
}

fn speaks_for_a_buried_thread(
    ctx: &QueryCtx,
    row: &ThreadRow,
    places: &[Place],
    also: &mut Option<Vec<String>>,
    does: &Deeds,
) -> Result<bool, Error> {
    let Some(said) = does.says() else {
        return Ok(false);
    };
    for thread in crate::buried::spoken_for(ctx, row.agent, said.at, said.links, None) {
        let at = (crate::timelines::of(&thread), thread.thread(), true);
        if may_write(ctx, row, places, also, &at)?.is_ok() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Refuses a post where another conversation of the agent speaks. An encrypted talk may have to wait for an
/// app of its person's before it speaks, so any may post beside it, in the clear, and it hears what they did.
fn held_elsewhere(
    ctx: &QueryCtx,
    row: &ThreadRow,
    channel: &str,
    thread: Option<u64>,
) -> Result<(), Error> {
    let places = keyed(ctx, row.agent, channel, thread)?;
    let keys: Vec<String> = places.iter().map(Place::key).collect();
    let Some((bound, key)) = bound_at(ctx, row.agent, &keys)? else {
        return Ok(());
    };
    let is_free = bound.id == row.id || crate::talks::is_talk(ctx, bound.id);
    if is_free {
        return Ok(());
    }
    let single = match crate::agents::running(ctx, row.agent)? {
        Some(found) => keeps_one_for(ctx, &found, &Place::at(channel, None)?.resource()),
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
        "{place} is bound to conversation {} of agent {}: only that conversation posts there. {}{}",
        bound.id,
        row.agent,
        handing(row.id, bound.id),
        taking_the_thread(ctx, row, channel, thread)?
    )))
}

fn keyed(
    ctx: &QueryCtx,
    agent: AccountNumber,
    room: &str,
    thread: Option<u64>,
) -> Result<Vec<Place>, Error> {
    let at = Place::at(room, None)?;
    let whole = at.whole();
    let mut places = vec![at.clone()];
    if whole != at {
        places.push(whole);
    }
    if let Some(seq) = thread {
        let root = root_of(ctx, agent, room, seq)?;
        places.insert(0, Place::at(room, Some(root))?);
    }
    Ok(places)
}

fn covers_post(
    ctx: &QueryCtx,
    row: &ThreadRow,
    places: &[Place],
    room: &str,
    thread: Option<u64>,
) -> Result<(bool, bool), Error> {
    let wholes: Vec<Place> = (places.iter())
        .filter(|place| place.root().is_none())
        .cloned()
        .collect();
    if wholes.is_empty() {
        return Ok((false, false));
    }
    let keys: Vec<String> = (keyed(ctx, row.agent, room, thread)?.iter())
        .map(Place::key)
        .collect();
    let within = wholes.iter().any(|whole| keys.contains(&whole.key()));
    Ok((crate::covers::covered_by(ctx, &wholes, &keys)?, within))
}

fn root_of(ctx: &QueryCtx, agent: AccountNumber, channel: &str, seq: u64) -> Result<u64, Error> {
    let resource = crate::timelines::address_of(channel)?.resource;
    let said = crate::messages::said_at(ctx, agent, &resource, seq);
    Ok(said.and_then(|said| said.thread()).unwrap_or(seq))
}

/// An address with the thread of the message it names, which may be a reply, by that thread's root.
pub(crate) fn in_its_thread(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: Address,
) -> Result<Address, Error> {
    let Some(seq) = at.thread() else {
        return Ok(at);
    };
    let room = crate::timelines::of(&at);
    let root = root_of(ctx, agent, &room, seq)?;
    let timeline = crate::timelines::address_of(&room)?;
    Ok(crate::timelines::thread_at(timeline, Some(root)))
}

/// Whether any conversation of an agent may post in the room of a place, by the agent's settings. They open no
/// room that another network reads.
pub(crate) fn also_posts_in(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
) -> Result<bool, Error> {
    let is_named = posts_also_in(ctx, agent)?.contains(&crate::timelines::of(at));
    Ok(is_named && !another_network_reads(ctx, &at.resource))
}

fn posts_also_in(ctx: &QueryCtx, agent: AccountNumber) -> Result<Vec<String>, Error> {
    let Some(found) = crate::agents::running(ctx, agent)? else {
        return Ok(Vec::new());
    };
    let named = crate::agents::also_posts_in(ctx, &found.path);
    let rooms = named.iter().map(|entry| room_named(ctx, entry));
    rooms.collect()
}

fn whole_of(places: &[Place], room: &str) -> Result<bool, Error> {
    let at = crate::timelines::address_of(room)?;
    let names_a_whole_resource = at.anchor.is_empty();
    Ok(names_a_whole_resource && places.iter().any(|place| place.resource() == at.resource))
}

fn single(ctx: &QueryCtx, agent: &Agent, what: &str) -> Result<(), Error> {
    if !keeps_one(ctx, &agent.path) {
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
    let resource = place.resource();
    if !crate::messages::is_there(ctx, &resource)? {
        return Err(not_found(match place {
            Place::Channel { channel } | Place::Thread { channel, .. } => {
                format!("there is no chat channel {channel}")
            }
            Place::Resource { .. } | Place::Part { .. } => {
                format!("there is nothing to talk about at {}", place.words())
            }
        }));
    }
    let Some(root) = place.root() else {
        return Ok(());
    };
    let channel = place.words();
    let opened = crate::messages::said_at(ctx, agent.number, &resource, root);
    let is_root = opened.is_some_and(|said| said.thread().is_none());
    if !is_root {
        return Err(not_found(format!(
            "message {root} is no thread's first message in {channel}: read the thread and use its root message"
        )));
    }
    Ok(())
}

fn whole(ctx: &ExecCtx, id: u64, first: u64) -> Result<Vec<Frame>, Error> {
    let every = FRAMES.prefix_of(&id);
    let range = Range::new(FRAMES.key(&(id, first)), every.end);
    FRAMES.walk(ctx, range)?.frames().collect()
}

fn answered(frames: &[Frame]) -> usize {
    let back: Vec<&str> = frames
        .iter()
        .filter_map(|frame| frame.body.ends())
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
        #[allow(deprecated)]
        Body::Post { .. }
        | Body::Light { .. }
        | Body::Refused { .. }
        | Body::Result { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Notice { .. }
        | Body::Heard { .. }
        | Body::Harness { .. }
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
        if READ_LATER.has(ctx, &(from.id, frame.seq)) {
            READ_LATER.insert(ctx, &(row.id, frame.seq));
        }
        crate::refusals::copied(ctx, from.id, row.id, frame.seq);
        crate::stream_ends::copied(ctx, from.id, row.id, &frame.body)?;
        if let Some(lane) = LANES.get(ctx, &(from.id, frame.seq))? {
            LANES.put(ctx, &(row.id, frame.seq), &lane);
        }
        if let Some(answerer) = ANSWERED.get(ctx, &(from.id, frame.seq))? {
            ANSWERED.put(ctx, &(row.id, frame.seq), &answerer);
        }
    }
    crate::moments::copied(ctx, row, &frames)?;
    crate::private_work::copied(ctx, from.id, row, &frames)?;
    FRAMES.settle(ctx, row.id, cut)?;
    crate::pictures::forked(ctx, from.id, row.id, &frames)?;
    crate::asked_with::copied(ctx, from.id, row.id, cut)?;
    let inputs = frames.iter().filter(|frame| frame.body.input());
    if let Some(topic) = TOPICS.get(ctx, &from.id)? {
        TOPICS.put(ctx, &row.id, &topic);
    }
    if let Some(asked) = ASKED_IN.get(ctx, &from.id)? {
        ASKED_IN.put(ctx, &row.id, &asked);
    }
    let turned = frames.iter().rev().find_map(|frame| {
        let Body::Turn { stop, .. } = &frame.body else {
            return None;
        };
        Some((frame, *stop))
    });
    if let Some((turn, _)) = turned {
        crate::state::LAST_TURNS.put(ctx, &row.id, &turn.height);
    }
    let summary = from.summary.filter(|seq| *seq <= cut);
    row.frames = cut;
    let asked = inputs
        .map(|frame| frame.seq)
        .rfind(|seq| *seq <= from.last_input);
    row.last_input = asked.unwrap_or(0);
    row.seen = from.seen.min(cut);
    let kept_whole = cut == from.frames;
    let last_input = row.last_input;
    let answers_it = turned.filter(|(turn, _)| turn.seq > last_input);
    row.last_stop = match kept_whole {
        true => from.last_stop,
        false => answers_it.map(|(_, stop)| stop),
    };
    row.summary = summary;
    row.base = summary.map_or(1, |_| from.base);
    row.tail_from = row.base;
    row.context = from.context;
    row.last_height = ctx.env().height;
    row.last_time = ctx.env().time;
    Ok(())
}
