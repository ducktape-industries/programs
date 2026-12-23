//! Work a program gave an agent (`Give`): the conversation that hears its place carries it until the
//! program closes it there or takes it back (`TakeBack`), and a turn there that ends with nothing left
//! to wake it is told so once, and again only after the conversation hears something new.
use ::program::{Error, ExecCtx, QueryCtx, unauthorized};
use identity_contract::AccountNumber;
use store::{Map, Set};

use crate::agents::thread;
use crate::state::THREADS;
use crate::turns::say;
use crate::{Asking, Body, HarnessNotice, Op, Place, ThreadRow, Wake};

pub(crate) const GIVEN: Set<(u64, String)> = Set::new("given/");
pub(crate) const GIVEN_AT: Set<(String, u64)> = Set::new("given-at/");
pub(crate) const TOLD: Map<u64, u64> = Map::new("resting-told/");

pub(crate) fn given(ctx: &ExecCtx, conversation: u64, place: &str) {
    GIVEN.insert(ctx, &(conversation, place.to_owned()));
    GIVEN_AT.insert(ctx, &(place.to_owned(), conversation));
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
    resource: ::conversations_contract::Resource,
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
        say(ctx, &mut row, Body::Harness { notice })?;
        THREADS.put(ctx, &conversation, &row);
        let resume = Op::Resume {
            thread: conversation,
        };
        ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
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
    let this_notice = matches!(
        body,
        Body::Harness {
            notice: HarnessNotice::Resting { .. }
        }
    );
    let something_new = body.heard_input() && !this_notice;
    if something_new {
        TOLD.remove(ctx, &conversation);
    }
}

pub(crate) fn rest(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let told = TOLD.has(ctx, &id);
    let carries_given_work = !GIVEN.scan(ctx, GIVEN.prefix_of(&id).limit(1))?.is_empty();
    let worth_reading = carries_given_work && !told;
    if worth_reading {
        let rested = Op::Rested { thread: id };
        ctx.emit(&ctx.env().program, &rested, ::program::Reply::None);
    }
    Ok(())
}

pub(crate) fn rested(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    ctx.sent_by(&ctx.env().program)?;
    if TOLD.has(ctx, &id) {
        return Ok(());
    }
    let mut row = thread(ctx, id)?;
    if !nothing_wakes(ctx, &row)? {
        return Ok(());
    }
    let given = still_given(ctx, &row)?;
    if given.is_empty() {
        return Ok(());
    }
    let notice = HarnessNotice::Resting { given };
    say(ctx, &mut row, Body::Harness { notice })?;
    THREADS.put(ctx, &id, &row);
    TOLD.put(ctx, &id, &ctx.env().height);
    let resume = Op::Resume { thread: id };
    ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    Ok(())
}

fn nothing_wakes(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    let idle = row.asking == Asking::Idle && row.open_calls == 0 && !row.due();
    let here = idle && !row.closed && !crate::external::is_external(ctx, row.id);
    if !here {
        return Ok(false);
    }
    if crate::failures::unresolved(ctx, row)? {
        return Ok(false);
    }
    for wake in crate::wakes::wakes(ctx, row.id)? {
        let on_a_file = match wake {
            Wake::Wait { wait } => crate::waits::on_a_file(ctx, wait)?,
            _ => false,
        };
        if !on_a_file {
            return Ok(false);
        }
    }
    Ok(!crate::waits::waits_for_a_message(ctx, row.agent, row.id)?)
}

fn still_given(ctx: &ExecCtx, row: &ThreadRow) -> Result<Vec<String>, Error> {
    let mut given = Vec::new();
    for (_, place) in GIVEN.scan(ctx, GIVEN.prefix_of(&row.id))? {
        let places = std::slice::from_ref(&place);
        let heard = crate::conversations::heard_at(ctx, row.agent, places)?;
        let heard_here = heard.is_some_and(|(found, _, _)| found.id == row.id);
        match heard_here {
            true => given.push(place),
            false => let_go(ctx, row.id, place),
        }
    }
    Ok(given)
}
