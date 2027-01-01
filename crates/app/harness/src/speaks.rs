//! Whose a thread is: the conversation of an agent bound to it, else the first open one that wrote
//! there, hears what is said there and alone passes it on. What another one writes for it is handed to
//! it (`errands.rs`). Where that one may post there itself, or says it above a buried thread, it hears
//! the post as `HarnessNotice::SaidByAnother`.
use std::collections::BTreeSet;

use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, wrong_state};
use messaging_trait::{Address, Message, Resource};
use rooms_trait::ROOM;
use store::Map;

use crate::agents::running;
use crate::audience::{another_network_reads, people_talk_in};
use crate::conversations::{self, bound_at, heir, keeps_one_for};
use crate::state::{POST_ORIGINS, THREADS};
use crate::threads::lasting;
use crate::{Body, HarnessNotice, Op, Place, ThreadRow};

/// The first conversation of the agent to write in a thread, by the thread's place, until none of its
/// line is open and another writes there. Its rows are named for what they said before: who wrote last.
pub(crate) const SPEAKS: Map<(AccountNumber, String), u64> = Map::new("spoke-last/");

fn key_of(thread: &Address) -> String {
    Place::of(thread.clone(), thread.thread()).key()
}

/// What a post at the top level of a whole resource says is in no thread.
fn is_a_thread(at: &Address) -> bool {
    !at.anchor.is_empty()
}

pub(crate) fn wrote(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    said: &Message,
) -> Result<(), Error> {
    let at = crate::posted::beside(said);
    if !is_a_thread(&at) {
        return Ok(());
    }
    let key = (agent, key_of(&at));
    if first_open(ctx, &key)?.is_none() {
        SPEAKS.put(ctx, &key, &writer);
    }
    Ok(())
}

fn first_open(ctx: &QueryCtx, key: &(AccountNumber, String)) -> Result<Option<ThreadRow>, Error> {
    let Some(id) = SPEAKS.get(ctx, key)? else {
        return Ok(None);
    };
    let first = match THREADS.get(ctx, &id)?.filter(|row| !row.closed) {
        Some(row) => Some(row),
        None => heir(ctx, id)?,
    };
    match first {
        Some(row) if may_have(ctx, &row, &key.1)? => Ok(Some(row)),
        Some(_) | None => Ok(None),
    }
}

/// Whether a thread this conversation wrote in first is still its own. One of a room where people talk is
/// not, where it was opened for something else, though agents alone sat there as it wrote.
fn may_have(ctx: &QueryCtx, row: &ThreadRow, thread: &str) -> Result<bool, Error> {
    let Some(place) = Place::of_key(thread).filter(is_a_room) else {
        return Ok(true);
    };
    let room = place.resource();
    Ok(talks_in(ctx, row.id, &room)?
        || !people_talk_in(ctx, &room)
        || conversations::also_posts_in(ctx, row.agent, &place.thread_address(place.root()))?)
}

/// Whether an agent has another conversation than its current one for what is said at a place.
pub(crate) fn keeps_many(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Resource,
) -> Result<bool, Error> {
    Ok(running(ctx, agent)?.is_some_and(|agent| !keeps_one_for(ctx, &agent, at)))
}

/// The open conversation that spoke first at a place, by the place's key.
pub(crate) fn at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    place: &str,
) -> Result<Option<ThreadRow>, Error> {
    let Some(first) = first_open(ctx, &(agent, place.to_owned()))? else {
        return Ok(None);
    };
    let Some(at) = Place::of_key(place) else {
        return Ok(None);
    };
    Ok(keeps_many(ctx, agent, &at.resource())?.then_some(first))
}

/// The open conversation a thread belongs to.
pub(crate) fn having(
    ctx: &QueryCtx,
    agent: AccountNumber,
    thread: &Address,
) -> Result<Option<ThreadRow>, Error> {
    if !is_a_thread(thread) {
        return Ok(None);
    }
    let Some(has) = holding(ctx, agent, thread)? else {
        return Ok(None);
    };
    Ok(keeps_many(ctx, agent, &thread.resource)?.then_some(has))
}

/// The open conversation a place belongs to: the one bound there, else, in a thread, the first that
/// wrote there.
pub(crate) fn holding(
    ctx: &QueryCtx,
    agent: AccountNumber,
    at: &Address,
) -> Result<Option<ThreadRow>, Error> {
    let key = key_of(at);
    if let Some((bound, _)) = bound_at(ctx, agent, std::slice::from_ref(&key))? {
        return Ok(Some(bound));
    }
    match is_a_thread(at) {
        true => first_open(ctx, &(agent, key)),
        false => Ok(None),
    }
}

/// A thread passed on to a conversation is that one's as if it had written there first.
pub(crate) fn passed_on(ctx: &ExecCtx, to: &ThreadRow, at: &Address) {
    if is_a_thread(at) {
        SPEAKS.put(ctx, &(to.agent, key_of(at)), &to.id);
    }
}

/// The open conversation a thread belongs to, where that is another than the one that writes.
pub(crate) fn another_has(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    thread: &Address,
) -> Result<Option<ThreadRow>, Error> {
    let has = having(ctx, agent, thread)?;
    not_the_writers(ctx, writer, has)
}

fn not_the_writers(
    ctx: &QueryCtx,
    writer: u64,
    has: Option<ThreadRow>,
) -> Result<Option<ThreadRow>, Error> {
    let Some(has) = has else {
        return Ok(None);
    };
    Ok((!is_the_writers(ctx, writer, &has)?).then_some(has))
}

pub(crate) fn is_the_writers(ctx: &QueryCtx, writer: u64, row: &ThreadRow) -> Result<bool, Error> {
    Ok(row.id == writer || heir(ctx, writer)?.is_some_and(|to| to.id == row.id))
}

pub(crate) fn taking_refused(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    target: &str,
    payload: &[u8],
) -> Result<(), Error> {
    let is_to_harness = ctx.same_program(target, &ctx.env().program)?;
    let Some(op) = is_to_harness
        .then(|| abi::decode::<Op>(payload).ok())
        .flatten()
    else {
        return Ok(());
    };
    if let Some((target, payload)) = op.books() {
        return taking_refused(ctx, agent, writer, target, payload);
    }
    let takes_from_whoever_is_bound = matches!(op, Op::Bind { .. } | Op::OpenWork { .. });
    let (of, to, place) = match op {
        Op::Bind { thread, place } => match lasting(ctx, thread)? {
            Some(one) => (one.agent, Some(thread), place),
            None => return Ok(()),
        },
        Op::OpenThread { agent: of, place } => (of, None, place),
        Op::OpenWork { place, .. } => (agent, None, place),
        _ => return Ok(()),
    };
    if of != agent {
        return Ok(());
    }
    let place = crate::place_names::place(ctx, place)?;
    let at = place.thread_address(place.root());
    if !keeps_many(ctx, agent, &at.resource)? {
        return Ok(());
    }
    let one_voice = people_talk_in(ctx, &at.resource);
    let has = match (one_voice, takes_from_whoever_is_bound) {
        (true, _) => conversations::talking_at(ctx, agent, &at)?,
        (false, true) => holding(ctx, agent, &at)?,
        (false, false) => having(ctx, agent, &at)?,
    };
    let goes_to_whoever_has_it = to.is_some() && to == has.as_ref().map(|has| has.id);
    if goes_to_whoever_has_it {
        return Ok(());
    }
    if let Some(has) = not_the_writers(ctx, writer, has)? {
        return Err(wrong_state(format!(
            "nothing was sent: {} belongs to your {}, and whoever writes there is talking with that \
             one, so it alone passes that place on, by the same op. {}",
            place.words(),
            has.title,
            conversations::handing(writer, has.id)
        )));
    }
    match to {
        Some(to) if one_voice && place.root().is_some() => {
            stays_with_the_rooms(ctx, to, &place, &at.resource)
        }
        Some(_) | None => Ok(()),
    }
}

/// Refuses a thread of a room where people talk to a conversation opened for something else, which would
/// be a second one to talk with there, unless it talks in that room already. A room is passed on whole.
fn stays_with_the_rooms(
    ctx: &QueryCtx,
    to: u64,
    place: &Place,
    room: &Resource,
) -> Result<(), Error> {
    let Some(opened_for) = opened_for(ctx, to)? else {
        return Ok(());
    };
    match talks_in(ctx, to, room)? {
        true => Ok(()),
        false => Err(wrong_state(format!(
            "nothing was sent: conversation {to} was opened for {}, and people talk with one \
             conversation of yours in a room, so {} stays with the one that talks in that room. What \
             conversation {to} posts there reaches that one by itself, which posts it",
            opened_for.words(),
            place.words()
        ))),
    }
}

/// What a conversation was opened for, whether or not it is open still.
pub(crate) fn opened_for(ctx: &QueryCtx, id: u64) -> Result<Option<Place>, Error> {
    let one = lasting(ctx, id)?;
    Ok(one.and_then(|one| crate::channels::opened_bound(&one.place, &one.title)))
}

fn is_a_room(place: &Place) -> bool {
    place.resource().kind == ROOM
}

/// Whether a conversation was opened to talk in a room, or for nothing of its own, as an agent's current
/// one is.
pub(crate) fn is_for_people(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(opened_for(ctx, id)?.is_none_or(|opened_for| is_a_room(&opened_for)))
}

/// Whether a conversation may be the one people talk with in this room. One bound to a thread of it has that
/// thread by its binding, and no other. Where another network reads, only one bound to that very room may.
fn talks_in(ctx: &QueryCtx, id: u64, room: &Resource) -> Result<bool, Error> {
    let is_the_room = |its: &Place| its.root().is_none() && its.resource() == *room;
    let opened_for_it = match another_network_reads(ctx, room) {
        true => opened_for(ctx, id)?.is_some_and(|its| is_the_room(&its)),
        false => is_for_people(ctx, id)?,
    };
    if opened_for_it {
        return Ok(true);
    }
    let its_places = conversations::also(ctx, id)?;
    Ok(its_places.iter().any(is_the_room))
}

/// The posts a conversation sends, by any way it has to send them, known as its own from before they
/// go out: whoever hears one then reads which conversation wrote it (`POST_ORIGINS`).
pub(crate) struct Sending {
    agent: AccountNumber,
    writer: u64,
    posts: Vec<String>,
}

impl Sending {
    /// An id that has an origin is a message's already, so the op that names it again is refused.
    pub(crate) fn begun(
        ctx: &ExecCtx,
        agent: AccountNumber,
        writer: u64,
        call: &str,
        mut posts: Vec<String>,
    ) -> Sending {
        posts.retain(|message_id| !POST_ORIGINS.has(ctx, message_id));
        for message_id in &posts {
            POST_ORIGINS.put(ctx, message_id, &(writer, call.to_owned()));
        }
        Sending {
            agent,
            writer,
            posts,
        }
    }

    pub(crate) fn refused(self, ctx: &ExecCtx) {
        for message_id in &self.posts {
            POST_ORIGINS.remove(ctx, message_id);
        }
    }

    pub(crate) fn stands(self, ctx: &ExecCtx) {
        for message_id in &self.posts {
            let Ok(Some(said)) = crate::messages::said_to(ctx, self.agent, message_id) else {
                continue;
            };
            let _ = wrote(ctx, self.agent, self.writer, &said);
            let _ = crate::public_activity::posted(ctx, self.writer, &said);
            let _ = self.heard_by_whoever_has_it(ctx, &said);
        }
    }

    fn heard_by_whoever_has_it(&self, ctx: &ExecCtx, said: &Message) -> Result<(), Error> {
        let opened_for = opened_for(ctx, self.writer)?;
        for (thread, mut has) in self.whose(ctx, said)? {
            let notice = HarnessNotice::SaidByAnother {
                conversation: self.writer,
                opened_for: opened_for.clone(),
                place: Place::of(thread.clone(), thread.thread()),
                seq: said.seq,
                text: heard_text::text_read_alone(ctx, &said.blocks),
            };
            crate::turns::say(ctx, &mut has, Body::Harness { notice })?;
            THREADS.put(ctx, &has.id, &has);
        }
        Ok(())
    }

    /// The other conversations that have a thread the post is for. An encrypted talk has all of its place,
    /// since what its person answers there goes to it alone.
    fn whose(&self, ctx: &ExecCtx, said: &Message) -> Result<Vec<(Address, ThreadRow)>, Error> {
        let resource = &said.at.resource;
        if let Some(talk) = crate::talks::standing_at(ctx, self.agent, resource)? {
            let talk = not_the_writers(ctx, self.writer, Some(talk))?;
            let at = Address::of(resource.clone());
            return Ok(talk.map(|talk| (at, talk)).into_iter().collect());
        }
        let mut threads = crate::posted::buried_threads(ctx, self.agent, said);
        threads.push(crate::posted::beside(said));
        let mut heard_by = BTreeSet::new();
        let mut whose = Vec::new();
        for thread in threads {
            let has = another_has(ctx, self.agent, self.writer, &thread)?;
            let has = has.filter(|has| heard_by.insert(has.id));
            whose.extend(has.map(|has| (thread, has)));
        }
        Ok(whose)
    }
}
