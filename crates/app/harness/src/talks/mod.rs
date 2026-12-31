//! An encrypted direct conversation of one person and one agent (a talk), which its turns work as any
//! other. Its words stand encrypted on the chain, and no computer has a key to them: an app of the
//! person's opens them for the computer that answers, past the chain, which has them until nothing goes on
//! in the talk any more (`sealed-asks`, `held`). So a request of a talk waits for such an app
//! only where no computer has its words, and where the person did not just write, a notice asks them to
//! open one (`news`). What the agent looks up goes the same way (`looked`), and what it does stands open as
//! anywhere (`offered`). The text a turn ends on is
//! its answer, which goes to the talk and nowhere else (light.rs). What would end a conversation that
//! holds the person's notes is refused (`stays`).
use ::program::within::filled_by;
use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, unauthorized, wrong_state};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::{Address, Message, Resource};
use pending_trait::Delivery;
use sealed_answers_trait::{AgentWords, Kept};
use sealed_asks_trait::Own;
use sealed_talk_trait::{NotAnswered, SealedTalk};
use store::Map;

use crate::agents::{self, Agent, harnessed_agent, running, thread};
use crate::conversations::binding;
use crate::model_program;
use crate::sight::Sight;
use crate::state::{BOUND, MODEL_KEPT};
use crate::{Place, ThreadRow};

mod held;
mod looked;
mod news;
mod offered;
mod said;
mod shown;

pub(crate) use held::lets_go;
pub(crate) use looked::{found, look_up};
pub(crate) use news::{asked, came_to_nothing, is_here, rested, words};
pub(crate) use offered::{
    OFFERED, answered_here, conversation_words, is_its_own, light_conversation_words, light_manual,
    manual, offers, tools,
};
pub(crate) use said::{
    TOO_MUCH, attached_after, files_left_out, of_others, tell_notes, tells_notes_anew,
};
pub(crate) use shown::{hide_body, hide_input, without_sealed};

pub(crate) const TALKS: Map<u64, TalkRow> = Map::new("talk/");

pub(crate) const TOLD_BY_NOBODY: &str = "the agent's settings name a provider that answers no encrypted conversation: whoever manages it chooses another";

/// What is kept of a talk beside its conversation: whom it is with, the agent's notes, `untold` where the
/// agent has them in its context no more or they changed by another hand than its own, whether the person
/// did anything here since it last rested, whether they are asked to open an app for what it has to tell
/// them, and whether it was `silent` on their newest message. It outlasts the conversation, whose frames are read as a talk's for good.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct TalkRow {
    person: AccountNumber,
    notes: Option<String>,
    untold: bool,
    is_here: bool,
    has_news: bool,
    silent: bool,
}

pub(crate) fn is_talk(ctx: &QueryCtx, id: u64) -> bool {
    TALKS.has(ctx, &id)
}

pub(crate) fn person(ctx: &QueryCtx, id: u64) -> Result<Option<AccountNumber>, Error> {
    Ok(TALKS.get(ctx, &id)?.map(|talk| talk.person))
}

pub(crate) fn stays(ctx: &QueryCtx, id: u64) -> Result<(), Error> {
    if !is_talk(ctx, id) {
        return Ok(());
    }
    Err(wrong_state(format!(
        "conversation {id} is encrypted between one person and their agent, and holds the notes kept for them: it stays in its place, and closes only once the agent is gone"
    )))
}

fn at(resource: Resource) -> Place {
    Place::of(Address::of(resource), None)
}

/// The talk that stands at a resource, by harness's spelling of it.
fn standing(ctx: &QueryCtx, agent: AccountNumber, at: &Place) -> Result<Option<u64>, Error> {
    let bound = BOUND
        .get(ctx, &(agent, at.key()))?
        .map(|bound| bound.thread);
    Ok(bound.filter(|id| is_talk(ctx, *id)))
}

/// The talk of an agent that stands at a resource as its program names it.
pub(crate) fn standing_at(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: &Resource,
) -> Result<Option<ThreadRow>, Error> {
    let id = standing(ctx, agent, &at(resource.clone()))?;
    id.map(|id| thread(ctx, id)).transpose()
}

/// What a talk hears: its conversation, the place of it, and the words as they stand encrypted.
pub(crate) struct Heard {
    pub(crate) by: ThreadRow,
    pub(crate) at: String,
    pub(crate) words: String,
}

/// Hears what the person of a talk said, whose first such words open its conversation, in the place of
/// what was bound there: that one's frames are open to read, and it may be bound to other places too. None
/// for anything else. Whoever keeps the conversations is asked, since anybody may write a text that reads
/// as encrypted.
pub(crate) fn hears(ctx: &ExecCtx, agent: &Agent, said: &Message) -> Result<Option<Heard>, Error> {
    let is_encrypted_there = said.place.as_ref().is_some_and(|place| place.sealed);
    if !is_encrypted_there {
        return Ok(None);
    }
    let resource = &said.at.resource;
    let page = (said.seq.saturating_sub(1), 1);
    let words = crate::messages::agent_words(ctx, agent.number, resource, page)?;
    let Some(words) = words.filter(|words| words.agent == agent.number) else {
        return Ok(None);
    };
    let person = Principal::Account(words.person);
    let word = words.said.into_iter().find(|word| word.seq == said.seq);
    let Some(Kept::Sealed(text)) = word
        .filter(|word| word.author == person)
        .map(|word| word.words)
    else {
        return Ok(None);
    };
    let at = at(resource.clone());
    let key = at.key();
    let by = match standing(ctx, agent.number, &at)? {
        Some(id) => thread(ctx, id)?,
        None => opened(ctx, agent, at, words.person)?,
    };
    is_here(ctx, by.id, words.person)?;
    held::hears_more(ctx, &by, &text)?;
    Ok(Some(Heard {
        by,
        at: key,
        words: text,
    }))
}

fn opened(
    ctx: &ExecCtx,
    agent: &Agent,
    at: Place,
    person: AccountNumber,
) -> Result<ThreadRow, Error> {
    let row = crate::conversations::opened_apart(ctx, agent, at)?;
    let talk = TalkRow {
        person,
        notes: None,
        untold: false,
        is_here: false,
        has_news: false,
        silent: false,
    };
    TALKS.put(ctx, &row.id, &talk);
    Ok(row)
}

/// Whose words a request of a talk carries, and what the parts of its answer go by: the conversation, and
/// in it the call that posts it, that looks something up, or the summary.
fn own_as(ctx: &QueryCtx, thread: &ThreadRow, called: &str) -> Result<Option<Own>, Error> {
    let Some(talk) = TALKS.get(ctx, &thread.id)? else {
        return Ok(None);
    };
    let (id, agent) = (thread.id, thread.agent);
    let place = binding(ctx, thread)?.ok_or_else(|| {
        wrong_state(format!(
            "conversation {id} is encrypted and left its place, so nobody's app opens it any more"
        ))
    })?;
    let named = called
        .chars()
        .map(|letter| match sealed_words::is_plain(letter) {
            true => letter,
            false => '-',
        });
    let called: String = named.collect();
    Ok(Some(Own {
        person: talk.person,
        agent,
        of: crate::place_names::now_named(ctx, &place.resource())?,
        talk: id.to_string(),
        item: format!("{agent}/{id}/{called}"),
        readable: offered::readable(ctx, id)?,
    }))
}

/// The same of a turn asked now, whose text the person hears under the message it becomes.
pub(crate) fn own_turn(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<Own>, Error> {
    own_as(ctx, thread, &crate::light::answer_call(thread.frames))
}

pub(crate) fn own_summary(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<Own>, Error> {
    own_as(ctx, thread, &format!("summary-{}", thread.frames))
}

/// Whether an answer of a talk that no call posts yet may still come: nothing else is told of one, since no
/// words of it land before the whole.
pub(crate) fn is_answering(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(is_talk(ctx, id) && !crate::resting::rests(ctx, &thread(ctx, id)?)?)
}

/// The talk as its program names it, where that program takes a name for it encrypted.
pub(crate) fn takes_a_name(ctx: &QueryCtx, id: u64) -> Result<Option<Resource>, Error> {
    let place = match is_talk(ctx, id) {
        true => binding(ctx, &thread(ctx, id)?)?,
        false => None,
    };
    let Some(place) = place else {
        return Ok(None);
    };
    let at = crate::place_names::now_named(ctx, &place.resource())?;
    let Some(program) = filled_by::<questions_trait::Op>(ctx).filter(|name| name == &at.program)
    else {
        return Ok(None);
    };
    let titles = sealed_questions_trait::Query::LocalTitles {
        paths: Vec::new(),
        page: sealed_questions_trait::PageRequest::first(1),
    };
    let answered =
        ::program::within::asked_of::<sealed_questions_trait::Op>(ctx, program, &titles)?;
    Ok(matches!(
        answered,
        Some(sealed_questions_trait::Reply::LocalTitles(_))
    )
    .then_some(at))
}

/// How a talk's one open request is delivered: whole, and by a name it is withdrawn with.
pub(crate) fn delivered(ctx: &QueryCtx, id: u64) -> Option<Delivery> {
    is_talk(ctx, id).then(|| Delivery::Named {
        name: abi::encode(&("talk", id)),
    })
}

pub(crate) fn closed(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    OFFERED.remove(ctx, &id);
    let Some(mut talk) = TALKS.get(ctx, &id)? else {
        return Ok(());
    };
    news::over(ctx, id, &mut talk)?;
    talk.notes = None;
    TALKS.put(ctx, &id, &talk);
    lets_go(ctx, &thread(ctx, id)?)
}

/// The agent ended its turn on no words for the person's message, asked once more too.
pub(crate) fn ended_silent(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if let Some(mut talk) = TALKS.get(ctx, &id)? {
        talk.silent = true;
        TALKS.put(ctx, &id, &talk);
    }
    Ok(())
}

fn as_it_stands(
    ctx: &QueryCtx,
    reader: AccountNumber,
    resource: &Resource,
) -> Result<Option<AgentWords>, Error> {
    crate::messages::agent_words(ctx, reader, resource, (u64::MAX, 1))
}

/// The conversation harness keeps for the talk at a place, for its person alone; none before the agent
/// heard anything there.
pub(crate) fn of_its_person(ctx: &ExecCtx, resource: Resource) -> Result<Option<u64>, Error> {
    let person = ctx.sender_account()?;
    let resource = crate::place_names::resource(ctx, resource)?;
    let words = as_it_stands(ctx, person, &resource)?.ok_or_else(|| {
        wrong_state(format!(
            "{} is no encrypted conversation of one person and one agent",
            resource.key()
        ))
    })?;
    if words.person != person {
        return Err(unauthorized(format!(
            "it is account {}'s own conversation with its agent, so nobody else does that there",
            words.person
        )));
    }
    standing(ctx, words.agent, &at(resource))
}

pub(crate) fn clear_notes(ctx: &ExecCtx, resource: Resource) -> Result<(), Error> {
    let Some(id) = of_its_person(ctx, resource)? else {
        return Ok(());
    };
    let Some(mut talk) = TALKS.get(ctx, &id)? else {
        return Ok(());
    };
    if talk.notes.take().is_some() {
        talk.untold = true;
        TALKS.put(ctx, &id, &talk);
    }
    Ok(())
}

fn provider_of(ctx: &QueryCtx, agent: &Agent, id: Option<u64>) -> Result<Option<String>, Error> {
    let kept = match id {
        Some(id) => MODEL_KEPT.get(ctx, &id)?,
        None => None,
    };
    let kept = kept.map(|kept| kept.provider);
    Ok(kept.or_else(|| agents::provider(ctx, &agent.path)))
}

/// Whether an agent of that provider can answer what is encrypted: a program here has keys made, and the
/// one that takes the agent's turns hears words from an app.
fn answers(ctx: &QueryCtx, provider: &str) -> Result<bool, Error> {
    let has_keys = ctx.env().roles.get(encryption_role::ROLE).is_some();
    Ok(has_keys && model_program::answers_own(ctx, provider)?)
}

/// How the agent stands in a direct conversation, or would in one that is not opened yet. None where it
/// can answer nothing encrypted there, so that nobody encrypts for it.
pub(crate) fn read(
    ctx: &QueryCtx,
    sight: &Sight,
    number: AccountNumber,
    resource: Option<Resource>,
) -> Result<Option<SealedTalk>, Error> {
    let resource = match resource {
        Some(resource) => Some(crate::place_names::resource(ctx, resource)?),
        None => None,
    };
    let may_read = resource
        .as_ref()
        .is_none_or(|resource| sight.may_read(resource));
    let Some(agent) = harnessed_agent(ctx, number)?.filter(|_| may_read) else {
        return Ok(None);
    };
    let id = match &resource {
        Some(resource) => standing(ctx, number, &at(resource.clone()))?,
        None => None,
    };
    let talk = match id {
        Some(id) => TALKS.get(ctx, &id)?,
        None => None,
    };
    let provider = provider_of(ctx, &agent, id)?.unwrap_or_default();
    if talk.is_none() && !answers(ctx, &provider)? {
        return Ok(None);
    }
    let person = match (&talk, &resource) {
        (Some(talk), _) => Some(talk.person),
        (None, Some(resource)) => as_it_stands(ctx, number, resource)?.map(|words| words.person),
        (None, None) => None,
    };
    let person = person.or_else(|| sight.reader().filter(|reader| *reader != number));
    let computers = match person {
        Some(person) => model_program::own_answered_on(ctx, &provider, (person, number))?,
        None => Vec::new(),
    };
    Ok(Some(SealedTalk {
        agent: number,
        provider: model_program::called(ctx, &provider),
        computers,
        notes: talk.and_then(|talk| talk.notes),
        stopped: not_answered(ctx, number, person, id)?,
        feed: match id {
            Some(id) => crate::heard_live::of_a_talk(ctx, id)?,
            None => None,
        },
    }))
}

/// Whether the model has what it failed at before it, rather than waits to be asked or for an account.
fn is_asked_anew(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(is_answering(ctx, id)? && crate::provider_waits::waits(ctx, &[id])?.is_empty())
}

fn not_answered(
    ctx: &QueryCtx,
    agent: AccountNumber,
    person: Option<AccountNumber>,
    id: Option<u64>,
) -> Result<Option<NotAnswered>, Error> {
    if running(ctx, agent)?.is_none() {
        return Ok(Some(NotAnswered::Paused));
    }
    let is_heard = match person {
        Some(person) => agents::answers(ctx, agent, &Principal::Account(person))?,
        None => true,
    };
    if !is_heard {
        return Ok(Some(NotAnswered::Unheard));
    }
    let Some(id) = id else {
        return Ok(None);
    };
    if let Some(error) = crate::failures::kept(ctx, id)?
        && !is_asked_anew(ctx, id)?
    {
        return Ok(Some(NotAnswered::Failed(error.text)));
    }
    if crate::failures::is_refused(ctx, &thread(ctx, id)?)? {
        return Ok(Some(NotAnswered::Refused));
    }
    let was_silent = TALKS.get(ctx, &id)?.is_some_and(|talk| talk.silent);
    Ok(was_silent.then_some(NotAnswered::Silent))
}
