//! A talk whose agent has something to say that its person did not just ask for, once no computer has its
//! words any more (`held`): a moment it booked came, somebody answered what it posted elsewhere, or that
//! computer lost them. Its request waits for an app of theirs, and nobody may have one open, so a notice asks
//! them to, which reaches a phone whose app is closed and says nothing of what it is about. Harness cannot
//! tell whether one is open, so the notice comes either way, and it is taken back once the agent told them.
use ::program::{AccountNumber, Error, ExecCtx, QueryCtx};
use identity_role::CallsAccount as _;
use notifications_trait::{Noted, Report, Strength};
use notifier_trait::{Actor, Change, Drawn, Object, Reason, Words};

use super::held::is_held;
use super::{TALKS, TalkRow};
use crate::ThreadRow;
use crate::agents::spot;
use crate::conversations::binding;
use crate::place_names::now_named;
use crate::state::THREADS;

const CONVERSATION: &str = "conversation";
const NEWS: &str = "news";
const HAS_NEWS: &str = "has news for you: open this conversation to hear it";

fn notify(ctx: &ExecCtx, id: u64, person: Option<AccountNumber>) -> Result<(), Error> {
    let told = person.map(|recipient| Noted {
        recipient,
        reason: Reason::Defined(NEWS.into()),
        detail: Vec::new(),
        strength: Some(Strength::Alert),
    });
    let report = Report {
        object: Object::new(CONVERSATION, id.to_string())?,
        actor: Actor::System,
        relations: told.into_iter().collect(),
    };
    notifications_trait::report(ctx, vec![report]);
    Ok(())
}

/// The person wrote, or pressed for an answer that failed, so an app of theirs is open.
pub(crate) fn is_here(ctx: &ExecCtx, id: u64, person: AccountNumber) -> Result<(), Error> {
    let talk = TALKS.get(ctx, &id)?.filter(|talk| talk.person == person);
    if let Some(mut talk) = talk {
        talk.is_here = true;
        TALKS.put(ctx, &id, &talk);
    }
    Ok(())
}

/// A request came to nothing that a computer had the words for. Where it lost them, what is asked next waits
/// for an app of the person's, and nobody knows whether one is open still.
pub(crate) fn came_to_nothing(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let talk = TALKS.get(ctx, &row.id)?;
    if let Some(mut talk) = talk.filter(|talk| talk.is_here)
        && !is_held(ctx, row)?
    {
        talk.is_here = false;
        TALKS.put(ctx, &row.id, &talk);
    }
    Ok(())
}

/// The model is asked: where that waits for an app, and the person did nothing here since the conversation
/// last rested, they are told of news.
pub(crate) fn asked(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let id = row.id;
    let Some(before) = TALKS.get(ctx, &id)? else {
        return Ok(());
    };
    let is_told_now = !(before.is_here || before.has_news || is_held(ctx, row)?);
    let person = before.person;
    let talk = TalkRow {
        has_news: before.has_news || is_told_now,
        silent: false,
        ..before
    };
    TALKS.put(ctx, &id, &talk);
    match is_told_now {
        true => notify(ctx, id, Some(person)),
        false => Ok(()),
    }
}

pub(super) fn over(ctx: &ExecCtx, id: u64, talk: &mut TalkRow) -> Result<(), Error> {
    if !talk.has_news {
        return Ok(());
    }
    talk.has_news = false;
    notify(ctx, id, None)
}

/// Takes the notice back where nothing of the conversation's waits for an app any more. The person may be
/// gone by the time anything wakes it again.
pub(crate) fn rested(ctx: &ExecCtx, row: &ThreadRow) -> Result<(), Error> {
    let Some(mut talk) = TALKS.get(ctx, &row.id)? else {
        return Ok(());
    };
    if !crate::resting::rests(ctx, row)? {
        return Ok(());
    }
    over(ctx, row.id, &mut talk)?;
    talk.is_here = false;
    TALKS.put(ctx, &row.id, &talk);
    Ok(())
}

pub(crate) fn words(ctx: &QueryCtx, change: &Change) -> Result<Option<Drawn>, Error> {
    let object = &change.source.object;
    let named = object.id().parse::<u64>().ok();
    let Some(id) = named.filter(|_| object.kind() == CONVERSATION) else {
        return Ok(None);
    };
    let Some(row) = THREADS.get(ctx, &id)? else {
        return Ok(None);
    };
    let Some(place) = binding(ctx, &row)? else {
        return Ok(None);
    };
    let program = now_named(ctx, &place.resource())?.program;
    let at = spot(ctx, place.resource(), None);
    let Some(label) = at.label else {
        return Ok(None);
    };
    let agent = ctx.called(row.agent)?;
    let said = format!("{agent} {HAS_NEWS}");
    let mut words = Words::of(&program, &label.path, label.title, agent, said);
    words.waits = true;
    Ok(Some(Drawn::from(words)))
}
