//! How many of its conversations an agent keeps at work (`keep_at_work` in its settings file): as one
//! comes to rest and fewer are, its current conversation is told once, and again only after a
//! conversation of the agent opened or closed or the one told heard someone's word.
use ::program::{Error, ExecCtx, QueryCtx};
use identity_contract::AccountNumber;
use store::Map;

use crate::agents::{keep_at_work, running, thread};
use crate::copies;
use crate::state::THREADS;
use crate::{Body, HarnessNotice, KeptAtWork, Op, ThreadRow, ToldOfRoom};

pub(crate) const TOLD: Map<AccountNumber, ToldOfRoom> = Map::new("room-told/");

pub(crate) fn work_began_or_ended(ctx: &ExecCtx, agent: AccountNumber) {
    TOLD.remove(ctx, &agent);
}

pub(crate) fn heard(ctx: &ExecCtx, row: &ThreadRow, body: &Body) -> Result<(), Error> {
    if !body.someones_word() {
        return Ok(());
    }
    let told = TOLD.get(ctx, &row.agent)?;
    let told_here = told.is_some_and(|told| told.conversation == row.id);
    if told_here {
        TOLD.remove(ctx, &row.agent);
    }
    Ok(())
}

// asked as each call's result is recorded, so files is asked only once the conversation rests;
// settings that changed since are taken by the hearing that decides (`Unheard::Rest`)
pub(crate) fn may_have_room(ctx: &ExecCtx, row: &ThreadRow) -> Result<bool, Error> {
    let already_told = TOLD.has(ctx, &row.agent);
    let nothing_to_ask = already_told || !row.rests();
    if nothing_to_ask {
        return Ok(false);
    }
    let settings = copies::settings(ctx, [row.agent])?;
    if !copies::unread(ctx, settings)?.is_empty() {
        return Ok(true);
    }
    let agent = running(ctx, row.agent)?;
    Ok(agent.is_some_and(|agent| keep_at_work(ctx, &agent.path).is_some()))
}

pub(crate) fn rested(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    let row = thread(ctx, id)?;
    let number = row.agent;
    let nothing_to_ask = TOLD.has(ctx, &number) || !row.rests();
    if nothing_to_ask {
        return Ok(());
    }
    let Some(agent) = running(ctx, number)? else {
        return Ok(());
    };
    let Some(keep) = keep_at_work(ctx, &agent.path) else {
        return Ok(());
    };
    let at_work = crate::sessions::with_work_in_hand(ctx, number)?;
    if at_work >= keep {
        return Ok(());
    }
    let mut current = crate::conversations::conversation(ctx, &agent, "")?;
    if !current.rests() {
        return Ok(());
    }
    let notice = HarnessNotice::RoomForWork { at_work, keep };
    crate::turns::say(ctx, &mut current, Body::Harness { notice })?;
    THREADS.put(ctx, &current.id, &current);
    let told = ToldOfRoom {
        conversation: current.id,
        height: ctx.env().height,
    };
    TOLD.put(ctx, &number, &told);
    let resume = Op::Resume { thread: current.id };
    ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    Ok(())
}

pub(crate) fn kept(ctx: &QueryCtx, number: AccountNumber) -> Result<Option<KeptAtWork>, Error> {
    let Some(agent) = crate::agents::harnessed_agent(ctx, number)? else {
        return Ok(None);
    };
    Ok(Some(KeptAtWork {
        keep: keep_at_work(ctx, &agent.path),
        at_work: crate::sessions::with_work_in_hand(ctx, number)?,
        told: TOLD.get(ctx, &number)?,
    }))
}
