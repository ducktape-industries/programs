//! Tool calls run independently of the model. A reply acknowledges each accepted call (a nil tool
//! with its fixed answer); results enter as inputs of their own, held until their reply is recorded,
//! a nil tool's only on failure. A tool may show partial input and take it back if the reply restarts.
use ::program::{
    BlobId, Cause, Ctx, Error, ExecCtx, HashKind, QueryCtx, Ticket, unauthorized, wrong_state,
};
use abi::role::egress;
use abi::role::reads;
use serde_json::Value;

use crate::agents::{running, thread};
use crate::state::{
    AWAITED, CALL_POSITIONS, CALLS, FRAMES, LIVE, Live, SHOWN, THREADS, WITH_OPEN_CALLS,
};
use crate::tools::{self, Resolved, Run, Seat, Show, Undo, Write};
use crate::turns::{append, converse, say_with};
use crate::watches;
use crate::{Asking, Body, CallRow, CallState, Op, Said, ThreadRow};

pub(crate) fn refusal(error: &Error) -> String {
    format!("{}: {}", error.code, error.message)
}

const TURN_ENDS: store::Set<(u64, String)> = store::Set::new("call-turn-end/");
pub(crate) const QUIET: store::Set<(u64, String)> = store::Set::new("call-quiet/");
pub(crate) const WAITED: store::Set<(u64, String)> = store::Set::new("call-waited/");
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

fn planned(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    call: &str,
    tool: &str,
    input: &str,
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
    let resolved = tools::resolve(ctx, thread.agent, tool)?
        .ok_or_else(|| format!("there is no tool named {tool}"))?;
    let input: Value = serde_json::from_str(input).map_err(|_| invalid_json(input))?;
    match &resolved {
        Resolved::Native(entry) => (entry.check)(&input)?,
        Resolved::File(file) => file.check(&input)?,
    }
    Ok(())
}

fn invalid_json(input: &str) -> String {
    serde_json::json!({ "INVALID_JSON": input }).to_string()
}

pub(crate) enum Placed {
    Refused(Body),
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
    if let Err(problem) = planned(ctx, thread, call, tool, input) {
        let refused = Body::Refused {
            call: call.to_owned(),
            tool: tool.to_owned(),
            problem,
        };
        if new_call {
            CALLS.put(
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
            );
        }
        crate::public_activity::called(ctx, thread.id, call);
        return Ok(Placed::Refused(refused));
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
    CALLS.put(ctx, &key, &row);
    crate::public_activity::called(ctx, thread.id, call);
    Ok(Placed::Relaying)
}

fn mark(ctx: &ExecCtx, id: u64, call: &str, state: CallState) -> Result<(), Error> {
    let key = (id, call.to_owned());
    if let Some(mut row) = CALLS.get(ctx, &key)? {
        if matches!(state, CallState::Done { .. } | CallState::Voided { .. }) {
            ran(&mut row);
        }
        row.state = state;
        CALLS.put(ctx, &key, &row);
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

async fn written(
    ctx: &Ctx,
    agent: u64,
    thread: u64,
    call: &str,
    writes: Vec<Write>,
) -> Result<Vec<u8>, Error> {
    let mut output = Vec::new();
    for write in writes {
        relayable(ctx, &write.target, &write.payload, write.rollback)?;
        let request = crate::usage::egress::request(ctx, &write.target, &write.payload);
        let started = ctx.env().time;
        let answer = ctx.call_raw_as(agent, write.target, write.payload).await;
        if let Some(request) = request {
            crate::usage::egress::called(ctx, thread, call, &request, started, &answer)?;
        }
        output = answer?;
    }
    Ok(output)
}

// each program here takes the program an op came from as who sent it, and an agent's write
// reaches it from harness, so the agent would act as harness there
pub(crate) fn relayable(
    ctx: &QueryCtx,
    target: &str,
    payload: &[u8],
    rollback: bool,
) -> Result<(), Error> {
    crate::deploy::validate(ctx, target, payload, rollback)?;
    if target == chat::PROGRAM {
        crate::citations::validate(ctx, payload)?;
        crate::pasted_code::validate(payload)?;
    }
    let env = ctx.env();
    let bound = |role: &str| env.roles.get(role).is_some_and(|program| program == target);
    let an_op_of_harness_itself = target == env.program && harness_own(payload);
    let why = if bound(abi::role::SCHEDULER) {
        "the scheduler would run what it schedules as harness: book a run with schedule_run, list runs with schedule_list and cancel one with schedule_cancel"
    } else if bound(abi::role::AWAITS) {
        "awaits would take it as harness answering a call"
    } else if target == attribution::PROGRAM {
        "attribution would take it as harness's own registration or attribution"
    } else if an_op_of_harness_itself {
        "harness takes this op only from attribution, egress or the scheduler"
    } else if target == forge::PROGRAM && watches(payload) {
        "forge would take it as harness's own watcher: wait for a ref or a change with wait_for"
    } else if target == files::PROGRAM && files_watches(payload) {
        "files would take it as harness's own watcher: wait for a path with wait_for"
    } else if bound(abi::role::EGRESS) && streams(payload) {
        "egress would hand each event of the answer to harness: ask for the answer whole"
    } else {
        return Ok(());
    };
    Err(unauthorized(format!(
        "harness does not send an agent's op to {target}: {why}"
    )))
}

fn harness_own(payload: &[u8]) -> bool {
    matches!(
        abi::decode::<Op>(payload),
        Ok(Op::Attributed(_)
            | Op::Streamed { .. }
            | Op::StreamedBatch { .. }
            | Op::RunBooked
            | Op::RunCall { .. }
            | Op::Watch { .. }
            | Op::Heard { .. })
    )
}

fn watches(payload: &[u8]) -> bool {
    matches!(
        abi::decode::<forge::Op>(payload),
        Ok(forge::Op::Watch { .. })
    )
}

fn files_watches(payload: &[u8]) -> bool {
    matches!(
        abi::decode::<files::Op>(payload),
        Ok(files::Op::Watch { .. })
    )
}

fn streams(payload: &[u8]) -> bool {
    matches!(
        abi::decode::<egress::Op>(payload),
        Ok(egress::Op::Request {
            delivery: egress::Delivery::Events { .. } | egress::Delivery::Batches { .. },
            ..
        })
    )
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
        match written(ctx, thread.agent, thread.id, &row.id, writes).await {
            Ok(_) => TakenBack::Undone,
            Err(error) => TakenBack::Refused(error),
        },
    )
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
    crate::pictures::dropped(ctx, id, call);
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
    }
}

fn one_fewer_open(ctx: &ExecCtx, owner: &mut ThreadRow) {
    owner.open_calls = owner.open_calls.saturating_sub(1);
    if owner.open_calls == 0 {
        WITH_OPEN_CALLS.remove(ctx, &owner.id);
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
    for (key, row) in CALLS.scan(ctx, CALLS.prefix_of(&id))? {
        if row.state != CallState::Relaying {
            continue;
        }
        let call = row.id.clone();
        let switched = since.is_some_and(|since| row.made < since);
        let lapsed = height > row.made.saturating_add(egress::DEFAULT_WAIT);
        let lost = switched || lapsed;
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
            CallState::Showing => {
                taken_back(ctx, id, &row.id, why).await?;
                voided(ctx, id, &row.id)?;
                settled = settled.and(release(ctx, id)?);
            }
            CallState::Relaying | CallState::Writing => {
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
        opened_showing(ctx, id, index, &call, &tool, &input)?;
    }
    SHOWN.put(ctx, &(id, call.clone()), &shown.to_string());
    match written(ctx, owner.agent, id, &call, writes).await {
        Ok(_) => Ok(Settled::default()),
        Err(error) => finish(ctx, id, index, &call, refusal(&error), true).await,
    }
}

fn opened_showing(
    ctx: &ExecCtx,
    id: u64,
    index: u64,
    call: &str,
    tool: &str,
    input: &str,
) -> Result<(), Error> {
    let mut owner = thread(ctx, id)?;
    crate::usage::tools::started(ctx, &owner, call, tool)?;
    one_more_open(ctx, &mut owner);
    THREADS.put(ctx, &id, &owner);
    let row = CallRow {
        thread: id,
        id: call.to_owned(),
        tool: tool.to_owned(),
        input: input.to_owned(),
        made: ctx.env().height,
        state: CallState::Showing,
    };
    CALLS.put(ctx, &(id, call.to_owned()), &row);
    CALL_POSITIONS.put(ctx, &(id, call.to_owned()), &(owner.frames + 1, index));
    crate::public_activity::called(ctx, id, call);
    let live = Live {
        call: call.to_owned(),
        outcome: None,
    };
    LIVE.put(ctx, &(id, index), &live)?;
    Ok(())
}

pub(crate) async fn dispatch(ctx: &Ctx, id: u64, index: u64) -> Result<Settled, Error> {
    let Some((call, tool, input)) = said_at(ctx, id, index)? else {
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
        Placed::Refused(body) => {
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
    let row = CALLS.get(ctx, &(id, call.to_owned()))?;
    let resolved = row
        .as_ref()
        .and_then(|row| tools::resolve(ctx, owner.agent, &row.tool).ok().flatten());
    let writes_in_place = resolved.as_ref().is_some_and(in_place);
    if let Some(row) = row.filter(|_| !writes_in_place) {
        let later = Op::RunCall {
            thread: id,
            call: call.to_owned(),
            made: row.made,
        };
        let env = ctx.env();
        let next = env.height.saturating_add(1);
        if ctx
            .schedule(next, env.program.clone(), &later)
            .await
            .is_ok()
        {
            return Ok(Settled::default());
        }
    }
    run_now(ctx, id, index, call).await
}

pub(crate) async fn run_booked_call(
    ctx: &Ctx,
    id: u64,
    call: String,
    made: u64,
) -> Result<(), Error> {
    let env = ctx.env();
    let scheduled = matches!(env.cause, Cause::Scheduled { .. });
    let by_harness = env
        .sending_program()
        .is_ok_and(|program| program == env.program);
    let booked_by_harness = scheduled && by_harness;
    if !booked_by_harness {
        return Err(unauthorized(
            "a tool call runs only as harness's own scheduled run",
        ));
    }
    let still_booked = CALLS.get(ctx, &(id, call.clone()))?.is_some_and(|row| {
        let waiting = matches!(row.state, CallState::Relaying | CallState::Voided { .. });
        waiting && row.made == made
    });
    if !still_booked {
        return Ok(());
    }
    let index = live_index(ctx, id, &call)?;
    let settled = run_now(ctx, id, index, &call).await?;
    match settled.carry_on {
        true => converse(ctx, id).await,
        false => {
            crate::conversations::retire(ctx, id)?;
            crate::idle_compaction::arm(ctx, id).await?;
        }
    }
    Ok(())
}

async fn run_now(ctx: &Ctx, id: u64, index: u64, call: &str) -> Result<Settled, Error> {
    if is_voided(ctx, id, call)? {
        return release(ctx, id);
    }
    if crate::gather::cancelled(ctx, id, call)? {
        return cancelled_child(ctx, id, index, call).await;
    }
    let (text, failed) = match perform(ctx, id, call).await? {
        Performed::Result(result) => result,
        Performed::Gather(settled) => return Ok(settled),
    };
    if reported_lost(ctx, id, call)? {
        let text = format!(
            "call {call} was answered after harness reported its answer lost, and the model is not told again: {text}"
        );
        notice(ctx, id, text)?;
        return Ok(Settled::default());
    }
    finish(ctx, id, index, call, text, failed).await
}

fn is_read(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    let row = CALLS.get(ctx, &(id, call.to_owned()))?;
    let entry = row.and_then(|row| tools::find(&row.tool));
    Ok(entry.is_some_and(|entry| matches!(entry.act, tools::Act::Read(_))))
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
        crate::resume::awaiting(
            ctx,
            id,
            call,
            &[Write {
                target: reads::PROGRAM.into(),
                payload: abi::encode(asked),
                rollback: false,
            }],
        )
        .await;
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
        return release(ctx, id);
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
        Err(text) => Done::Said { text, failed: true },
    };
    finished(ctx, id, index, call, done).await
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
            failed: true,
        },
        _ => Done::Said {
            text: format!(
                "the read's result, blob {}, is not held",
                abi::hex(blob.digest())
            ),
            failed: true,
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

// a call whose write's answer is lost: a writing call fails with why, in its reply's place while
// the reply is still coming, and a voided one lets its turn go on
pub(crate) async fn lost(ctx: &Ctx, id: u64, call: &str, why: String) -> Result<bool, Error> {
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(false);
    };
    match row.state {
        CallState::Writing => {
            let index = live_index(ctx, id, call)?;
            finish(ctx, id, index, call, why, true).await?;
            Ok(true)
        }
        CallState::Voided { .. } => {
            release(ctx, id)?;
            Ok(true)
        }
        CallState::Relaying | CallState::Showing | CallState::Done { .. } => Ok(false),
    }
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
    Gather(Settled),
}

async fn perform(ctx: &Ctx, id: u64, call: &str) -> Result<Performed, Error> {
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
            return Ok(Performed::Result((
                format!("there is no tool named {}", row.tool),
                true,
            )));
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
    let render: fn(&[u8]) -> Result<Value, Error> = match &tool {
        Resolved::Native(entry) => entry.render,
        Resolved::File(_) => tools::acknowledged,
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
    loop {
        let (writes, after, step) = match next {
            Ok(Run::Gather(calls)) => {
                mark(ctx, id, call, CallState::Writing)?;
                return Ok(Performed::Gather(
                    crate::gather::run(ctx, id, call, calls).await?,
                ));
            }
            Ok(Run::Done(value)) => return Ok(Performed::Result((value.to_string(), false))),
            Ok(Run::Paced {
                request,
                body,
                about,
            }) => {
                let opened =
                    watches::open_paced(ctx, &owner, call, &row.tool, request, body, about).await;
                return Ok(Performed::Result(match opened {
                    Ok(value) => (value.to_string(), false),
                    Err(error) => (refusal(&error), true),
                }));
            }
            Ok(Run::Write(writes)) => (writes, After::Read(Box::new(render)), None),
            Ok(Run::Read { writes, read }) => (writes, After::Read(read), None),
            Ok(Run::Then { writes, then }) => (writes, After::Then(then), None),
            Ok(Run::Step { step, writes, then }) => (writes, After::Then(then), Some(step)),
            Err(error) => return Ok(Performed::Result((refusal(&error), true))),
        };
        if let Err(error) = crate::conversations::in_place(ctx, &owner, &writes) {
            return Ok(Performed::Result((refusal(&error), true)));
        }
        mark(ctx, id, call, CallState::Writing)?;
        crate::resume::awaiting(ctx, id, call, &writes).await;
        let arming = crate::woken::arming(&writes);
        let arm = crate::woken::Call {
            agent: owner.agent,
            thread: id,
            call,
        };
        crate::woken::sending(ctx, &arm, &arming);
        let post_call = crate::gather::origin(ctx, id, call)?;
        let posts = crate::agents::posts_in(&writes);
        let wrote = written(ctx, owner.agent, id, call, writes).await;
        if wrote.is_ok() {
            crate::agents::own_posts(ctx, owner.agent, id, &post_call, &posts);
        }
        ctx.blob_release_lines(tools::held_for(id, call));
        let output = wrote.as_ref().ok().map(Vec::as_slice);
        crate::woken::sent(ctx, &arm, arming, output)?;
        let output = match (wrote, step) {
            (Ok(output), _) => output,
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
        match after {
            After::Read(read) => {
                return Ok(Performed::Result(match read(&output) {
                    Ok(value) => (value.to_string(), false),
                    Err(refused) => (refusal(&refused), true),
                }));
            }
            After::Then(then) => next = then(ctx, &output),
        }
    }
}

// what follows a run's writes: the call's result read from the last one's output, or the run the
// output leads to
enum After {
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
    finished(ctx, id, index, call, Done::Said { text, failed }).await
}

enum Done {
    Said { text: String, failed: bool },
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
        Done::Said { text, failed: true } => {
            let text = crate::gather::failed_projection(ctx, id, call, &text)?.unwrap_or(text);
            Done::Said { text, failed: true }
        }
        done => done,
    };
    let (read_failed, read_ends) = crate::gather::effects(ctx, id, call)?;
    let ends_turn = read_ends
        || matches!(&done, Done::Said { text, failed } if tools::ended_turn(&row.tool, text, *failed));
    if ends_turn {
        TURN_ENDS.insert(ctx, &key);
    }
    let (made, tool) = (row.id.clone(), row.tool.clone());
    let (result, failed) = match done {
        Done::Said { text, failed } => (
            Body::Arrived {
                call: made,
                tool,
                text,
                failed,
            },
            failed,
        ),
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
    CALLS.put(ctx, &key, &row);
    let mut owner = thread(ctx, id)?;
    crate::usage::tools::finished(ctx, &owner, call, &row.tool, failed)?;
    one_fewer_open(ctx, &mut owner);
    THREADS.put(ctx, &id, &owner);
    WAITED.remove(ctx, &key);
    let quiet = QUIET.has(ctx, &key);
    QUIET.remove(ctx, &key);
    if let Some(settled) = Box::pin(crate::gather::finished(
        ctx, id, call, &result, failed, ends_turn,
    ))
    .await?
    {
        return Ok(settled);
    }
    let succeeded_quietly = quiet && !failed;
    if succeeded_quietly {
        crate::gather::forget(ctx, id, call)?;
        SHOWN.remove(ctx, &key);
        crate::pictures::dropped(ctx, id, call);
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
    arrived(ctx, &key, owner, result)
}

pub(crate) fn input(ctx: &QueryCtx, thread: u64, body: &Body) -> bool {
    if !body.input() {
        return false;
    }
    match body {
        Body::Read { call, .. } => !TURN_ENDS.has(ctx, &(thread, call.clone())),
        _ => true,
    }
}

fn source_turn(ctx: &QueryCtx, id: u64, body: &Body) -> Result<Option<u64>, Error> {
    let call = match body {
        Body::Read { call, .. }
        | Body::Arrived { call, .. }
        | Body::Result { call, .. }
        | Body::Receipt { call, .. }
        | Body::Refused { call, .. } => call,
        _ => return Ok(None),
    };
    Ok(CALL_POSITIONS
        .get(ctx, &(id, call.clone()))?
        .map(|position| position.0))
}

pub(crate) fn awaiting_turn_end(ctx: &QueryCtx, owner: &ThreadRow) -> Result<bool, Error> {
    let Some(latest) = FRAMES.get(ctx, &(owner.id, owner.last_input))? else {
        return Ok(false);
    };
    let Some(turn) = source_turn(ctx, owner.id, &latest.body)? else {
        return Ok(false);
    };
    let Some(crate::Frame {
        body: Body::Turn { said, .. },
        ..
    }) = FRAMES.get(ctx, &(owner.id, turn))?
    else {
        return Ok(false);
    };
    let mut ending = false;
    for said in said {
        let Said::ToolUse { id, name, input } = said else {
            continue;
        };
        let intends = serde_json::from_str(&input)
            .ok()
            .is_some_and(|input| tools::ends_turn(&name, &input));
        if !intends {
            continue;
        }
        let Some(row) = CALLS.get(ctx, &(owner.id, id.clone()))? else {
            continue;
        };
        ending |= match row.state {
            CallState::Showing | CallState::Relaying | CallState::Writing => true,
            CallState::Done { .. } => TURN_ENDS.has(ctx, &(owner.id, id)),
            CallState::Voided { .. } => false,
        };
    }
    if !ending {
        return Ok(false);
    }
    for seq in owner.seen.saturating_add(1)..=owner.last_input {
        let Some(frame) = FRAMES.get(ctx, &(owner.id, seq))? else {
            continue;
        };
        let unrelated = input(ctx, owner.id, &frame.body)
            && source_turn(ctx, owner.id, &frame.body)? != Some(turn);
        if unrelated {
            return Ok(false);
        }
    }
    Ok(true)
}
