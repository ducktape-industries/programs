//! Work a program gave an agent, as the notifications role tells of it (`Reason::Assignment` at the
//! work's own object): the conversation that hears its place carries it until the program takes it
//! back or says that nobody works there any more, and a turn there that ends with nothing left
//! to wake it is told so once, unless the program says the work is held by something else, and again
//! only after the conversation hears something new.
use ::program::{Error, ExecCtx, QueryCtx};
use identity_role::AccountNumber;
use messaging_trait::Resource;
use notifier_trait::{Actor, Change, Kind, Reason, Source};
use resource_trait::Posting;
use serde_json::json;
use store::standings::{On, QUERY, Stage, Standings};
use store::{Map, Set};

use crate::agents::thread;
use crate::resting::{Rest, rest_of};
use crate::turns::wake_with;
use crate::unheard::Unheard;
use crate::{Body, HarnessNotice, Place, ThreadRow};

pub(crate) const GIVEN: Set<(u64, String)> = Set::new("given/");
pub(crate) const GIVEN_AT: Set<(String, u64)> = Set::new("given-at/");
pub(crate) const TOLD: Map<u64, u64> = Map::new("resting-told/");
pub(crate) const CANONICAL_BOUND: Map<(String, AccountNumber), u64> = Map::new("canonical-bound/");

pub(crate) fn canonical_was_bound(ctx: &ExecCtx, canonical: &ThreadRow, place: String) {
    CANONICAL_BOUND.put(ctx, &(place, canonical.agent), &canonical.id);
}

pub(crate) fn is_bound_canonical(
    ctx: &QueryCtx,
    canonical: &ThreadRow,
    place: &str,
) -> Result<bool, Error> {
    let bound = CANONICAL_BOUND.get(ctx, &(place.to_owned(), canonical.agent))?;
    Ok(bound == Some(canonical.id))
}

pub(crate) fn given(ctx: &ExecCtx, row: &ThreadRow, place: &str) {
    CANONICAL_BOUND.remove(ctx, &(place.to_owned(), row.agent));
    carry(ctx, row.id, place);
}

/// Work given to a conversation at a place goes with the place to the one it is passed on to.
pub(crate) fn passed_on(ctx: &ExecCtx, from: u64, to: &ThreadRow, place: &str) {
    if carries(ctx, from, place) {
        let_go(ctx, from, place.to_owned());
        given(ctx, to, place);
    }
}

fn carry(ctx: &ExecCtx, conversation: u64, place: &str) {
    GIVEN.insert(ctx, &(conversation, place.to_owned()));
    GIVEN_AT.insert(ctx, &(place.to_owned(), conversation));
    crate::covers::gives(ctx, place);
}

/// What a report of whom an object concerns says of work: given with an assignment by an account,
/// and taken back with it, unless the work is over, which its place itself tells.
pub(crate) fn reported(ctx: &ExecCtx, change: &Change) -> Result<(), Error> {
    let agent = change.recipient;
    if crate::agents::running(ctx, agent)?.is_none() {
        return Ok(());
    }
    let Source { program, object } = &change.source;
    let named = Resource::new(program, object.kind(), object.id());
    let resource = crate::place_names::resource(ctx, named)?;
    let assigned = change.reason == Reason::Assignment;
    let by = match &change.actor {
        Actor::Account(by) => Some(*by),
        Actor::Key(_) | Actor::Program(_) | Actor::System => None,
    };
    match change.kind {
        Kind::Added | Kind::TransferredIn { .. } => match by.filter(|_| assigned) {
            Some(by) => {
                let given = Unheard::Given {
                    resource,
                    agent,
                    by,
                };
                crate::unheard::hear(ctx, given)
            }
            None => Ok(()),
        },
        Kind::Withdrawn | Kind::TransferredOut { .. } => {
            let goes_on = is_over(ctx, agent, &resource)? == Some(false);
            match assigned && goes_on {
                true => taken_back(ctx, resource, agent, by.unwrap_or(agent)),
                false => Ok(()),
            }
        }
    }
}

/// Who may read and post at a place changed: once the work there is over, the conversations opened
/// for it end with it, whoever the work was, and one opened for another place lets go of it.
pub(crate) fn place_changed(ctx: &ExecCtx, named: Resource) -> Result<(), Error> {
    let resource = crate::place_names::resource(ctx, named)?;
    let Some(agent) = an_agent_bound_or_at_work_there(ctx, &resource)? else {
        return Ok(());
    };
    match is_over(ctx, agent, &resource)? {
        Some(true) => crate::unheard::hear(ctx, Unheard::Over { resource }),
        Some(false) | None => Ok(()),
    }
}

fn whole(resource: &Resource) -> String {
    let place = Place::Resource {
        resource: resource.clone(),
        root: None,
    };
    place.key()
}

fn an_agent_bound_or_at_work_there(
    ctx: &QueryCtx,
    resource: &Resource,
) -> Result<Option<AccountNumber>, Error> {
    let bound = crate::conversations::bound_in_resource(ctx, resource)?;
    let given = GIVEN_AT.scan(ctx, GIVEN_AT.prefix_of(&whole(resource)).limit(1))?;
    let given = given.into_iter().map(|(_, conversation)| conversation);
    if let Some(id) = bound.into_iter().chain(given).next() {
        return Ok(Some(thread(ctx, id)?.agent));
    }
    let canonical = CANONICAL_BOUND.prefix_of(&whole(resource)).limit(1);
    let canonical = CANONICAL_BOUND.scan(ctx, canonical)?.into_iter();
    Ok(canonical.map(|((_, agent), _)| agent).next())
}

/// Whether a place takes no more posts and its program says the work there is over; none where its
/// program does not say who posts there. A closed place of a program that says nothing of work, such
/// as an archived room, may open again.
fn is_over(
    ctx: &QueryCtx,
    agent: AccountNumber,
    resource: &Resource,
) -> Result<Option<bool>, Error> {
    let Some(Some(access)) = crate::messages::access(ctx, resource)? else {
        return Ok(None);
    };
    let is_closed = access.posting == Posting::Closed;
    let stands = is_closed.then(|| held_by(ctx, agent, &whole(resource)));
    Ok(Some(stands.flatten().is_some_and(|stage| stage.is_over())))
}

pub(crate) fn carries(ctx: &QueryCtx, conversation: u64, place: &str) -> bool {
    GIVEN.has(ctx, &(conversation, place.to_owned()))
}

fn let_go(ctx: &ExecCtx, conversation: u64, place: String) {
    GIVEN_AT.remove(ctx, &(place.clone(), conversation));
    GIVEN.remove(ctx, &(conversation, place));
}

pub(crate) fn ended(ctx: &ExecCtx, place: &str) -> Result<(), Error> {
    let place = place.to_owned();
    for (_, conversation) in GIVEN_AT.scan(ctx, GIVEN_AT.prefix_of(&place))? {
        let_go(ctx, conversation, place.clone());
    }
    for (bound, _) in CANONICAL_BOUND.scan(ctx, CANONICAL_BOUND.prefix_of(&place))? {
        CANONICAL_BOUND.remove(ctx, &bound);
    }
    Ok(())
}

pub(crate) fn taken_back(
    ctx: &ExecCtx,
    resource: Resource,
    agent: AccountNumber,
    by: AccountNumber,
) -> Result<(), Error> {
    let place = Place::Resource {
        resource,
        root: None,
    };
    let key = place.key();
    for (_, conversation) in GIVEN_AT.scan(ctx, GIVEN_AT.prefix_of(&key))? {
        let mut row = thread(ctx, conversation)?;
        if row.agent != agent {
            continue;
        }
        let_go(ctx, conversation, key.clone());
        let gave_it_up_itself = by == agent;
        let runs_elsewhere = crate::external::is_external(ctx, conversation);
        let nothing_to_tell = gave_it_up_itself || runs_elsewhere;
        if nothing_to_tell {
            continue;
        }
        let notice = HarnessNotice::TakenBack {
            place: Some(place.clone()),
            by,
        };
        wake_with(ctx, &mut row, notice)?;
    }
    Ok(())
}

pub(crate) fn shut(ctx: &ExecCtx, conversation: u64) -> Result<(), Error> {
    for (_, place) in GIVEN.scan(ctx, GIVEN.prefix_of(&conversation))? {
        let_go(ctx, conversation, place);
    }
    TOLD.remove(ctx, &conversation);
    Ok(())
}

pub(crate) fn carried(ctx: &ExecCtx, from: u64, to: u64) -> Result<(), Error> {
    for (_, place) in GIVEN.scan(ctx, GIVEN.prefix_of(&from))? {
        carry(ctx, to, &place);
        let_go(ctx, from, place);
    }
    Ok(())
}

pub(crate) fn heard(ctx: &ExecCtx, conversation: u64, body: &Body) {
    let something_new = match body {
        Body::Harness { notice } => {
            let this_notice = matches!(notice, HarnessNotice::Resting { .. });
            !this_notice && !crate::resting::asks_nothing(notice)
        }
        body => body.heard_input(),
    };
    if something_new {
        TOLD.remove(ctx, &conversation);
    }
}

pub(crate) fn carries_work(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    Ok(!GIVEN.scan(ctx, GIVEN.prefix_of(&id).limit(1))?.is_empty())
}

pub(crate) fn goes_on_after(ctx: &QueryCtx, id: u64, closed: &Resource) -> Result<bool, Error> {
    if carries_work(ctx, id)? {
        return Ok(true);
    }
    let row = thread(ctx, id)?;
    let is_elsewhere = |place: &Place| place.resource() != *closed;
    let stage_at = |place: &Place| held_by(ctx, row.agent, &place.key());
    let opened_for = crate::conversations::binding(ctx, &row)?;
    let goes_on_where_it_was_opened = opened_for
        .filter(is_elsewhere)
        .is_some_and(|place| stage_at(&place).is_none_or(|stage| !stage.is_over()));
    if goes_on_where_it_was_opened {
        return Ok(true);
    }
    let added = crate::conversations::also(ctx, id)?;
    let mut of_the_same_program = added
        .into_iter()
        .filter(is_elsewhere)
        .filter(|place| place.resource().program == closed.program);
    Ok(of_the_same_program.any(|place| stage_at(&place).is_some_and(|stage| !stage.is_over())))
}

pub(crate) fn carries_untold(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let told = TOLD.has(ctx, &id);
    Ok(carries_work(ctx, id)? && !told)
}

pub(crate) fn rested(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if TOLD.has(ctx, &id) {
        return Ok(());
    }
    let mut row = thread(ctx, id)?;
    match rest_of(ctx, &row)? {
        Rest::Over => {}
        Rest::OnlyBooked | Rest::WorkGoesOn => return Ok(()),
    }
    let given = still_given(ctx, &row)?;
    if given.is_empty() {
        return Ok(());
    }
    let notice = HarnessNotice::Resting { given };
    wake_with(ctx, &mut row, notice)?;
    TOLD.put(ctx, &id, &ctx.env().height);
    Ok(())
}

fn still_given(ctx: &ExecCtx, row: &ThreadRow) -> Result<Vec<String>, Error> {
    let mut given = Vec::new();
    for (_, place) in GIVEN.scan(ctx, GIVEN.prefix_of(&row.id))? {
        let heard = crate::conversations::carrying_at(ctx, row.agent, &place)?;
        let heard_here = heard.is_some_and(|(found, _, _)| found.id == row.id);
        if !heard_here {
            let_go(ctx, row.id, place);
            continue;
        }
        if !held_by_another(ctx, row.agent, &place) {
            given.push(place);
        }
    }
    Ok(given)
}

pub(crate) fn held_by_another(ctx: &QueryCtx, agent: AccountNumber, place: &str) -> bool {
    let on = match held_by(ctx, agent, place) {
        Some(Stage::Waiting { on }) => on,
        Some(Stage::Unstarted { .. } | Stage::UnderWay | Stage::Over { .. }) | None => {
            return false;
        }
    };
    match on {
        On::Account(account) => account != agent,
        On::Accounts(accounts) => !accounts.contains(&agent),
        On::Words(_) | On::Link(_) => true,
    }
}

fn held_by(ctx: &QueryCtx, agent: AccountNumber, place: &str) -> Option<Stage> {
    let Some(Place::Resource { resource, .. }) = Place::of_key(place) else {
        return None;
    };
    let path: Vec<&str> = resource.id.split('/').collect();
    let asked = json!({ QUERY: { "paths": [path], "page": { "limit": 1 } } });
    let program = crate::place_names::program_now(ctx, &resource.program).ok()?;
    let answer = crate::tools::interface::asked_as(ctx, agent, &program, &asked).ok()?;
    let (_, standings) = answer.split_first()?;
    let page: Standings = abi::decode(standings).ok()?;
    let (_, standing) = page.items.into_iter().next()?;
    Some(standing?.stage)
}
