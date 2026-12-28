//! Work a program gave an agent (`Give`): the conversation that hears its place carries it until the
//! program closes it there or takes it back (`TakeBack`), and a turn there that ends with nothing left
//! to wake it is told so once, unless the program says the work is held by something else, and again
//! only after the conversation hears something new.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized};
use conversations_contract::Resource;
use identity_contract::AccountNumber;
use serde_json::json;
use store::standings::{On, QUERY, Stage, Standings};
use store::{Map, Set};

use crate::agents::thread;
use crate::resting::{Rest, rest_of};
use crate::turns::wake_with;
use crate::{Body, HarnessNotice, Place, ThreadRow};

pub(crate) const GIVEN: Set<(u64, String)> = Set::new("given/");
pub(crate) const GIVEN_AT: Set<(String, u64)> = Set::new("given-at/");
pub(crate) const TOLD: Map<u64, u64> = Map::new("resting-told/");

pub(crate) fn given(ctx: &ExecCtx, conversation: u64, place: &str) {
    GIVEN.insert(ctx, &(conversation, place.to_owned()));
    GIVEN_AT.insert(ctx, &(place.to_owned(), conversation));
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
    Ok(())
}

pub(crate) fn taken_back(
    ctx: &ExecCtx,
    resource: Resource,
    agent: AccountNumber,
    by: AccountNumber,
) -> Result<(), Error> {
    if !crate::gate::from_its_program(ctx, &resource)? {
        return Err(unauthorized(format!(
            "only {} takes back the work it gave at {}",
            resource.program,
            resource.key()
        )));
    }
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
        given(ctx, to, &place);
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
    let bound = crate::conversations::binding(ctx, &row)?;
    let places = bound
        .into_iter()
        .chain(crate::conversations::also(ctx, id)?);
    let mut others = places.filter(|place| {
        let at = place.resource();
        at.program == closed.program && at != *closed
    });
    Ok(
        others.any(|place| match held_by(ctx, row.agent, &place.key()) {
            Some(Stage::Unstarted { .. } | Stage::UnderWay | Stage::Waiting { .. }) => true,
            Some(Stage::Over { .. }) | None => false,
        }),
    )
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
    let answer = crate::tools::interface::asked_as(ctx, agent, &resource.program, &asked).ok()?;
    let (_, standings) = answer.split_first()?;
    let page: Standings = abi::decode(standings).ok()?;
    let (_, standing) = page.items.into_iter().next()?;
    Some(standing?.stage)
}
