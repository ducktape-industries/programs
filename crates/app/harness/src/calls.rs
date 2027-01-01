//! Tool calls run independently of the model. A reply acknowledges each accepted call (a nil tool
//! with its fixed answer); results enter as inputs of their own, held until their reply is recorded,
//! a nil tool's only on failure. A tool may show partial input and take it back if the reply restarts.
use ::program::implements::Called;
use ::program::{
    AccountNumber, BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, Ticket, Unopened, all,
    unauthorized, wrong_state,
};
use abi::role::reads;
use files_trait::Snapshot;
use sealed_asks_trait::LookedUp;
use sealed_words::is_sealed;
use serde_json::Value;

use crate::agents::{running, thread};
use crate::errands::Parted;
use crate::let_go::{self, OWN, Waiter};
use crate::model_program;
use crate::owed::Answering;
use crate::own_runs;
use crate::public_activity::Does;
use crate::state::{AWAITED, CALL_POSITIONS, CALLS, FRAMES, LIVE, Live, SHOWN, THREADS};
use crate::talks;
use crate::threads::{note_call, open_calls};
use crate::tools::left::Leaves;
use crate::tools::sign::Sent;
use crate::tools::turn_end;
use crate::tools::{self, Resolved, Run, Seat, Undo, Write};
use crate::turns::{append, say_with};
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
/// The calls whose good end asks the model nothing.
pub(crate) const RESTS: store::Set<(u64, String)> = store::Set::new("call-started/");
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

pub(crate) fn no_tool(named: &str) -> String {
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
    if CALLS.has(ctx, &(thread.id, call.to_owned())) {
        return Err(format!("call {call} was made before"));
    }
    let resolved = resolved?;
    let is_read_sealed = talks::is_talk(ctx, thread.id) & resolved.looks();
    if is_read_sealed {
        return Ok(());
    }
    let input = input_of(&resolved, input).ok_or_else(|| invalid_json(input))?;
    resolved.check(&input)
}

/// A call's input as its tool reads it: the text itself where that stays encrypted.
fn input_of(tool: &Resolved, input: &str) -> Option<Value> {
    match tool.stays_sealed() && is_sealed(input) {
        true => Some(Value::String(input.to_owned())),
        false => serde_json::from_str(input).ok(),
    }
}

pub(crate) fn invalid_json(input: &str) -> String {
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
    let refused = crate::light::refuses(ctx, thread.id, tool)?;
    placed(ctx, thread, (call, tool, input), position, refused)
}

/// The post harness makes of a light agent's text, which its model called no tool for.
pub(crate) fn place_answer(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    call: &str,
    input: &str,
    position: (u64, u64),
) -> Result<Placed, Error> {
    let post = crate::post_input::POST;
    let placed = placed(ctx, thread, (call, post, input), position, None)?;
    if matches!(placed, Placed::Relaying) {
        QUIET.insert(ctx, &(thread.id, call.to_owned()));
    }
    Ok(placed)
}

pub(crate) fn stand_in_the_next_frame(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    said: &[Said],
) -> Result<(), Error> {
    for (block, said) in (0u64..).zip(said) {
        let Said::ToolUse { id: call, .. } = said else {
            continue;
        };
        let mut calls = crate::gather::calls_within(ctx, thread.id, call)?;
        calls.push(call.clone());
        for call in calls {
            let key = (thread.id, call);
            if CALL_POSITIONS.has(ctx, &key) {
                CALL_POSITIONS.put(ctx, &key, &(thread.frames + 1, block));
            }
        }
    }
    Ok(())
}

fn placed(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    (call, tool, input): (&str, &str, &str),
    position: (u64, u64),
    refused: Option<String>,
) -> Result<Placed, Error> {
    let input = &tools::undetached(input);
    let key = (thread.id, call.to_owned());
    let new_call = !CALLS.has(ctx, &key);
    if new_call {
        CALL_POSITIONS.put(ctx, &key, &position);
    }
    let (does, fits) = match refused {
        Some(problem) => (tools::unresolved(tool), Err(problem)),
        None => planned(ctx, thread, call, tool, input),
    };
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
            );
        }
        return Ok(Placed::Refused { problem });
    }
    crate::usage::tools::started(ctx, thread, call, tool)?;
    thread.open_calls += 1;
    let row = CallRow {
        thread: thread.id,
        id: call.to_owned(),
        tool: tool.to_owned(),
        input: input.to_owned(),
        made: ctx.env().height,
        state: CallState::Relaying,
    };
    keep(ctx, &key, &row);
    Ok(Placed::Relaying)
}

fn keep(ctx: &ExecCtx, key: &(u64, String), row: &CallRow) {
    note_call(ctx, key.0, &key.1, |open| {
        open.relays = row.state == CallState::Relaying;
    });
    CALLS.put(ctx, key, row);
}

fn relaying(ctx: &QueryCtx, id: u64) -> Result<Vec<String>, Error> {
    let relaying = open_calls(ctx, id)?.into_iter().filter(|open| open.relays);
    Ok(relaying.map(|open| open.call).collect())
}

fn mark(ctx: &ExecCtx, id: u64, call: &str, state: CallState) -> Result<(), Error> {
    let key = (id, call.to_owned());
    if let Some(mut row) = CALLS.get(ctx, &key)? {
        if matches!(state, CallState::Done { .. } | CallState::Voided { .. }) {
            ran(&mut row);
        }
        row.state = state;
        keep(ctx, &key, &row);
    }
    Ok(())
}

// a call that ran, or never will, needs its input no more: it stays in its turn's frame alone
fn ran(row: &mut CallRow) {
    row.input.clear();
}

/// What an op answered first, and the work it started that goes on.
#[derive(Default)]
pub(crate) struct Answered {
    pub output: Vec<u8>,
    pub started: Vec<UnderWay>,
}

/// Why an op of a call did not apply, and that op, for the request that asks whoever may send it.
pub(crate) struct Refused {
    pub error: Error,
    pub op: Option<Sent>,
}

impl From<Error> for Refused {
    fn from(error: Error) -> Refused {
        Refused { error, op: None }
    }
}

pub(crate) async fn written(
    ctx: &Ctx,
    agent: u64,
    thread: u64,
    call: &str,
    at: u64,
    writes: Vec<Write>,
) -> Result<Answered, Refused> {
    let waiter = Waiter::call(thread, call, at);
    let mut wrote = Answered::default();
    for write in writes {
        let op = Sent::of(&write);
        relayable(ctx, &write.target, &write.payload, write.rollback)?;
        let request = crate::usage::egress::request(&write.payload);
        let uploads = crate::uploads::puts(ctx, &write.target, &write.payload)?;
        let started = ctx.env().time;
        let answer = sent_for(ctx, agent, &waiter, write.target, write.payload).await;
        if let Some(request) = request {
            let output = answer.as_ref().map(|answer| answer.output.as_slice());
            crate::usage::egress::called(ctx, thread, call, &request, started, output)?;
        }
        let answer = answer.map_err(|error| Refused { error, op })?;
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
    let of_a_call = match waiter {
        Waiter::Call { thread, .. } => Some(*thread),
        Waiter::Run { .. } => None,
    };
    crate::whole_turns::refuses(ctx, agent, of_a_call, &target, &payload)?;
    let named = let_go::named(ctx, &target, &payload, waiter)?;
    let runs = crate::tools::inner_op::carried(ctx, &target, &payload);
    let op = said_by(&payload);
    let mut sent = match named {
        Some(named) => {
            let_go::asks(ctx, waiter, &target);
            ctx.call_raw_as(agent, target.clone(), named.bytes())
        }
        None => ctx.carry_raw_as(agent, target.clone(), payload),
    };
    let call = awaits_role::AwaitedCall {
        program: target,
        ticket: sent.ticket()?,
    };
    crate::under_way::sending(ctx, agent, waiter, &call, op, runs)?;
    let answer = sent.await;
    let_go::asks_no_more(ctx, waiter);
    crate::under_way::unsent(ctx, waiter);
    let started = crate::under_way::answered(ctx, agent, waiter, &call, answer.is_ok())?;
    Ok(Answered {
        output: answer?,
        started: started.into_iter().collect(),
    })
}

/// What tells one op of a program from its others, for whoever reads its answer later: the op's tag,
/// after the trait's name where it is asked by one.
pub(crate) fn said_by(payload: &[u8]) -> Vec<u8> {
    match Called::read(payload) {
        Some(called) => {
            let tag = called.asked.first().copied().unwrap_or_default();
            Called::sealed(&called.of, &tag)
        }
        None => payload.iter().copied().take(1).collect(),
    }
}

/// What a call's conversation may send itself of its ops, and the words another one is to say.
fn may_go_out(
    ctx: &QueryCtx,
    writer: &ThreadRow,
    call: &str,
    writes: Vec<Write>,
) -> Result<Parted, Error> {
    let (agent, id) = (writer.agent, writer.id);
    let parted = crate::errands::parted(ctx, agent, id, writes)?;
    crate::conversations::in_place(ctx, writer, &parted.does)?;
    for (write, does) in parted.own.iter().zip(&parted.does) {
        crate::speaks::taking_refused(ctx, agent, id, &write.target, &write.payload)?;
        crate::buried::refused(
            ctx,
            agent,
            does,
            crate::buried::When::Sending { writer: id, call },
        )?;
    }
    Ok(parted)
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
    let key = (thread.id, row.id.clone());
    if !SHOWN.has(ctx, &key) {
        return Ok(TakenBack::NothingShown);
    }
    SHOWN.remove(ctx, &key);
    let seat = Seat {
        thread: thread.id,
        agent: thread.agent,
        call: &row.id,
    };
    let Undo::Writes(writes) = (entry.void)(ctx, &seat)? else {
        return Ok(TakenBack::Stays);
    };
    Ok(
        match written(ctx, thread.agent, thread.id, &row.id, OWN, writes).await {
            Ok(_) => TakenBack::Undone,
            Err(refused) => TakenBack::Refused(refused.error),
        },
    )
}

pub(crate) fn questions(ctx: &QueryCtx, thread: u64, frames: &[Frame]) -> Result<Questions, Error> {
    let mut found = Questions::new();
    for frame in frames {
        let (Body::Arrived { call, .. } | Body::Read { call, .. }) = &frame.body else {
            continue;
        };
        if let Some(input) = in_its_turn(ctx, thread, call)? {
            let asked = match is_sealed(&input) {
                true => input,
                false => model_wire::on_a_line(&input),
            };
            found.insert(call.clone(), asked);
        }
    }
    Ok(found)
}

/// What `call` was asked with, as its turn holds it: its row lets go of that once it ran.
pub(crate) fn in_its_turn(
    ctx: &QueryCtx,
    thread: u64,
    call: &str,
) -> Result<Option<String>, Error> {
    let Some((turn, _)) = CALL_POSITIONS.get(ctx, &(thread, call.to_owned()))? else {
        return Ok(None);
    };
    let made_in = FRAMES.get(ctx, &(thread, turn))?;
    let made_in = made_in.map(|frame| crate::turns::shown(ctx, thread, frame).body);
    let Some(Body::Turn { said, .. }) = made_in else {
        return Ok(None);
    };
    Ok(said.into_iter().find_map(|said| match said {
        Said::ToolUse { id, input, .. } if id == call => Some(input),
        _ => None,
    }))
}

/// What the notice of an answer says after naming its call, once that answer was reported lost.
pub(crate) const ANSWERED_LATE: &str = " was answered after harness reported its answer lost";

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
    note_call(ctx, id, call, |open| open.waited = false);
    RESTS.remove(ctx, &key);
    crate::pictures::dropped(ctx, id, call)?;
    let height = ctx.env().height;
    mark(ctx, id, call, CallState::Voided { height })?;
    crate::gather::discarded(ctx, id, call)
}

pub(crate) fn release(ctx: &ExecCtx, id: u64) -> Result<Settled, Error> {
    let mut owner = thread(ctx, id)?;
    owner.open_calls = owner.open_calls.saturating_sub(1);
    THREADS.put(ctx, &id, &owner);
    Ok(Settled::default())
}

pub(crate) fn waited_open(ctx: &ExecCtx, id: u64) -> Result<bool, Error> {
    let waited = open_calls(ctx, id)?.into_iter().filter(|open| open.waited);
    for open in waited {
        let runs = CALLS
            .get(ctx, &(id, open.call.clone()))?
            .is_some_and(|row| {
                !matches!(row.state, CallState::Done { .. } | CallState::Voided { .. })
            });
        let holds = runs && !crate::gather::waits_for_streams_alone(ctx, id, &open.call)?;
        if holds {
            return Ok(true);
        }
        note_call(ctx, id, &open.call, |open| open.waited = false);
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
    Ok(LIVE.index_of(ctx, id, call)?.unwrap_or(0))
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

pub(crate) async fn void_reply(ctx: &Ctx, id: u64, why: &str) -> Result<Settled, Error> {
    let mut settled = Settled::default();
    for (index, live) in LIVE.of(ctx, id)? {
        LIVE.remove(ctx, &(id, index));
        let Some(row) = CALLS.get(ctx, &(id, live.call.clone()))? else {
            continue;
        };
        match row.state {
            CallState::Relaying => {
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
            CallState::Voided { .. } | CallState::Showing => {}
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

/// Lets go a call shown before its input was whole, which is placed as any other once it is.
pub(crate) fn let_go_shown(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    let key = (id, call.to_owned());
    let row = CALLS.get(ctx, &key)?;
    if row.is_none_or(|row| row.state != CallState::Showing) {
        return Ok(false);
    }
    let mut owner = thread(ctx, id)?;
    owner.open_calls = owner.open_calls.saturating_sub(1);
    THREADS.put(ctx, &id, &owner);
    CALLS.remove(ctx, &key);
    CALL_POSITIONS.remove(ctx, &key);
    SHOWN.remove(ctx, &key);
    crate::public_activity::uncalled(ctx, &key);
    Ok(true)
}

fn said_at(ctx: &ExecCtx, id: u64, index: u64) -> Result<Option<(String, String, String)>, Error> {
    let Some(partial) = crate::replies::read(ctx, id)? else {
        return Ok(None);
    };
    let block = index.checked_sub(crate::turn_pages::before(ctx, id)?.blocks);
    Ok(block.and_then(|block| tool_use(&partial, block)))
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
    let before = crate::turn_pages::before(ctx, id)?.blocks;
    let position = (owner.frames + 1, index.saturating_sub(before));
    let placed = place(ctx, &mut owner, &call, &tool, &input, position)?;
    THREADS.put(ctx, &id, &owner);
    match placed {
        Placed::Refused { problem } => {
            let body = Body::Refused {
                call: call.clone(),
                tool,
                problem,
            };
            let live = Live {
                call: call.clone(),
                outcome: Some(body.clone()),
            };
            LIVE.put(ctx, &(id, index), &live)?;
            crate::whole_turns::returned(ctx, id, index, &call, &body).await?;
            Ok(Settled::default())
        }
        Placed::Relaying => {
            let live = Live {
                call: call.clone(),
                outcome: None,
            };
            LIVE.put(ctx, &(id, index), &live)?;
            crate::whole_turns::called(ctx, id, &call, &tool, &input).await?;
            run_call(ctx, id, index, call).await
        }
    }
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
    let Some(row) = CALLS.get(ctx, &(id, call.clone()))? else {
        return Ok(Settled::default());
    };
    let reads = is_read(ctx, id, &call)?;
    let run = OwnRun::Call {
        thread: id,
        call,
        made: row.made,
    };
    // a read is answered as the block ends, so a run booked behind it would cost it a block
    match reads {
        true => own_runs::begin(ctx, run, None),
        false => own_runs::apart(ctx, run).await,
    }
    Ok(Settled::default())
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

pub(crate) async fn run_booked_call(
    ctx: &Ctx,
    id: u64,
    call: String,
    made: u64,
) -> Result<(), Error> {
    if !own_runs::is_one(ctx) {
        return Err(unauthorized("a tool call runs only as harness's own run"));
    }
    if !ready_to_run(ctx, id, &call, made).await? {
        return Ok(());
    }
    let index = live_index(ctx, id, &call)?;
    let settled = match (is_read(ctx, id, &call)?, talks::is_talk(ctx, id)) {
        (true, true) => run_look_up(ctx, id, index, &call).await?,
        (true, false) => run_read(ctx, id, index, call).await?,
        (false, _) => run_now(ctx, id, index, &call).await?,
    };
    went_on(ctx, id, settled).await
}

pub(crate) async fn unran(
    ctx: &Ctx,
    id: u64,
    call: String,
    made: u64,
    why: String,
) -> Result<(), Error> {
    let Some(row) = CALLS.get(ctx, &(id, call.clone()))? else {
        return Ok(());
    };
    match row.state {
        CallState::Relaying if row.made == made => {
            let index = live_index(ctx, id, &call)?;
            let text = format!("harness's run of this call was refused, so it did nothing: {why}");
            finish(ctx, id, index, &call, text, true).await?;
        }
        CallState::Writing => {
            AWAITED.remove(ctx, &(id, call.clone()));
            crate::under_way::unsent(ctx, &Waiter::call(id, &call, OWN));
            let text = format!(
                "harness's run of this call was refused after it had begun: {why}. What it sent may have run: check, and run it again if it is still needed"
            );
            closed(ctx, id, &call, Err(text)).await?;
        }
        CallState::Voided { .. } => {
            released_as_it_ends(ctx, id, &call)?;
        }
        CallState::Relaying | CallState::Showing | CallState::Done { .. } => return Ok(()),
    }
    own_runs::go_on(ctx, id).await;
    Ok(())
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
            own_runs::begin(ctx, OwnRun::Wake { thread: id }, None);
            Ok(())
        }
        false => crate::resting::rest(ctx, id).await,
    }
}

async fn run_now(ctx: &Ctx, id: u64, index: u64, call: &str) -> Result<Settled, Error> {
    if crate::gather::cancelled(ctx, id, call)? {
        return cancelled_child(ctx, id, index, call).await;
    }
    let said = match perform(ctx, id, call).await? {
        Performed::Said(said) => said,
        Performed::Gather(settled) => return Ok(settled),
    };
    if reported_lost(ctx, id, call)? {
        let text = &said.text;
        let text = format!("call {call}{ANSWERED_LATE}, and the model is not told again: {text}");
        notice(ctx, id, text)?;
        return Ok(Settled::default());
    }
    finished(ctx, id, index, call, Done::Said(said)).await
}

/// Whether the call is read off the path of a block, as every one that only reads is in a talk.
fn is_read(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    let Some(row) = CALLS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(false);
    };
    let agent = thread(ctx, id)?.agent;
    let tool = tools::resolve(ctx, agent, &row.tool).ok().flatten();
    Ok(tool.is_some_and(|tool| match talks::is_talk(ctx, id) {
        true => tool.looks(),
        false => tool.reads(),
    }))
}

async fn run_look_up(ctx: &Ctx, id: u64, index: u64, call: &str) -> Result<Settled, Error> {
    let found = talks::look_up(ctx, id, call).await;
    recorded(ctx, id, index, call, found, |found| {
        held_look_up(ctx, id, call, found)
    })
    .await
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
    let read = answered.and_then(|bytes| {
        abi::decode::<reads::Read>(&bytes).map_err(::program::kernel::error_from)
    });
    let held = |read| held_read(ctx, id, &call, &read);
    let settled = recorded(ctx, id, index, &call, read, held).await;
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

async fn recorded<Found>(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    answered: Result<Found, Error>,
    held: impl FnOnce(Found) -> Done,
) -> Result<Settled, Error> {
    if is_voided(ctx, id, call)? {
        return released_as_it_ends(ctx, id, call);
    }
    if crate::gather::cancelled(ctx, id, call)? {
        return cancelled_child(ctx, id, index, call).await;
    }
    let read = match answered {
        Ok(read) => unready(ctx, id)?.map_or(Ok(read), Err),
        Err(error) => Err(refusal(&error)),
    };
    if reported_lost(ctx, id, call)? {
        let text = format!("call {call}{ANSWERED_LATE}, and the model is not told again");
        notice(ctx, id, text)?;
        return Ok(Settled::default());
    }
    let done = match read {
        Ok(read) => held(read),
        Err(why) => Done::Said(SaidOf::failed(why)),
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

fn failed(text: String) -> Done {
    Done::Said(SaidOf::failed(text))
}

fn not_held(error: &Error) -> Done {
    failed(format!(
        "holding the read's result failed: {}",
        refusal(error)
    ))
}

/// What was looked up in a talk, encrypted, or that it failed, whose reason is encrypted too.
fn held_look_up(ctx: &ExecCtx, id: u64, call: &str, looked_up: LookedUp) -> Done {
    let LookedUp { found, failed, at } = looked_up;
    if failed {
        return self::failed(found);
    }
    let len = found.len() as u64;
    let line = tools::held_for(id, call);
    let body = found.into_bytes();
    match ctx.blob_put_on(HashKind::Sha256, crate::PART, body, line) {
        Ok(blob) => Done::Read { blob, len, at },
        Err(error) => not_held(&error),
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
        (Some(Err(error)), _) => not_held(&error),
        _ => Done::Said(SaidOf::failed(format!(
            "the read's result, blob {}, is not held",
            abi::hex(blob.digest())
        ))),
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
        own_runs::go_on(ctx, id).await;
    }
    Ok(())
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
    Said(SaidOf),
    Gather(Settled),
}

impl Performed {
    fn answered(answer: Value, ends_turn: bool) -> Performed {
        let rests = ends_turn && turn_end::says_only_that_it_applied(&answer);
        Performed::Said(SaidOf {
            text: answer.to_string(),
            ended: match rests {
                true => Ended::Resting,
                false => Ended::Answered,
            },
        })
    }

    fn failed(why: impl Into<String>) -> Performed {
        Performed::Said(SaidOf::failed(why.into()))
    }
}

async fn perform(ctx: &Ctx, id: u64, call: &str) -> Result<Performed, Error> {
    let mut started = Vec::new();
    Ok(match performed(ctx, id, call, &mut started).await? {
        Performed::Said(SaidOf { text, ended }) => {
            let text = crate::under_way::followed(text, &started);
            Performed::Said(SaidOf { text, ended })
        }
        gathers @ Performed::Gather(_) => gathers,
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
        return Ok(Performed::failed(format!("call {call} is not open")));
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
            return Ok(Performed::failed(format!(
                "the thread closed before the call ran{words}"
            )));
        }
        Ready::Stopped => return Ok(Performed::failed(STOPPED)),
        Ready::Unknown => return Ok(Performed::failed(no_tool(&row.tool))),
        Ready::Broken(problem) => return Ok(Performed::failed(problem)),
        Ready::Runs(tool) => tool,
    };
    let input = input_of(&tool, &row.input).unwrap_or(Value::Null);
    let seat = Seat {
        thread: id,
        agent: owner.agent,
        call,
    };
    let does = tool.does(&input);
    let ends_turn = crate::turns::ends_its_turn(ctx, id, &row.tool, &input);
    let render: tools::Renders = match &tool {
        Resolved::Native(entry) => entry.render,
        Resolved::File(_) => |_, output| tools::acknowledged(output),
    };
    let sends_ops_as_written = match &tool {
        Resolved::Native(entry) => entry.name == <tools::interface::Call as tools::Tool>::NAME,
        Resolved::File(_) => true,
    };
    let mut next = match tool {
        Resolved::Native(entry) => match entry.act {
            tools::Act::Run(run) | tools::Act::Steps(run, _) => run(ctx, &seat, input),
            tools::Act::Look(look) => look(ctx, &seat, input).map(Run::Done),
            tools::Act::Read(_) => Err(wrong_state(format!(
                "{} reads off the block path, through $reads",
                entry.name
            ))),
        },
        Resolved::File(file) => tools::file::run(ctx, &seat, *file, input),
    };
    let mut owed = Some(crate::owed::owed_in(&row.input)).filter(|owed| !owed.is_empty());
    let mut beside = Beside::default();
    let mut sent = false;
    loop {
        let sends_more = !matches!(next, Ok(Run::Done(_)) | Err(_));
        let let_go = sent && sends_more && !AWAITED.has(ctx, &(id, call.to_owned()));
        if let_go {
            return Ok(Performed::failed(LET_GO));
        }
        sent = true;
        let (writes, after, step) = match next {
            Ok(Run::Gather(calls)) => {
                mark(ctx, id, call, CallState::Writing)?;
                return Ok(Performed::Gather(
                    crate::gather::run(ctx, id, call, calls).await?,
                ));
            }
            Ok(Run::Done(value)) => return Ok(Performed::answered(beside.told(value), ends_turn)),
            Ok(Run::Files { files, then }) => {
                mark(ctx, id, call, CallState::Writing)?;
                crate::resume::awaiting(ctx, id, call);
                let read = files
                    .iter()
                    .map(|(path, at)| files_trait::read_all(ctx, path, at.map(Snapshot::named)));
                let read: Result<Vec<_>, Error> = all(read).await.into_iter().collect();
                let read = read.map(|read| {
                    let of_a_file = |(at, bytes): (Snapshot, Vec<u8>)| (at.id(), bytes);
                    read.into_iter().map(of_a_file).collect()
                });
                next = read.and_then(|read| then(ctx, read));
                continue;
            }
            Ok(Run::Outside { asks, then }) => {
                mark(ctx, id, call, CallState::Writing)?;
                crate::resume::awaiting(ctx, id, call);
                let asked = asks
                    .into_iter()
                    .map(|(target, query)| ctx.unopened(target, query));
                let answered = all(asked).await.into_iter();
                let answers = answered.map(|answer| answer.and_then(Unopened::open));
                next = then(ctx, answers.collect());
                continue;
            }
            Ok(Run::Streamed { request, about }) => {
                let opened =
                    watches::open(ctx, &owner, call, &row.tool, request, about, &does).await;
                return Ok(match opened {
                    Ok(value) => Performed::Said(SaidOf {
                        text: value.to_string(),
                        ended: Ended::Resting,
                    }),
                    Err(error) => Performed::failed(refusal(&error)),
                });
            }
            Ok(Run::Model { request, then }) => {
                mark(ctx, id, call, CallState::Writing)?;
                let waiter = Waiter::call(id, call, OWN);
                crate::resume::awaiting(ctx, id, call);
                let answer = match model_program::of(ctx, &request.provider) {
                    Ok(program) => {
                        let_go::asks(ctx, &waiter, &program);
                        model_program::asked(ctx, owner.agent, program, request, None).await
                    }
                    Err(error) => Err(error),
                };
                let_go::asks_no_more(ctx, &waiter);
                ctx.blob_release_lines(tools::held_for(id, call));
                next = then(ctx, answer);
                continue;
            }
            Ok(Run::Write(writes)) => (writes, After::Render(render), None),
            Ok(Run::Read { writes, read }) => (writes, After::Read(read), None),
            Ok(Run::Step { step, writes, then }) => (writes, After::Then(then), step),
            Err(error) => return Ok(Performed::failed(refusal(&error))),
        };
        let Parted {
            own: writes,
            does,
            errands,
        } = match may_go_out(ctx, &owner, call, writes) {
            Ok(parted) => parted,
            Err(error) => return Ok(Performed::failed(refusal(&error))),
        };
        let left = match Leaves::of(ctx, &writes) {
            Ok(left) => left,
            Err(error) => return Ok(Performed::failed(refusal(&error))),
        };
        mark(ctx, id, call, CallState::Writing)?;
        crate::resume::awaiting(ctx, id, call);
        if let Some(judged_by) = left.judged_by(ctx)? {
            crate::copies::ready(ctx, [judged_by]).await?;
            if !AWAITED.has(ctx, &(id, call.to_owned())) {
                return Ok(Performed::failed(LET_GO));
            }
        }
        match left.come_to(ctx, owner.agent) {
            Ok(note) => beside.say("note", note),
            Err(error) => return Ok(Performed::failed(refusal(&error))),
        }
        let answering = match crate::owed::answering(ctx, &owner, owed.take(), &writes, &does) {
            Ok(answering) => answering,
            Err(error) => return Ok(Performed::failed(refusal(&error))),
        };
        let post_call = crate::gather::origin(ctx, id, call)?;
        let posts = crate::tools::deeds::posts_in(&does);
        let set_for = crate::tools::set_for::SetFor::of(&does);
        let sending = crate::speaks::Sending::begun(ctx, owner.agent, id, &post_call, posts);
        let wrote = written(ctx, owner.agent, id, call, OWN, writes).await;
        if wrote.is_ok() {
            left.end_custody(ctx, owner.agent).await?;
            sending.stands(ctx);
            crate::errands::hand_from_its_turn(ctx, owner.agent, id, errands)?;
            match answering {
                Answering::Hands { owed, to } => crate::owed::hand(ctx, owner.agent, &owed, to)?,
                Answering::Says { closes, leaves } => {
                    crate::owed::mark(ctx, owner.agent, &closes)?;
                    beside.say("still_owed", crate::owed::left(ctx, id, &leaves)?);
                }
            }
            for (key, said) in set_for.said(ctx, id, owner.agent)? {
                beside.say(key, said);
            }
        } else {
            sending.refused(ctx);
        }
        ctx.blob_release_lines(tools::held_for(id, call));
        let output = match wrote {
            Ok(wrote) => {
                started.extend(wrote.started);
                wrote.output
            }
            Err(Refused { error, op }) => {
                let why = refusal(&error);
                return Ok(Performed::Said(SaidOf {
                    text: match step {
                        Some(step) => format!("{step}: {why}"),
                        None => why,
                    },
                    ended: Ended::Failed {
                        op: op.filter(|_| sends_ops_as_written),
                    },
                }));
            }
        };
        // what it did is kept until its turn is recorded, for a reply that starts over
        SHOWN.put(ctx, &(id, call.to_owned()), &row.input);
        let read = match after {
            After::Render(render) => render(ctx, &output),
            After::Read(read) => read(ctx, &output),
            After::Then(then) => {
                next = then(ctx, &output);
                continue;
            }
        };
        return Ok(match read {
            Ok(value) => Performed::answered(beside.told(value), ends_turn),
            Err(refused) => Performed::failed(refusal(&refused)),
        });
    }
}

const LET_GO: &str = "harness waited for it no more, so its next step was not sent";

/// What harness has to say of a call beside the tool's own answer, each under a key of its own.
#[derive(Default)]
struct Beside(Vec<(&'static str, String)>);

impl Beside {
    fn say(&mut self, key: &'static str, said: Option<String>) {
        self.0.extend(said.map(|said| (key, said)));
    }

    fn told(self, mut answer: Value) -> Value {
        if let Some(answer) = answer.as_object_mut() {
            let said = self.0.into_iter();
            answer.extend(said.map(|(key, said)| (key.to_owned(), said.into())));
        }
        answer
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
    let said = match failed {
        true => SaidOf::failed(text),
        false => SaidOf {
            text,
            ended: Ended::Answered,
        },
    };
    finished(ctx, id, index, call, Done::Said(said)).await
}

pub(crate) async fn finish_resting(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    text: String,
) -> Result<Settled, Error> {
    let ended = Ended::Resting;
    finished(ctx, id, index, call, Done::Said(SaidOf { text, ended })).await
}

/// What a call's result says, and how the call ended.
struct SaidOf {
    text: String,
    ended: Ended,
}

impl SaidOf {
    fn failed(text: String) -> SaidOf {
        let ended = Ended::Failed { op: None };
        SaidOf { text, ended }
    }
}

enum Ended {
    Answered,
    /// It asks the model nothing: what it started goes on and answers later, or its turn ends with it
    /// and it says nothing.
    Resting,
    /// The op is the one that was refused, where somebody else may be asked to sign it.
    Failed {
        op: Option<Sent>,
    },
}

enum Done {
    Said(SaidOf),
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
    let (made, tool) = (row.id.clone(), row.tool.clone());
    let (result, failed) = match done {
        Done::Said(SaidOf { text, ended }) => {
            if matches!(ended, Ended::Resting) {
                RESTS.insert(ctx, &key);
            }
            let (text, failed) = match ended {
                Ended::Answered | Ended::Resting => (text, false),
                Ended::Failed { op } => (refused(ctx, id, call, text, op)?, true),
            };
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
            crate::gather::failed(ctx, id, call)?,
        ),
    };
    row.state = CallState::Done {
        height: ctx.env().height,
        failed,
    };
    let not_posted = failed && crate::light::is_answer(call);
    let result = match not_posted {
        true => crate::light::not_posted(ctx, id, call, &row.input, &result.text())?,
        false => result,
    };
    let given_up = not_posted && !result.input();
    ran(&mut row);
    keep(ctx, &key, &row);
    let mut owner = thread(ctx, id)?;
    crate::usage::tools::finished(ctx, &owner, call, &row.tool, failed)?;
    owner.open_calls = owner.open_calls.saturating_sub(1);
    THREADS.put(ctx, &id, &owner);
    let quiet = QUIET.has(ctx, &key);
    QUIET.remove(ctx, &key);
    if let Some(settled) = Box::pin(crate::gather::finished(ctx, id, call, &result, failed)).await?
    {
        return Ok(settled);
    }
    if given_up {
        append(ctx, &mut owner, result.clone())?;
        THREADS.put(ctx, &id, &owner);
    }
    let ends_quietly = quiet && (!failed || given_up);
    if ends_quietly {
        crate::gather::forget(ctx, id, call)?;
        RESTS.remove(ctx, &key);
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
                outcome: Some(result.clone()),
            },
        )?;
        crate::whole_turns::returned(ctx, id, index, call, &result).await?;
        return Ok(Settled::default());
    }
    rests(ctx, &key);
    arrived(ctx, &key, owner, result)
}

// a failed call's words as the model reads them, with the request for whoever may send the op it could
// not
fn refused(
    ctx: &ExecCtx,
    id: u64,
    call: &str,
    text: String,
    op: Option<Sent>,
) -> Result<String, Error> {
    let text = crate::gather::failed_projection(ctx, id, call, &text)?.unwrap_or(text);
    let ready = op.and_then(|op| tools::sign::after(ctx, id, op, &text));
    let text = told_which_is_it(thread(ctx, id)?.agent, text);
    Ok(match ready {
        Some(request) => format!("{text}. {request}"),
        None => text,
    })
}

pub(crate) fn rests(ctx: &ExecCtx, key: &(u64, String)) -> bool {
    let detached = !note_call(ctx, key.0, &key.1, |open| std::mem::take(&mut open.waited));
    if detached {
        RESTS.remove(ctx, key);
    }
    RESTS.has(ctx, key)
}

pub(crate) fn asks_nothing(ctx: &ExecCtx, id: u64, body: &Body) -> bool {
    let Body::Arrived { call, .. } = body else {
        return false;
    };
    let key = (id, call.clone());
    let rests = RESTS.has(ctx, &key);
    RESTS.remove(ctx, &key);
    rests
}
