//! What is an agent's to hear, whoever it was narrowed to: beside the words of those identity says it
//! answers (`Refuses`, unanswered), what comes back to what it did itself. That is the word of
//! whoever it wrote to, where it wrote to them, a result a program tells it, and a program's notice
//! at a place that is its own. Narrowing keeps others from asking the agent, and none of these asks
//! it anything. A guest's words do, also as an answer, so where one agent answers this network's
//! guests they reach no other.
use ::program::{Error, ExecCtx, Principal, QueryCtx, unexpected_reply};
use identity_role::{AccountNumber, Query, Reply};
use messaging_trait::Message;
use messaging_trait::foreign::is_foreign;
use rooms_trait::direct;
use store::Set;

use crate::agents::answers;
use crate::hearing::Heard;
use crate::{Place, posted};

/// An agent, where it wrote, and an account it doesn't answer that it wrote to there.
type WroteTo = (AccountNumber, String, AccountNumber);

pub(crate) const WROTE_TO: Set<WroteTo> = Set::new("wrote-to/");
/// The places the agent, or somebody it answers, bound a conversation of its to, also where its one
/// conversation hears every place and no binding is kept.
pub(crate) const OWN_PLACES: Set<(AccountNumber, String)> = Set::new("own-places/");

/// Anyone may open a conversation of an agent somewhere, and it is the agent's own place only where
/// the agent or somebody it answers did.
pub(crate) fn bound(
    ctx: &ExecCtx,
    agent: AccountNumber,
    place: &Place,
    by: &Principal,
) -> Result<(), Error> {
    let by_itself = *by == Principal::Account(agent);
    if by_itself || answers(ctx, agent, by)? {
        OWN_PLACES.insert(ctx, &(agent, place.key()));
    }
    Ok(())
}

/// Whom an agent of a linked network answers is decided there, and nothing is kept of it here.
pub(crate) fn wrote(
    ctx: &ExecCtx,
    agent: AccountNumber,
    said: &Message,
    tags: &[AccountNumber],
) -> Result<(), Error> {
    if is_foreign(agent) {
        return Ok(());
    }
    let is_in_its_own_words = said.notice().is_none();
    if !is_in_its_own_words {
        return Ok(());
    }
    let there = where_it_is_answered(said)?;
    let mut to = peers(ctx, &crate::timelines::room(said))?;
    to.extend(tags);
    for account in to.into_iter().filter(|&to| to != agent) {
        if !answers(ctx, agent, &Principal::Account(account))? {
            WROTE_TO.insert(ctx, &(agent, there.clone(), account));
        }
    }
    Ok(())
}

/// `said` is none for what a program tells the agent through the notifications role.
pub(crate) fn is_its_to_hear(
    ctx: &QueryCtx,
    agent: AccountNumber,
    said: Option<&Message>,
    actor: &Principal,
    heard: Heard,
    heard_first_at: &[String],
) -> Result<bool, Error> {
    if answers(ctx, agent, actor)? {
        return Ok(true);
    }
    let Principal::Account(from) = actor else {
        return Ok(false);
    };
    let Some(said) = said else {
        return Ok(heard == Heard::Notice);
    };
    if crate::guests::named_for(ctx, *from)?.is_some() {
        return Ok(false);
    }
    let there = where_it_is_answered(said)?;
    let wrote_to_them = |at: &String| WROTE_TO.has(ctx, &(agent, at.clone(), *from));
    if heard_first_at.iter().chain([&there]).any(wrote_to_them) {
        return Ok(true);
    }
    match heard {
        Heard::Notice => Ok(is_at_its_own(ctx, agent, said)? && posted::is_a_program(ctx, *from)?),
        Heard::Mention | Heard::Direct | Heard::Thread | Heard::Agents | Heard::Turn => Ok(false),
    }
}

fn is_at_its_own(ctx: &QueryCtx, agent: AccountNumber, said: &Message) -> Result<bool, Error> {
    let places = crate::agents::places_of(&crate::timelines::room(said), said.thread())?;
    Ok(places
        .into_iter()
        .any(|place| OWN_PLACES.has(ctx, &(agent, place))))
}

// two who write to each other alone answer anywhere in that room, others in the thread
fn where_it_is_answered(said: &Message) -> Result<String, Error> {
    let room = crate::timelines::room(said);
    match direct::is_direct(&room) {
        true => Ok(Place::at(&room, None)?.key()),
        false => Ok(posted::discussed_at(said)),
    }
}

/// The two of a direct room, a linked network's account by its number here.
pub(crate) fn peers(ctx: &QueryCtx, room: &str) -> Result<Vec<AccountNumber>, Error> {
    if let Some((one, other)) = direct::peers(room) {
        return Ok(vec![one, other]);
    }
    let Some((ours, link, account)) = direct::peers_across(room) else {
        return Ok(Vec::new());
    };
    let identity = ctx.env().role(abi::role::IDENTITY)?.clone();
    let asked = Query::OfForeign { link, account };
    match ctx.query::<Query, Reply>(&identity, &asked)? {
        Reply::Number(theirs) => Ok([ours].into_iter().chain(theirs).collect()),
        other => Err(unexpected_reply(&identity, "OfForeign", &other)),
    }
}
