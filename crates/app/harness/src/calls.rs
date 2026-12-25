//! Tool calls run independently of the model. A reply acknowledges each accepted call (a nil tool
//! with its fixed answer); results enter as inputs of their own, held until their reply is recorded,
//! a nil tool's only on failure. A tool may show partial input and take it back if the reply restarts.
use ::program::{
    AccountNumber, BlobId, Cause, Ctx, Error, ExecCtx, HashKind, QueryCtx, Ticket, all,
    unauthorized, wrong_state,
};
use abi::role::reads;
use serde_json::Value;

use crate::agents::{running, thread};
use crate::let_go::{self, Holder, OWN, Waiter};
use crate::owed::Answering;
use crate::public_activity::Does;
use crate::state::{
    AWAITED, CALL_POSITIONS, CALLS, FRAMES, LIVE, Live, RELAYING, SHOWN, THREADS, WITH_OPEN_CALLS,
};
use crate::tools::{self, Resolved, Run, Seat, Show, Undo, Write};
use crate::turns::{append, converse, say_with};
use crate::watches;
use crate::wire::Questions;
use crate::{Asking, Body, CallRow, CallState, Frame, OwnRun, Said, ThreadRow, UnderWay};

pub(crate) fn refusal(error: &Error) -> String {
    format!("{}: {}", error.code, error.message)
}

// A refusal names the accounts it judged by number, and an agent took its own for that of the
// person it spoke with.
pub(crate) fn told_which_is_it(agent: AccountNumber, refused: String) -> String {
    let named = format!("account {agent}");
    let mut after = refused.split(&named).skip(1);
    match after.any(|rest| !rest.starts_with(|next: char| next.is_ascii_digit())) {
        true => format!("{refused} (account {agent} is you)"),
        false => refused,
    }
}

pub(crate) const QUIET: store::Set<(u64, String)> = store::Set::new("call-quiet/");
pub(crate) const WAITED: store::Set<(u64, String)> = store::Set::new("call-waited/");
pub(crate) const STARTED: store::Set<(u64, String)> = store::Set::new("call-started/");
const STOPPED: &str = "the agent stopped running here before the call ran: its script no longer calls harness, or it is not active";

#[derive(Default)]
pub(crate) struct Settled {
    pub carry_on: bool,
}

impl Settled {
    pub fn and(mut self, other: Settled) -> Settled {
        self.carry_on |= other.carry_on;
        self
    }
}

fn call_id_fits(call: &str) -> bool {
    !call.is_empty()
        && call
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn no_tool(named: &str) -> String {
    format!(
        "there is no tool named {named}: what a program does is an op, sent with network_call, or a query, asked with network_query, and network_schema lists each program's"
    )
}

fn planned(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    call: &str,
    tool: &str,
    input: &str,
) -> (Does, Result<(), String>) {
    let resolved = tools::resolve(ctx, thread.agent, tool)
        .and_then(|found| found.ok_or_else(|| no_tool(tool)));
    let read = serde_json::from_str(input).unwrap_or_default();
    let does = match &resolved {
        Ok(tool) => tool.does(&read),
        Err(_) => tools::unresolved(tool),
    };
    (does, fits(ctx, thread, call, input, resolved))
}

fn fits(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    call: &str,
    input: &str,
    resolved: Result<Resolved, String>,
) -> Result<(), String> {
    if !call_id_fits(call) {
        return Err("a call id is letters, digits, _ and -".to_owned());
    }
    let made_before = CALLS
        .get(ctx, &(thread.id, call.to_owned()))
        .map_err(|error| error.message)?
        .is_some_and(|row| row.state != CallState::Showing);
    if made_before {
        return Err(format!("call {call} was made before"));
    }
    let resolved = resolved?;
    let input: Value = serde_json::from_str(input).map_err(|_| invalid_json(input))?;
    match &resolved {
        Resolved::Native(entry) => (entry.check)(&input),
        Resolved::File(file) => file.check(&input),
    }
}

fn invalid_json(input: &str) -> String {
    serde_json::json!({ "INVALID_JSON": input }).to_string()
}

pub(crate) enum Placed {
    Refused { problem: String },
    Relaying,
}

pub(crate) fn place(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    call: &str,
    tool: &str,
    input: &str,
    position: (u64, u64),
) -> Result<Placed, Error> {
    let input = &tools::undetached(input);
    let key = (thread.id, call.to_owned());
    let existing = CALLS.get(ctx, &key)?;
    let new_call = existing.is_none();
    if new_call {
        CALL_POSITIONS.put(ctx, &key, &position);
    }
    let showing = existing.filter(|row| row.state == CallState::Showing);
    let (does, fits) = planned(ctx, thread, call, tool, input);
    crate::public_activity::called(ctx, thread.id, call, does)?;
    if let Err(problem) = fits {
        if new_call {
            keep(
                ctx,
                &key,
                &CallRow {
                    thread: thread.id,
                    id: call.to_owned(),
                    tool: tool.to_owned(),
                    input: String::new(),
                    made: ctx.env().height,
                    state: CallState::Done {
                        height: ctx.env().height,
                        failed: true,
                    },
                },
            )?;
        }
        return Ok(Placed::Refused { problem });
    }
    crate::usage::tools::started(ctx, thread, call, tool)?;
    let row = match showing {
        Some(row) => CallRow {
            input: input.to_owned(),
            state: CallState::Relaying,
            ..row
        },
        None => {
            one_more_open(ctx, thread);
            CallRow {
                thread: thread.id,
                id: call.to_owned(),
                tool: tool.to_owned(),
                input: input.to_owned(),
                made: ctx.env().height,
                state: CallState::Relaying,
            }
        }
    };
    keep(ctx, &key, &row)?;
    Ok(Placed::Relaying)
}

fn keep(ctx: &ExecCtx, key: &(u64, String), row: &CallRow) -> Result<(), Error> {
    let mut calls = relaying(ctx, key.0)?;
    let waits = row.state == CallState::Relaying;
    if calls.contains(&key.1) != waits {
        match waits {
            true => calls.push(key.1.clone()),
            false => calls.retain(|call| *call != key.1),
        }
        RELAYING.put(ctx, &key.0, &calls);
    }
    CALLS.put(ctx, key, row);
    Ok(())
}

fn relaying(ctx: &QueryCtx, id: u64) -> Result<Vec<String>, Error> {
    if let Some(calls) = RELAYING.get(ctx, &id)? {
        return Ok(calls);
    }
    if !WITH_OPEN_CALLS.has(ctx, &id) {
        return Ok(Vec::new());
    }
    let calls = CALLS.scan(ctx, CALLS.prefix_of(&id))?.into_iter();
    let calls = calls.filter(|(_, row)| row.state == CallState::Relaying);
    Ok(calls.map(|((_, call), _)| call).collect())
}

fn mark(ctx: &ExecCtx, id: u64, call: &str, state: CallState) -> Result<(), Error> {
    let key = (id, call.to_owned());
    if let Some(mut row) = CALLS.get(ctx, &key)? {
        if matches!(state, CallState::Done { .. } | CallState::Voided { .. }) {
            ran(&mut row);
        }
        row.state = state;
        keep(ctx, &key, &row)?;
    }
    Ok(())
}

// a call that ran, or never will, needs its input no more: it stays in its turn's frame alone
fn ran(row: &mut CallRow) {
    row.input.clear();
}

fn shown(ctx: &ExecCtx, id: u64, call: &str) -> Result<Option<Value>, Error> {
    let text = SHOWN.get(ctx, &(id, call.to_owned()))?;
    Ok(text.and_then(|text| serde_json::from_str(&text).ok()))
}

/// What an op answered first, and the work it started that goes on.
#[derive(Default)]
pub(crate) struct Answered {
    pub output: Vec<u8>,
    pub started: Vec<UnderWay>,
}

pub(crate) async fn written(
    ctx: &Ctx,
    agent: u64,
    thread: u64,
    call: &str,
    at: u64,
    writes: Vec<Write>,
) -> Result<Answered, Error> {
    let waiter = Waiter::call(thread, call, at);
    let mut wrote = Answered::default();
    for write in writes {
        relayable(ctx, &write.target, &write.payload, write.rollback)?;
        let request = crate::usage::egress::request(ctx, &write.target, &write.payload);
        let uploads = crate::uploads::puts(ctx, &write.target, &write.payload)?;
        let started = ctx.env().time;
        let answer = sent_for(ctx, agent, &waiter, write.target, write.payload).await;
        if let Some(request) = request {
            let output = answer.as_ref().map(|answer| answer.output.as_slice());
            crate::usage::egress::called(ctx, thread, call, &request, started, output)?;
        }
        let answer = answer?;
        if uploads {
            crate::uploads::sent(ctx, thread, agent, &answer.output)?;
        }
        wrote.output = answer.output;
        wrote.started.extend(answer.started);
    }
    Ok(wrote)
}

pub(crate) async fn sent_for(
    ctx: &Ctx,
    agent: u64,
    waiter: &Waiter,
    target: String,
    payload: Vec<u8>,
) -> Result<Answered, Error> {
    let named = let_go::asked(ctx, &target)?.and_then(|holder| {
        let named = let_go::named(holder, &payload, waiter.name())?;
        Some((holder, named))
    });
    let op = payload.first().copied();
    let mut sent = match named {
        Some((holder, payload)) => {
            let_go::asks(ctx, waiter, holder);
            ctx.call_raw_as(agent, target.clone(), payload)
        }
        None => ctx.carry_raw_as(agent, target.clone(), payload),
    };
    let call = awaits_contract::AwaitedCall {
        program: target,
        ticket: sent.ticket()?,
    };
    crate::under_way::sending(ctx, agent, waiter, &call, op)?;
    let answer = sent.await;
    let_go::asks_no_more(ctx, waiter);
    crate::under_way::unsent(ctx, waiter);
    let output = answer?;
    let started = crate::under_way::answered(ctx, agent, waiter, &call)?;
    Ok(Answered {
        output,
        started: started.into_iter().collect(),
    })
}

pub(crate) fn relayable(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
    rollback: bool,
) -> Result<(), Error> {
    crate::deploy::validate(ctx, target, payload, rollback)
}

enum TakenBack {
    NothingShown,
    Stays,
    Undone,
    Refused(Error),
}

async fn take_back(ctx: &Ctx, thread: &ThreadRow, row: &CallRow) -> Result<TakenBack, Error> {
    if let Some(children) = crate::gather::children(ctx, thread.id, &row.id)? {
        crate::gather::undoing(ctx, thread.id, &row.id, true)?;
        let result = async {
            for child in children {
                if let TakenBack::Refused(error) = Box::pin(take_back(ctx, thread, &child)).await? {
                    return Ok(TakenBack::Refused(error));
                }
            }
            Ok(TakenBack::Stays)
        }
        .await;
        crate::gather::undoing(ctx, thread.id, &row.id, false)?;
        return result;
    }
    let Some(entry) = tools::find(&row.tool) else {
        return Ok(TakenBack::NothingShown);
    };
    let Some(kept) = shown(ctx, thread.id, &row.id)? else {
        return Ok(TakenBack::NothingShown);
    };
    SHOWN.remove(ctx, &(thread.id, row.id.clone()));
    let seat = Seat {
        thread: thread.id,
        agent: thread.agent,
        call: &row.id,
        shown: Some(&kept),
    };
    let Undo::Writes(writes) = (entry.void)(ctx, &seat)? else {
        return Ok(TakenBack::Stays);
    };
    Ok(
        match written(ctx, thread.agent, thread.id, &row.id, OWN, writes).await {
            Ok(_) => TakenBack::Undone,
            Err(error) => TakenBack::Refused(error),
        },
    )
}

// as much of what a call was asked as a search shows of one line
const SHOWN_OF_A_QUESTION: usize = 500;

fn on_a_line(input: &str) -> String {
    let line = input.replace('\n', " ");
    match line.floor_char_boundary(SHOWN_OF_A_QUESTION) {
        end if end < line.len() => format!("{}…", &line[..end]),
        _ => line,
    }
}

pub(crate) fn questions(ctx: &QueryCtx, thread: u64, frames: &[Frame]) -> Result<Questions, Error> {
    let mut found = Questions::new();
    for frame in frames {
        let (Body::Arrived { call, .. } | Body::Read { call, .. }) = &frame.body else {
            continue;
        };
        if let Some(input) = in_its_turn(ctx, thread, call)? {
            found.insert(call.clone(), on_a_line(&input));
        }
    }
    Ok(found)
}

fn in_its_turn(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Option<String>, Error> {
    let Some((turn, _)) = CALL_POSITIONS.get(ctx, &(thread, call.to_owned()))? else {
        return Ok(None);
    };
    let Some(Body::Turn { said, .. }) = FRAMES.get(ctx, &(thread, turn))?.map(|frame| frame.body)
    else {
        return Ok(None);
    };
    Ok(said.into_iter().find_map(|said| match said {
        Said::ToolUse { id, input, .. } if id == call => Some(input),
        _ => None,
    }))
}

pub(crate) fn notice(ctx: &ExecCtx, id: u64, text: String) -> Result<(), Error> {
    let mut thread = thread(ctx, id)?;
    append(ctx, &mut thread, Body::Notice { text })?;
    THREADS.put(ctx, &id, &thread);
    Ok(())
}

async fn taken_back(ctx: &Ctx, id: u64, call: &str, why: &str) -> Result<(), Error> {
    let owner = thread(ctx, id)?;
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(());
    };
    let words = match take_back(ctx, &owner, &row).await? {
        TakenBack::NothingShown => "it did not run".to_owned(),
        TakenBack::Stays => "what it showed stays".to_owned(),
        TakenBack::Undone => "what it showed was taken back".to_owned(),
        TakenBack::Refused(error) => {
            format!("taking back what it showed failed: {}", refusal(&error))
        }
    };
    let tool = &row.tool;
    notice(
        ctx,
        id,
        format!("{why}, so {tool} call {call} did not finish: {words}"),
    )
}

fn voided(ctx: &ExecCtx, id: u64, call: &str) -> Result<(), Error> {
    let key = (id, call.to_owned());
    QUIET.remove(ctx, &key);
    WAITED.remove(ctx, &key);
    STARTED.remove(ctx, &key);
    crate::pictures::dropped(ctx, id, call)?;
    let height = ctx.env().height;
    mark(ctx, id, call, CallState::Voided { height })?;
    crate::gather::discarded(ctx, id, call)
}

pub(crate) fn release(ctx: &ExecCtx, id: u64) -> Result<Settled, Error> {
    let mut owner = thread(ctx, id)?;
    one_fewer_open(ctx, &mut owner);
    THREADS.put(ctx, &id, &owner);
    Ok(Settled::default())
}

fn one_more_open(ctx: &ExecCtx, owner: &mut ThreadRow) {
    owner.open_calls += 1;
    if owner.open_calls == 1 {
        WITH_OPEN_CALLS.insert(ctx, &owner.id);
        RELAYING.put(ctx, &owner.id, &Vec::new());
    }
}

fn one_fewer_open(ctx: &ExecCtx, owner: &mut ThreadRow) {
    owner.open_calls = owner.open_calls.saturating_sub(1);
    if owner.open_calls == 0 {
        WITH_OPEN_CALLS.remove(ctx, &owner.id);
        RELAYING.remove(ctx, &owner.id);
    }
}

pub(crate) fn waited_open(ctx: &ExecCtx, id: u64) -> Result<bool, Error> {
    for (_, call) in WAITED.scan(ctx, WAITED.prefix_of(&id))? {
        let key = (id, call);
        let open = CALLS.get(ctx, &key)?.is_some_and(|row| {
            !matches!(row.state, CallState::Done { .. } | CallState::Voided { .. })
        });
        if open {
            return Ok(true);
        }
        WAITED.remove(ctx, &key);
    }
    Ok(false)
}

pub(crate) fn unrelayed(
    ctx: &ExecCtx,
    id: u64,
    since: Option<u64>,
) -> Result<crate::turns::Calls, Error> {
    let height = ctx.env().height;
    let mut cut = Vec::new();
    for call in relaying(ctx, id)? {
        let key = (id, call.clone());
        let Some(row) = CALLS.get(ctx, &key)? else {
            continue;
        };
        let switched = since.is_some_and(|since| row.made < since);
        let its_run_passed = height > row.made.saturating_add(1);
        let undone = its_run_passed && !is_read(ctx, id, &call)?;
        let lost = switched || undone;
        if lost {
            CALLS.put(
                ctx,
                &key,
                &CallRow {
                    made: height,
                    ..row
                },
            );
            let index = live_index(ctx, id, &call)?;
            cut.push((index, call));
        }
    }
    Ok(cut)
}

fn live_index(ctx: &ExecCtx, id: u64, call: &str) -> Result<u64, Error> {
    Ok(LIVE
        .scan(ctx, LIVE.prefix_of(&id))?
        .into_iter()
        .find(|(_, live)| live.call == call)
        .map_or(0, |((_, index), _)| index))
}

fn arrived(
    ctx: &ExecCtx,
    key: &(u64, String),
    mut owner: ThreadRow,
    result: Body,
) -> Result<Settled, Error> {
    crate::gather::forget(ctx, key.0, &key.1)?;
    SHOWN.remove(ctx, key);
    let pictures = crate::pictures::taken(ctx, key.0, &key.1)?;
    say_with(ctx, &mut owner, result, pictures)?;
    let carry_on = owner.asking == Asking::Idle && owner.due();
    THREADS.put(ctx, &key.0, &owner);
    Ok(Settled { carry_on })
}

pub(crate) async fn void_reply(ctx: &Ctx, id: u64) -> Result<Settled, Error> {
    let why = "the model's reply started over";
    let mut settled = Settled::default();
    for ((_, index), live) in LIVE.scan(ctx, LIVE.prefix_of(&id))? {
        LIVE.remove(ctx, &(id, index));
        let Some(row) = CALLS.get(ctx, &(id, live.call.clone()))? else {
            continue;
        };
        match row.state {
            CallState::Showing | CallState::Relaying => {
                taken_back(ctx, id, &row.id, why).await?;
                voided(ctx, id, &row.id)?;
                settled = settled.and(release(ctx, id)?);
            }
            CallState::Writing => {
                if crate::gather::children(ctx, id, &row.id)?.is_some() {
                    voided(ctx, id, &row.id)?;
                }
                taken_back(ctx, id, &row.id, why).await?;
                voided(ctx, id, &row.id)?;
            }
            CallState::Done { .. } => {
                let result = live.outcome.map(|body| body.text()).unwrap_or_default();
                undo_ran(ctx, id, &row, why, &result).await?;
                voided(ctx, id, &row.id)?;
            }
            CallState::Voided { .. } => {}
        }
    }
    Ok(settled)
}

async fn undo_ran(ctx: &Ctx, id: u64, row: &CallRow, why: &str, result: &str) -> Result<(), Error> {
    let owner = thread(ctx, id)?;
    let words = match take_back(ctx, &owner, row).await? {
        TakenBack::NothingShown | TakenBack::Stays => format!("what it did stays: {result}"),
        TakenBack::Undone => "what it did was taken back".to_owned(),
        TakenBack::Refused(error) => {
            format!("taking back what it did failed: {}", refusal(&error))
        }
    };
    let (tool, call) = (&row.tool, &row.id);
    notice(
        ctx,
        id,
        format!("{why} after {tool} call {call} ran, and {words}"),
    )
}

pub(crate) async fn take_back_showing(ctx: &Ctx, id: u64) -> Result<Settled, Error> {
    let why = "the model's reply ended before its input was whole";
    let mut settled = Settled::default();
    for ((_, index), live) in LIVE.scan(ctx, LIVE.prefix_of(&id))? {
        let showing = CALLS
            .get(ctx, &(id, live.call.clone()))?
            .is_some_and(|row| row.state == CallState::Showing);
        if !showing {
            continue;
        }
        LIVE.remove(ctx, &(id, index));
        taken_back(ctx, id, &live.call, why).await?;
        voided(ctx, id, &live.call)?;
        settled = settled.and(release(ctx, id)?);
    }
    Ok(settled)
}

fn said_at(ctx: &ExecCtx, id: u64, index: u64) -> Result<Option<(String, String, String)>, Error> {
    let Some(partial) = crate::replies::read(ctx, id)? else {
        return Ok(None);
    };
    Ok(tool_use(&partial, index))
}

fn tool_use(partial: &crate::Partial, index: u64) -> Option<(String, String, String)> {
    let said = usize::try_from(index)
        .ok()
        .and_then(|index| partial.said.get(index).cloned());
    match said {
        Some(Said::ToolUse { id, name, input }) => Some((id, name, input)),
        Some(
            Said::Text(_)
            | Said::Thinking { .. }
            | Said::RedactedThinking(_)
            | Said::ServerToolUse { .. }
            | Said::ServerToolResult(_)
            | Said::Cited { .. },
        )
        | None => None,
    }
}

enum Showable {
    Fresh,
    Showing,
    Not,
}

fn showable(ctx: &ExecCtx, thread: &ThreadRow, call: &str) -> Result<Showable, Error> {
    if !call_id_fits(call) {
        return Ok(Showable::Not);
    }
    Ok(match CALLS.get(ctx, &(thread.id, call.to_owned()))? {
        None => Showable::Fresh,
        Some(row) if row.state == CallState::Showing => Showable::Showing,
        Some(_) => Showable::Not,
    })
}

pub(crate) async fn show(
    ctx: &Ctx,
    id: u64,
    index: u64,
    partial: &crate::Partial,
) -> Result<Settled, Error> {
    let Some((call, tool, input)) = tool_use(partial, index) else {
        return Ok(Settled::default());
    };
    let Some(entry) = tools::find(&tool).filter(|entry| entry.reads_forming_input) else {
        return Ok(Settled::default());
    };
    let owner = thread(ctx, id)?;
    let showable = showable(ctx, &owner, &call)?;
    if let Showable::Not = showable {
        return Ok(Settled::default());
    }
    let before = shown(ctx, id, &call)?;
    let seat = Seat {
        thread: id,
        agent: owner.agent,
        call: &call,
        shown: before.as_ref(),
    };
    let Ok(Show::Write { writes, shown }) = (entry.show)(ctx, &seat, &input) else {
        return Ok(Settled::default());
    };
    let runs = running(ctx, owner.agent)?.is_some();
    if owner.closed || !runs {
        return Ok(Settled::default());
    }
    if let Showable::Fresh = showable {
        opened_showing(ctx, id, index, &call, entry, &input)?;
    }
    SHOWN.put(ctx, &(id, call.clone()), &shown.to_string());
    match written(ctx, owner.agent, id, &call, OWN, writes).await {
        Ok(_) => Ok(Settled::default()),
        Err(error) => finish(ctx, id, index, &call, refusal(&error), true).await,
    }
}

fn opened_showing(
    ctx: &ExecCtx,
    id: u64,
    index: u64,
    call: &str,
    tool: &tools::Entry,
    input: &str,
) -> Result<(), Error> {
    let mut owner = thread(ctx, id)?;
    crate::usage::tools::started(ctx, &owner, call, tool.name)?;
    one_more_open(ctx, &mut owner);
    THREADS.put(ctx, &id, &owner);
    let row = CallRow {
        thread: id,
        id: call.to_owned(),
        tool: tool.name.to_owned(),
        input: input.to_owned(),
        made: ctx.env().height,
        state: CallState::Showing,
    };
    keep(ctx, &(id, call.to_owned()), &row)?;
    CALL_POSITIONS.put(ctx, &(id, call.to_owned()), &(owner.frames + 1, index));
    crate::public_activity::called(ctx, id, call, tool.does())?;
    let live = Live {
        call: call.to_owned(),
        outcome: None,
    };
    LIVE.put(ctx, &(id, index), &live)?;
    Ok(())
}

pub(crate) async fn dispatch(ctx: &Ctx, id: u64, index: u64) -> Result<Settled, Error> {
    let Some((formed, tool, _)) = said_at(ctx, id, index)? else {
        return Ok(Settled::default());
    };
    let written = tools::written_in(ctx, thread(ctx, id)?.agent, [tool.as_str()])?;
    crate::copies::ready(ctx, written).await?;
    let still_said = said_at(ctx, id, index)?.filter(|(call, _, _)| *call == formed);
    let Some((call, tool, input)) = still_said else {
        return Ok(Settled::default());
    };
    let finished = LIVE
        .get(ctx, &(id, index))?
        .is_some_and(|live| live.outcome.is_some());
    if finished {
        return Ok(Settled::default());
    }
    let mut owner = thread(ctx, id)?;
    let position = (owner.frames + 1, index);
    let placed = place(ctx, &mut owner, &call, &tool, &input, position)?;
    THREADS.put(ctx, &id, &owner);
    match placed {
        Placed::Refused { problem } => {
            let body = Body::Refused {
                call: call.clone(),
                tool,
                problem,
            };
            let showing = CALLS
                .get(ctx, &(id, call.clone()))?
                .is_some_and(|row| row.state == CallState::Showing);
            if showing {
                taken_back(ctx, id, &call, "its input was refused").await?;
                let outcome = Some(body.clone());
                LIVE.put(
                    ctx,
                    &(id, index),
                    &Live {
                        call: call.clone(),
                        outcome,
                    },
                )?;
                return finish_refused(ctx, id, &call);
            }
            let live = Live {
                call,
                outcome: Some(body),
            };
            LIVE.put(ctx, &(id, index), &live)?;
            Ok(Settled::default())
        }
        Placed::Relaying => {
            let live = Live {
                call: call.clone(),
                outcome: None,
            };
            LIVE.put(ctx, &(id, index), &live)?;
            run_call(ctx, id, index, call).await
        }
    }
}

fn finish_refused(ctx: &ExecCtx, id: u64, call: &str) -> Result<Settled, Error> {
    let height = ctx.env().height;
    mark(
        ctx,
        id,
        call,
        CallState::Done {
            height,
            failed: true,
        },
    )?;
    release(ctx, id)
}

fn is_voided(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    Ok(CALLS
        .get(ctx, &(id, call.to_owned()))?
        .is_some_and(|row| matches!(row.state, CallState::Voided { .. })))
}

pub(crate) async fn run_call(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: String,
) -> Result<Settled, Error> {
    if crate::gather::cancelled(ctx, id, &call)? {
        return cancelled_child(ctx, id, index, &call).await;
    }
    match is_read(ctx, id, &call)? {
        true => run_read(ctx, id, index, call).await,
        false => book_call(ctx, id, index, &call).await,
    }
}

async fn cancelled_child(ctx: &Ctx, id: u64, index: u64, call: &str) -> Result<Settled, Error> {
    let active = CALLS
        .get(ctx, &(id, call.to_owned()))?
        .is_some_and(|row| matches!(row.state, CallState::Relaying | CallState::Writing));
    if !active {
        return Ok(Settled::default());
    }
    finish(
        ctx,
        id,
        index,
        call,
        "the gather was cancelled before this call's result was delivered".into(),
        true,
    )
    .await
}

async fn book_call(ctx: &Ctx, id: u64, index: u64, call: &str) -> Result<Settled, Error> {
    let owner = thread(ctx, id)?;
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(Settled::default());
    };
    let resolved = tools::resolve(ctx, owner.agent, &row.tool).ok().flatten();
    let writes_in_place = resolved.as_ref().is_some_and(in_place);
    if !writes_in_place {
        let run = OwnRun::Call {
            thread: id,
            call: call.to_owned(),
            made: row.made,
        };
        if crate::own_runs::book_here(ctx, run).await.is_ok() {
            return Ok(Settled::default());
        }
    }
    if !ready_to_run(ctx, id, call, row.made).await? {
        return Ok(Settled::default());
    }
    run_now(ctx, id, index, call).await
}

pub(crate) fn booked_by_harness(ctx: &Ctx) -> bool {
    let env = ctx.env();
    let scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let by_harness = env
        .sending_program()
        .is_ok_and(|program| program == env.program);
    scheduled && by_harness
}

pub(crate) async fn run_booked_call(
    ctx: &Ctx,
    id: u64,
    call: String,
    made: u64,
) -> Result<(), Error> {
    if !booked_by_harness(ctx) {
        return Err(unauthorized(
            "a tool call runs only as harness's own scheduled run",
        ));
    }
    if !ready_to_run(ctx, id, &call, made).await? {
        return Ok(());
    }
    let index = live_index(ctx, id, &call)?;
    let settled = run_now(ctx, id, index, &call).await?;
    went_on(ctx, id, settled).await
}

pub(crate) async fn unran(
    ctx: &Ctx,
    id: u64,
    call: String,
    made: u64,
    why: String,
) -> Result<(), Error> {
    if !still_booked(ctx, id, &call, made)? {
        return Ok(());
    }
    let index = live_index(ctx, id, &call)?;
    let text = format!("harness's run of this call was refused, so it did nothing: {why}");
    let settled = finish(ctx, id, index, &call, text, true).await?;
    went_on(ctx, id, settled).await
}

// takes the files a call's run reads, and says whether the call is still this run's: while it took
// them another run may have had the call for its own, or ended it
async fn ready_to_run(ctx: &Ctx, id: u64, call: &str, made: u64) -> Result<bool, Error> {
    let agent = thread(ctx, id)?.agent;
    let mut files = crate::copies::settings(ctx, [agent])?;
    files.extend(written_in(ctx, id, agent, [call.to_owned()])?);
    crate::copies::ready(ctx, files).await?;
    still_booked(ctx, id, call, made)
}

fn still_booked(ctx: &ExecCtx, id: u64, call: &str, made: u64) -> Result<bool, Error> {
    let row = CALLS.get(ctx, &(id, call.to_owned()))?;
    Ok(row.is_some_and(|row| row.state == CallState::Relaying && row.made == made))
}

async fn went_on(ctx: &Ctx, id: u64, settled: Settled) -> Result<(), Error> {
    match settled.carry_on {
        true => {
            converse(ctx, id).await;
            Ok(())
        }
        false => crate::resting::rest(ctx, id).await,
    }
}

async fn run_now(ctx: &Ctx, id: u64, index: u64, call: &str) -> Result<Settled, Error> {
    if crate::gather::cancelled(ctx, id, call)? {
        return cancelled_child(ctx, id, index, call).await;
    }
    let (text, answered) = match perform(ctx, id, call).await? {
        Performed::Result((text, failed)) => (text, Answer::Result { failed }),
        Performed::Started(text) => (text, Answer::Started),
        Performed::Gather(settled) => return Ok(settled),
    };
    if reported_lost(ctx, id, call)? {
        let text = format!(
            "call {call} was answered after harness reported its answer lost, and the model is not told again: {text}"
        );
        notice(ctx, id, text)?;
        return Ok(Settled::default());
    }
    finished(ctx, id, index, call, Done::Said { text, answered }).await
}

fn is_read(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(false);
    };
    let agent = thread(ctx, id)?.agent;
    Ok(match tools::resolve(ctx, agent, &row.tool) {
        Ok(Some(tools::Resolved::Native(entry))) => matches!(entry.act, tools::Act::Read(_)),
        Ok(Some(tools::Resolved::File(file))) => file.reads(),
        Ok(None) | Err(_) => false,
    })
}

pub(crate) async fn run_read(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: String,
) -> Result<Settled, Error> {
    let mut tickets = Vec::new();
    let answered = match program_reply(ctx, id, &call, &mut tickets).await {
        Ok(reply) => tool_read(ctx, id, &call, reply, &mut tickets).await,
        Err(error) => Err(error),
    };
    let settled = recorded(ctx, id, index, &call, answered).await;
    for ticket in tickets {
        ctx.blob_release_lines(::program::kernel::read_line(ticket));
    }
    settled
}

async fn program_reply(
    ctx: &Ctx,
    id: u64,
    call: &str,
    tickets: &mut Vec<Ticket>,
) -> Result<Option<reads::Read>, Error> {
    let row = CALLS.get(ctx, &(id, call.to_owned()))?;
    let queried = row.and_then(|row| tools::interface::queried(ctx, &row.tool, &row.input));
    let Some(queried) = queried else {
        return Ok(None);
    };
    let agent = thread(ctx, id)?.agent;
    let asked = reads::Op::Read {
        target: queried.program.clone(),
        query: tools::interface::asked_of(ctx, agent, &queried)?,
    };
    let answered = asked_of_reads(ctx, id, call, &asked, tickets).await?;
    let reply = abi::decode::<reads::Read>(&answered).map_err(::program::kernel::error_from)?;
    Ok(Some(reply))
}

async fn tool_read(
    ctx: &Ctx,
    id: u64,
    call: &str,
    reply: Option<reads::Read>,
    tickets: &mut Vec<Ticket>,
) -> Result<Vec<u8>, Error> {
    let tool = match &reply {
        Some(reply) => crate::Query::Replied {
            thread: id,
            call: call.to_owned(),
            reply: reply.entry.id,
        },
        None => crate::Query::Tool {
            thread: id,
            call: call.to_owned(),
        },
    };
    let asked = reads::Op::Read {
        target: ctx.env().program.clone(),
        query: abi::encode(&tool),
    };
    let answered = asked_of_reads(ctx, id, call, &asked, tickets).await?;
    let Some(reply) = reply else {
        return Ok(answered);
    };
    let words = abi::decode::<reads::Read>(&answered).map_err(::program::kernel::error_from)?;
    Ok(abi::encode(&reads::Read {
        entry: words.entry,
        at: reply.at,
    }))
}

async fn asked_of_reads(
    ctx: &Ctx,
    id: u64,
    call: &str,
    asked: &reads::Op,
    tickets: &mut Vec<Ticket>,
) -> Result<Vec<u8>, Error> {
    let writing = CALLS
        .get(ctx, &(id, call.to_owned()))?
        .is_some_and(|row| row.state == CallState::Writing);
    if writing {
        crate::resume::awaiting(ctx, id, call);
    }
    let mut reading = ctx.call_raw(reads::PROGRAM, abi::encode(asked));
    tickets.push(reading.ticket()?);
    reading.await
}

async fn recorded(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    answered: Result<Vec<u8>, Error>,
) -> Result<Settled, Error> {
    if is_voided(ctx, id, call)? {
        return released_as_it_ends(ctx, id, call);
    }
    if crate::gather::cancelled(ctx, id, call)? {
        return cancelled_child(ctx, id, index, call).await;
    }
    let decoded = answered.and_then(|bytes| {
        abi::decode::<reads::Read>(&bytes).map_err(::program::kernel::error_from)
    });
    let read = match decoded {
        Ok(read) => unready(ctx, id)?.map_or(Ok(read), Err),
        Err(error) => Err(refusal(&error)),
    };
    if reported_lost(ctx, id, call)? {
        let text = format!(
            "call {call} was answered after harness reported its answer lost, and the model is not told again"
        );
        notice(ctx, id, text)?;
        return Ok(Settled::default());
    }
    let done = match read {
        Ok(read) => held_read(ctx, id, call, &read),
        Err(text) => Done::Said {
            text,
            answered: Answer::Result { failed: true },
        },
    };
    finished(ctx, id, index, call, done).await
}

// a call taken back before it did anything was let go then (`void_reply`), one that had begun as it
// ends
fn released_as_it_ends(ctx: &ExecCtx, id: u64, call: &str) -> Result<Settled, Error> {
    let key = (id, call.to_owned());
    let had_begun = AWAITED.has(ctx, &key);
    AWAITED.remove(ctx, &key);
    match had_begun {
        true => release(ctx, id),
        false => Ok(Settled::default()),
    }
}

fn held_read(ctx: &ExecCtx, id: u64, call: &str, read: &reads::Read) -> Done {
    let blob = read.entry.id;
    let line = tools::held_for(id, call);
    let kept = ctx
        .blob_get(blob)
        .map(|held| ctx.blob_put_on(HashKind::Sha256, held.kind, held.body, line));
    match (kept, ctx.blob_stat(blob)) {
        (Some(Ok(put)), Some(header)) if put == blob => Done::Read {
            blob,
            len: header.len,
            at: read.at,
        },
        (Some(Err(error)), _) => Done::Said {
            text: format!("holding the read's result failed: {}", refusal(&error)),
            answered: Answer::Result { failed: true },
        },
        _ => Done::Said {
            text: format!(
                "the read's result, blob {}, is not held",
                abi::hex(blob.digest())
            ),
            answered: Answer::Result { failed: true },
        },
    }
}

fn unready(ctx: &ExecCtx, id: u64) -> Result<Option<String>, Error> {
    let owner = thread(ctx, id)?;
    let runs = running(ctx, owner.agent)?.is_some();
    Ok(match (owner.closed, runs) {
        (true, _) => Some("the thread closed before the call ran".to_owned()),
        (false, false) => Some(STOPPED.to_owned()),
        (false, true) => None,
    })
}

// a frame that comes back to a call harness already failed as lost (its code read as changed
// while this frame still awaited) records nothing more, as the model has the call's result
fn reported_lost(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    let key = (id, call.to_owned());
    let awaited = AWAITED.get(ctx, &key)?.is_some();
    AWAITED.remove(ctx, &key);
    let state = CALLS.get(ctx, &key)?.map(|row| row.state);
    Ok(match state {
        Some(CallState::Done { .. }) => true,
        Some(CallState::Voided { .. }) => !awaited,
        Some(CallState::Relaying | CallState::Writing | CallState::Showing) | None => false,
    })
}

pub(crate) async fn closed(
    ctx: &Ctx,
    id: u64,
    call: &str,
    said: Result<String, String>,
) -> Result<bool, Error> {
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(false);
    };
    match row.state {
        CallState::Writing => {
            let index = live_index(ctx, id, call)?;
            let failed = said.is_err();
            let text = said.unwrap_or_else(|why| why);
            finish(ctx, id, index, call, text, failed).await?;
            Ok(true)
        }
        CallState::Voided { .. } => {
            release(ctx, id)?;
            Ok(true)
        }
        CallState::Relaying | CallState::Showing | CallState::Done { .. } => Ok(false),
    }
}

pub(crate) async fn answered_late(
    ctx: &Ctx,
    id: u64,
    call: &str,
    said: Result<String, String>,
) -> Result<(), Error> {
    AWAITED.remove(ctx, &(id, call.to_owned()));
    if closed(ctx, id, call, said).await? {
        converse(ctx, id).await;
    }
    Ok(())
}

fn in_place(tool: &Resolved) -> bool {
    matches!(tool, Resolved::Native(entry) if entry.name == <tools::files::Write as tools::Tool>::NAME)
}

enum Ready {
    Closed,
    Stopped,
    Unknown,
    Broken(String),
    Runs(Resolved),
}

fn ready(
    thread: &ThreadRow,
    runs: bool,
    resolve: impl FnOnce() -> Result<Option<Resolved>, String>,
) -> Ready {
    match (thread.closed, runs) {
        (true, _) => Ready::Closed,
        (false, false) => Ready::Stopped,
        (false, true) => match resolve() {
            Ok(Some(tool)) => Ready::Runs(tool),
            Ok(None) => Ready::Unknown,
            Err(problem) => Ready::Broken(problem),
        },
    }
}

enum Performed {
    Result((String, bool)),
    Started(String),
    Gather(Settled),
}

async fn perform(ctx: &Ctx, id: u64, call: &str) -> Result<Performed, Error> {
    let mut started = Vec::new();
    Ok(match performed(ctx, id, call, &mut started).await? {
        Performed::Result((text, failed)) => {
            Performed::Result((crate::under_way::followed(text, &started), failed))
        }
        other => other,
    })
}

// the files the tools of these calls, and of those a gather among them makes, may be written in
fn written_in(
    ctx: &QueryCtx,
    id: u64,
    agent: AccountNumber,
    calls: impl IntoIterator<Item = String>,
) -> Result<Vec<String>, Error> {
    let mut called = Vec::new();
    for call in calls {
        let Some(row) = CALLS.get(ctx, &(id, call))? else {
            continue;
        };
        let gathers = row.tool == <tools::gather::Gather as tools::Tool>::NAME;
        if gathers {
            called.extend(tools::gather::named(&row.input));
        }
        called.push(row.tool);
    }
    tools::written_in(ctx, agent, called.iter().map(String::as_str))
}

// the files the tools of a conversation's calls that did not run yet may be written in
pub(crate) fn unrun(ctx: &QueryCtx, id: u64, agent: AccountNumber) -> Result<Vec<String>, Error> {
    written_in(ctx, id, agent, relaying(ctx, id)?)
}

async fn performed(
    ctx: &Ctx,
    id: u64,
    call: &str,
    started: &mut Vec<UnderWay>,
) -> Result<Performed, Error> {
    let owner = thread(ctx, id)?;
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(Performed::Result((
            format!("call {call} is not open"),
            true,
        )));
    };
    let runs = running(ctx, owner.agent)?.is_some();
    let resolve = || tools::resolve(ctx, owner.agent, &row.tool);
    let tool = match ready(&owner, runs, resolve) {
        Ready::Closed => {
            let words = match take_back(ctx, &owner, &row).await? {
                TakenBack::NothingShown | TakenBack::Stays => "",
                TakenBack::Undone => ", and what it showed was taken back",
                TakenBack::Refused(_) => ", and taking back what it showed failed",
            };
            return Ok(Performed::Result((
                format!("the thread closed before the call ran{words}"),
                true,
            )));
        }
        Ready::Stopped => {
            return Ok(Performed::Result((
                "the agent stopped running here before the call ran: its script no longer calls harness, or it is not active".to_owned(),
                true,
            )));
        }
        Ready::Unknown => {
            return Ok(Performed::Result((no_tool(&row.tool), true)));
        }
        Ready::Broken(problem) => return Ok(Performed::Result((problem, true))),
        Ready::Runs(tool) => tool,
    };
    let input: Value = serde_json::from_str(&row.input).unwrap_or(Value::Null);
    let before = shown(ctx, id, call)?;
    let seat = Seat {
        thread: id,
        agent: owner.agent,
        call,
        shown: before.as_ref(),
    };
    let does = tool.does(&input);
    let render: tools::Renders = match &tool {
        Resolved::Native(entry) => entry.render,
        Resolved::File(_) => |_, output| tools::acknowledged(output),
    };
    let mut next = match tool {
        Resolved::Native(entry) => match entry.act {
            tools::Act::Run(run) => run(ctx, &seat, input),
            tools::Act::Read(_) => Err(wrong_state(format!(
                "{} reads off the block path, through $reads",
                entry.name
            ))),
        },
        Resolved::File(file) => tools::file::run(ctx, &seat, *file, input),
    };
    let mut owed = Some(crate::owed::owed_in(&row.input)).filter(|owed| !owed.is_empty());
    let mut sent = false;
    loop {
        let sends_more = !matches!(next, Ok(Run::Done(_)) | Err(_));
        let let_go = sent && sends_more && !AWAITED.has(ctx, &(id, call.to_owned()));
        if let_go {
            let text = "harness waited for it no more, so its next step was not sent";
            return Ok(Performed::Result((text.to_owned(), true)));
        }
        sent = true;
        let (writes, after, step) = match next {
            Ok(Run::Gather(calls)) => {
                mark(ctx, id, call, CallState::Writing)?;
                return Ok(Performed::Gather(
                    crate::gather::run(ctx, id, call, calls).await?,
                ));
            }
            Ok(Run::Done(value)) => return Ok(Performed::Result((value.to_string(), false))),
            Ok(Run::Files { files, then }) => {
                mark(ctx, id, call, CallState::Writing)?;
                crate::resume::awaiting(ctx, id, call);
                let read = files
                    .iter()
                    .map(|(path, at)| files_contract::client::read_all(ctx, path, *at));
                let read: Result<Vec<_>, Error> = all(read).await.into_iter().collect();
                next = read.and_then(|read| then(ctx, read));
                continue;
            }
            Ok(Run::Outside {
                target,
                query,
                then,
            }) => {
                mark(ctx, id, call, CallState::Writing)?;
                crate::resume::awaiting(ctx, id, call);
                let answer = ctx.query_outside_raw(target, query).await;
                next = then(ctx, answer);
                continue;
            }
            Ok(Run::Streamed { request, about }) => {
                let opened =
                    watches::open(ctx, &owner, call, &row.tool, request, about, &does).await;
                return Ok(match opened {
                    Ok(value) => Performed::Started(value.to_string()),
                    Err(error) => Performed::Result((refusal(&error), true)),
                });
            }
            Ok(Run::Model { request, then }) => {
                mark(ctx, id, call, CallState::Writing)?;
                let waiter = Waiter::call(id, call, OWN);
                crate::resume::awaiting(ctx, id, call);
                let_go::asks(ctx, &waiter, Holder::Model);
                let answer = ctx
                    .call_raw(model_contract::PROGRAM, abi::encode(&request))
                    .await;
                let_go::asks_no_more(ctx, &waiter);
                ctx.blob_release_lines(tools::held_for(id, call));
                next = answer.and_then(|output| then(ctx, &output));
                continue;
            }
            Ok(Run::Write(writes)) => (writes, After::Render(render), None),
            Ok(Run::Read { writes, read }) => (writes, After::Read(read), None),
            Ok(Run::Then { writes, then }) => (writes, After::Then(then), None),
            Ok(Run::Step { step, writes, then }) => (writes, After::Then(then), step),
            Err(error) => return Ok(Performed::Result((refusal(&error), true))),
        };
        if let Err(error) = crate::conversations::in_place(ctx, &owner, &writes) {
            return Ok(Performed::Result((refusal(&error), true)));
        }
        let mut said = writes.iter();
        let buried = said.try_for_each(|write| {
            crate::buried::refused(ctx, owner.agent, &write.target, &write.payload)
        });
        if let Err(error) = buried {
            return Ok(Performed::Result((refusal(&error), true)));
        }
        let answering = match crate::owed::answering(ctx, owner.agent, owed.take(), &writes) {
            Ok(answering) => answering,
            Err(error) => return Ok(Performed::Result((refusal(&error), true))),
        };
        mark(ctx, id, call, CallState::Writing)?;
        crate::resume::awaiting(ctx, id, call);
        let post_call = crate::gather::origin(ctx, id, call)?;
        let posts = crate::agents::posts_in(ctx, &writes)?;
        let is_an_op = row.tool == <tools::interface::Call as tools::Tool>::NAME;
        let chunks = match is_an_op {
            true => crate::taken::chunks(ctx, &writes)?,
            false => Vec::new(),
        };
        let asks_a_signer = (ctx.env().role(abi::role::APPROVALS))
            .is_ok_and(|asks| writes.iter().any(|to| to.target == *asks));
        let acts = is_an_op && posts.is_empty() && !asks_a_signer;
        let mut also = Vec::new();
        let wrote = written(ctx, owner.agent, id, call, OWN, writes).await;
        if wrote.is_ok() {
            crate::taken::end_custody(ctx, owner.agent, chunks).await?;
            crate::agents::own_posts(ctx, owner.agent, id, &post_call, &posts);
            match answering {
                Answering::Hands { owed, to } => crate::owed::hand(ctx, owner.agent, &owed, to)?,
                Answering::Says { closes, leaves } => {
                    crate::owed::mark(ctx, owner.agent, &closes)?;
                    also.push(("still_owed", crate::owed::left(ctx, id, &leaves)?));
                }
            }
            if acts {
                also.push(("sent_by", crate::owed::sent_by(ctx, id, owner.agent)?));
            }
        }
        ctx.blob_release_lines(tools::held_for(id, call));
        let output = match (wrote, step) {
            (Ok(wrote), _) => {
                started.extend(wrote.started);
                wrote.output
            }
            (Err(error), None) => return Ok(Performed::Result((refusal(&error), true))),
            (Err(error), Some(step)) => {
                return Ok(Performed::Result((
                    format!("{step}: {}", refusal(&error)),
                    true,
                )));
            }
        };
        // what it did is kept until its turn is recorded, for a reply that starts over
        SHOWN.put(ctx, &(id, call.to_owned()), &row.input);
        let read = match after {
            After::Render(render) => render(ctx, &output),
            After::Read(read) => read(&output),
            After::Then(then) => {
                next = then(ctx, &output);
                continue;
            }
        };
        return Ok(match read {
            Ok(mut value) => {
                if let Some(answer) = value.as_object_mut() {
                    let said = (also.into_iter()).filter_map(|(key, said)| Some((key, said?)));
                    answer.extend(said.map(|(key, said)| (key.to_owned(), said.into())));
                }
                Performed::Result((value.to_string(), false))
            }
            Err(refused) => Performed::Result((refusal(&refused), true)),
        });
    }
}

// what follows a run's writes: the call's result read from the last one's output, or the run the
// output leads to
enum After {
    Render(tools::Renders),
    Read(tools::Reading),
    Then(tools::Following),
}

pub(crate) async fn finish(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    text: String,
    failed: bool,
) -> Result<Settled, Error> {
    let answered = Answer::Result { failed };
    finished(ctx, id, index, call, Done::Said { text, answered }).await
}

pub(crate) async fn finish_started(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    text: String,
) -> Result<Settled, Error> {
    let answered = Answer::Started;
    finished(ctx, id, index, call, Done::Said { text, answered }).await
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Result { failed: bool },
    Started,
}

impl Answer {
    fn failed(self) -> bool {
        self == Answer::Result { failed: true }
    }
}

enum Done {
    Said { text: String, answered: Answer },
    Read { blob: BlobId, len: u64, at: u64 },
}

async fn finished(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    done: Done,
) -> Result<Settled, Error> {
    let key = (id, call.to_owned());
    let Some(mut row) = CALLS.get(ctx, &key)? else {
        return Ok(Settled::default());
    };
    let done = match done {
        Done::Said { text, answered } if answered.failed() => {
            let text = crate::gather::failed_projection(ctx, id, call, &text)?.unwrap_or(text);
            let ready = tools::sign::after(ctx, id, &row, &text);
            let text = told_which_is_it(thread(ctx, id)?.agent, text);
            let text = match ready {
                Some(request) => format!("{text}. {request}"),
                None => text,
            };
            Done::Said { text, answered }
        }
        done => done,
    };
    let read_failed = crate::gather::failed(ctx, id, call)?;
    let (made, tool) = (row.id.clone(), row.tool.clone());
    let (result, failed) = match done {
        Done::Said { text, answered } => {
            if answered == Answer::Started {
                STARTED.insert(ctx, &key);
            }
            let failed = answered.failed();
            let arrived = Body::Arrived {
                call: made,
                tool,
                text,
                failed,
            };
            (arrived, failed)
        }
        Done::Read { blob, len, at } => (
            Body::Read {
                call: made,
                tool,
                blob,
                len,
                at,
            },
            read_failed,
        ),
    };
    row.state = CallState::Done {
        height: ctx.env().height,
        failed,
    };
    ran(&mut row);
    keep(ctx, &key, &row)?;
    let mut owner = thread(ctx, id)?;
    crate::usage::tools::finished(ctx, &owner, call, &row.tool, failed)?;
    one_fewer_open(ctx, &mut owner);
    THREADS.put(ctx, &id, &owner);
    let quiet = QUIET.has(ctx, &key);
    QUIET.remove(ctx, &key);
    if let Some(settled) = Box::pin(crate::gather::finished(ctx, id, call, &result, failed)).await?
    {
        return Ok(settled);
    }
    let succeeded_quietly = quiet && !failed;
    if succeeded_quietly {
        crate::gather::forget(ctx, id, call)?;
        STARTED.remove(ctx, &key);
        SHOWN.remove(ctx, &key);
        crate::pictures::dropped(ctx, id, call)?;
        let carry_on = owner.asking == Asking::Idle && owner.due();
        return Ok(Settled { carry_on });
    }
    let live = LIVE.get(ctx, &(id, index))?;
    let unrecorded = live.is_some_and(|live| live.call == call);
    if unrecorded {
        LIVE.put(
            ctx,
            &(id, index),
            &Live {
                call: call.to_owned(),
                outcome: Some(result),
            },
        )?;
        return Ok(Settled::default());
    }
    rests(ctx, &key);
    arrived(ctx, &key, owner, result)
}

pub(crate) fn rests(ctx: &ExecCtx, key: &(u64, String)) -> bool {
    let detached = !WAITED.has(ctx, key);
    WAITED.remove(ctx, key);
    if detached {
        STARTED.remove(ctx, key);
    }
    STARTED.has(ctx, key)
}

pub(crate) fn asks_nothing(ctx: &ExecCtx, id: u64, body: &Body) -> bool {
    let Body::Arrived { call, .. } = body else {
        return false;
    };
    let key = (id, call.clone());
    let started = STARTED.has(ctx, &key);
    STARTED.remove(ctx, &key);
    started
}
