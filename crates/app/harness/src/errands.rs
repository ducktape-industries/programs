//! Words a conversation writes for a place where another of its agent's talks. In a room where people
//! talk an agent speaks with one voice, that of the conversation which hears what is said there, so that
//! whoever answers it is answered by one that knows the talk. What any other writes for that room is not
//! posted: it goes to that one whole, owed as an answer is (`owed::to_say`), which says it there as its
//! own. So do words for a thread anywhere else that is another conversation's.
//!
//! An agent that keeps one conversation has one voice as it is, but for its encrypted talks (`talks`): what
//! one of those writes for a room goes to the conversation that talks there as well, so nobody there waits
//! for an app of its person, nor talks with one that knows what that person said. A room of agents alone (`audience.rs`)
//! and one its settings name in `also_posts_in` take posts from each of them. So does the room of an
//! encrypted talk, which says something only while an app of its person is open: what others
//! say there would wait for that, and stands there in the clear at once.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx, wrong_state};
use messaging_trait::{
    Address, Block, Op as Asked, Resource, Said as Words, notice_text, typed_text,
};
use rooms_trait::ROOM;
use serde_json::{Value, json};

use crate::audience::people_talk_in;
use crate::state::THREADS;
use crate::threads::lasting;
use crate::tools::Write;
use crate::tools::deeds::{Deeds, Said};
use crate::{Body, HarnessNotice, Place, conversations, speaks};

pub(crate) struct Errand {
    /// Its thread's root stands in the anchor, as in every address of a thread here.
    pub(crate) at: Address,
    pub(crate) message_id: String,
    pub(crate) text: String,
}

pub(crate) struct Parted {
    pub(crate) own: Vec<Write>,
    /// What each of its own does.
    pub(crate) does: Vec<Deeds>,
    pub(crate) errands: Vec<Errand>,
}

pub(crate) fn parted(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    writes: Vec<Write>,
) -> Result<Parted, Error> {
    let mut parted = Parted {
        own: Vec::new(),
        does: Vec::new(),
        errands: Vec::new(),
    };
    let each = Deeds::of_each(ctx, &writes)?;
    for (write, does) in writes.into_iter().zip(each) {
        match of(ctx, agent, writer, &write, &does)? {
            Some(errand) => parted.errands.push(errand),
            None => {
                parted.own.push(write);
                parted.does.push(does);
            }
        }
    }
    Ok(parted)
}

pub(crate) fn of(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    write: &Write,
    does: &Deeds,
) -> Result<Option<Errand>, Error> {
    let Some(said) = does.says_now() else {
        return Ok(None);
    };
    let Some(at) = goes_to(ctx, agent, writer, &said)? else {
        return Ok(None);
    };
    Ok(Some(Errand {
        at,
        message_id: said.message_id.to_owned(),
        text: words_of(ctx, write)?,
    }))
}

/// The place another conversation is to say these words for, where they aren't the writer's to say.
pub(crate) fn goes_to(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    said: &Said<'_>,
) -> Result<Option<Address>, Error> {
    let at = conversations::in_its_thread(ctx, agent, said.at.clone())?;
    for_another_at(ctx, agent, writer, at, said.links)
}

/// Whether what a conversation writes for a place is another's to say there.
pub(crate) fn is_anothers(ctx: &QueryCtx, writer: u64, place: &Place) -> Result<bool, Error> {
    let Some(one) = lasting(ctx, writer)? else {
        return Ok(false);
    };
    let at = place.thread_address(place.root());
    let at = conversations::in_its_thread(ctx, one.agent, at)?;
    Ok(for_another_at(ctx, one.agent, writer, at, &[])?.is_some())
}

/// Words said at the top level that link a buried thread are for whoever has that thread.
fn for_another_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    at: Address,
    links: &[String],
) -> Result<Option<Address>, Error> {
    let is_a_talks = crate::talks::is_talk(ctx, writer);
    if !is_a_talks && !speaks::keeps_many(ctx, agent)? {
        return Ok(None);
    }
    if at.resource.kind != ROOM {
        let has = speaks::another_has(ctx, agent, writer, &at)?;
        return Ok(has.map(|_| at));
    }
    if crate::talks::standing_at(ctx, agent, &at.resource)?.is_some() {
        return Ok(None);
    }
    if talks_at(ctx, agent, writer, &at)? || conversations::also_posts_in(ctx, agent, &at)? {
        return Ok(None);
    }
    let buried = crate::buried::spoken_for(ctx, agent, &at, links, None);
    for thread in &buried {
        if talks_at(ctx, agent, writer, thread)? {
            return Ok(None);
        }
    }
    let one_voice = people_talk_in(ctx, &at.resource);
    Ok(one_voice.then(|| buried.into_iter().next().unwrap_or(at)))
}

/// Whether what is said at a place reaches this conversation of its agent, or the one that took over
/// from it. Of an agent that keeps each thread apart, one that talks with people begins a thread itself.
pub(crate) fn talks_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    writer: u64,
    at: &Address,
) -> Result<bool, Error> {
    let Some(talks) = conversations::talking_at(ctx, agent, at)? else {
        let begins_one = crate::whole_turns::keeps_threads_apart(ctx, agent)?;
        return Ok(begins_one && speaks::is_for_people(ctx, writer)?);
    };
    speaks::is_the_writers(ctx, writer, &talks)
}

/// The rooms people talk in, each asked about once.
#[derive(Default)]
pub(crate) struct Rooms(Vec<(Resource, bool)>);

impl Rooms {
    pub(crate) fn people_talk_in(&mut self, ctx: &QueryCtx, room: &Resource) -> bool {
        if let Some((_, known)) = self.0.iter().find(|(known, _)| known == room) {
            return *known;
        }
        let talk = people_talk_in(ctx, room);
        self.0.push((room.clone(), talk));
        talk
    }
}

/// What an op says, for another conversation to say it.
fn words_of(ctx: &QueryCtx, write: &Write) -> Result<String, Error> {
    let asked = deeds_trait::by_trait::<Asked>(ctx, &write.target, &write.payload)?;
    let Some(Asked::Post(post)) = asked else {
        return Err(wrong_state(
            "nothing was sent: another conversation of yours says what is said there, and what this op \
             says can't be read to hand it on. Write it with the tool `post`, which can",
        ));
    };
    let blocks = match post.said {
        Words::Blocks(blocks) => blocks,
        Words::Notice { notice, text, .. } => {
            let below = messaging_trait::parse_message(&text.unwrap_or_default());
            [vec![Block::Notice(notice)], below].concat()
        }
    };
    Ok(whole(&blocks))
}

/// The message in Markdown, as `post` takes it, with what it carries beside its text.
fn whole(blocks: &[Block]) -> String {
    let mut notices = Vec::new();
    let mut attachments = Vec::new();
    let mut citations = Vec::new();
    for block in blocks {
        match block {
            Block::Notice(notice) => notices.push(notice_text(notice)),
            Block::Attachment(file) => attachments.push(json!({
                "path": file.path,
                "snapshot": abi::hex(&file.snapshot),
                "content_type": file.content_type,
            })),
            Block::Citations(cited) => citations.extend(cited),
            Block::Paragraph(_)
            | Block::Code { .. }
            | Block::Quote(_)
            | Block::Divider
            | Block::Details { .. } => {}
        }
    }
    let typed = typed_text(blocks).trim().to_owned();
    let mut parts: Vec<String> = notices.into_iter().chain([typed]).collect();
    parts.retain(|part| !part.is_empty());
    let mut beside = |name: &str, said: Value| parts.push(format!("{name}: {said}"));
    if !attachments.is_empty() {
        beside("attachments", attachments.into());
    }
    if !citations.is_empty() {
        beside("citations", json!(citations));
    }
    parts.join("\n\n")
}

/// Hands each to whoever talks where it goes, and answers what the writer is told of it.
pub(crate) fn hand(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    errands: Vec<Errand>,
) -> Result<Vec<HarnessNotice>, Error> {
    let mut told = Vec::new();
    for errand in errands {
        let place = Place::of(errand.at.clone(), errand.at.thread());
        let to = crate::owed::to_say(ctx, agent, writer, errand)?;
        told.push(HarnessNotice::HandedOn { to, place });
    }
    Ok(told)
}

/// Tells the conversation whose turn wrote them where its words went, whether it goes on or rests.
pub(crate) fn hand_from_its_turn(
    ctx: &ExecCtx,
    agent: AccountNumber,
    writer: u64,
    errands: Vec<Errand>,
) -> Result<(), Error> {
    for notice in hand(ctx, agent, writer, errands)? {
        let mut row = crate::agents::thread(ctx, writer)?;
        crate::turns::say(ctx, &mut row, Body::Harness { notice })?;
        THREADS.put(ctx, &row.id, &row);
    }
    Ok(())
}

/// What an op that was handed on instead of sent answers whoever sent it from outside a turn.
pub(crate) fn answer(notices: Vec<HarnessNotice>) -> Value {
    let words = notices.into_iter().map(|notice| {
        let body = Body::Harness { notice };
        body.text()
    });
    let words: Vec<String> = words.collect();
    json!({ "ok": true, "handed_on": words.join("\n") })
}
