//! The loop consensus runs for a thread: read the agent's configuration and its model, pick the
//! account to ask (`routes.rs`), learn the window, summarize when the next answer would not fit,
//! ask for a streamed reply, acknowledge its calls, and keep asking while tools run independently.
use ::program::{BlobId, Ctx, Error, ExecCtx, HashKind, QueryCtx, Range, not_found, wrong_state};
use abi::role::halo::http;
use harness_provider_trait::Answering;
use pending_trait::Delivery;
use sealed_asks_trait::Own;
use std::collections::BTreeSet;
use std::future::{Future, poll_fn};
use std::task::Poll;
use store::LISTED;

use crate::agents::{Agent, running, thread};
use crate::calls::{Placed, place, refusal, run_call};
use crate::copies::{self, Unread};
use crate::listening::seed;
use crate::model_program;
use crate::own_runs;
use crate::pictures::{self, Picture, Unshown};
use crate::post_input::posts;
use crate::prepared::{self, Opening, Opens};
use crate::providers::{self, Reach};
use crate::resume::{self, Failure};
use crate::routes::{self, Picked};
use crate::state::{
    ANSWERED, ASKED, ASKED_BY, CALLS, FRAMES, HELD, LANES, LIVE, Lane, Live, MODEL_ASKS,
    PAIRED_WITH_SETTLED_RECEIPTS, PASSES, READ_LATER, RETRIES, Requested, SEALED, SEALED_PARTS,
    SHOWN, SPLICES_CHECKED, THREADS, WITHHELD,
};
use crate::talks;
use crate::tallies;
use crate::tools::turn_end::{self, After, ByTool, ends_turn};
use crate::turn_pages::BEFORE;
use crate::voices::{self, Unwritten};
use crate::whole_turns::{self, Known};
use crate::wire::{self, Answered, Beside, Lanes, Summarized, Summary};
use crate::{
    Asking, Body, Configured, Context, Forming, Frame, HarnessNotice, PART, Partial, Role, Said,
    Sealed, Stop, ThreadRow, Usage, Window, Wire, streamed_as,
};

struct Asked {
    wire: Wire,
    provider: String,
    /// The provider's word.
    service: String,
    account: Option<String>,
    held_by: Option<String>,
    thread: u64,
    talk: String,
    config: BlobId,
    /// Whose words the request holds encrypted, where the conversation is a talk.
    own: Option<Box<Own>>,
}

impl Asked {
    fn target(&self) -> model_wire::Target {
        match &self.account {
            Some(account) => model_wire::Target::Pinned {
                service: self.service.clone(),
                account: account.clone(),
            },
            None => model_wire::Target::Unpinned,
        }
    }
}

struct Turn {
    asked: Asked,
    thinking: Option<crate::Thinking>,
    lane: Lane,
    model: String,
    max_tokens: u32,
    opening: Opening,
    asks: crate::light::Asks,
    whole: Option<Known>,
}

pub(crate) fn append(ctx: &ExecCtx, thread: &mut ThreadRow, body: Body) -> Result<(), Error> {
    thread.frames += 1;
    let seq = thread.frames;
    let is_read_later = crate::watches::only_says_how_its_run_goes_on(ctx, thread.id, &body)?;
    if is_read_later {
        READ_LATER.insert(ctx, &(thread.id, seq));
    }
    let asks_nothing = is_read_later || crate::calls::asks_nothing(ctx, thread.id, &body);
    let asks_the_model = body.input() && !asks_nothing;
    if asks_the_model {
        thread.last_input = seq;
    }
    if !crate::output_limit::is_notice(ctx, &body)? {
        crate::given::heard(ctx, thread.id, &body);
    }
    crate::owed::heard(ctx, thread.id, &body);
    if let Some(asked) = asked_in(&body) {
        crate::state::ASKED_IN.put(ctx, &thread.id, &asked);
    }
    let frame = Frame {
        seq,
        height: ctx.env().height,
        time: ctx.env().time,
        body,
    };
    thread.last_height = frame.height;
    thread.last_time = frame.time;
    if matches!(frame.body, Body::Turn { .. }) {
        crate::state::LAST_TURNS.put(ctx, &thread.id, &frame.height);
    }
    crate::usage::recorded(ctx, thread, &frame)?;
    crate::extensions::recorded(ctx, thread, &frame)?;
    FRAMES.append(ctx, thread, &frame)?;
    if let Body::Read { call, .. } = &frame.body {
        ctx.blob_release_lines(crate::tools::held_for(thread.id, call));
    }
    Ok(())
}

fn asked_in(body: &Body) -> Option<crate::AskedIn> {
    let Body::Heard { items } = body else {
        return None;
    };
    let mut newest_first = items.iter().rev();
    newest_first.find_map(|item| crate::AskedIn::of(&item.envelope))
}

pub(crate) fn say(ctx: &ExecCtx, thread: &mut ThreadRow, body: Body) -> Result<(), Error> {
    say_with(ctx, thread, body, Vec::new())?;
    Ok(())
}

/// Harness's own word is what the conversation hears next, and its model is asked with it.
pub(crate) fn wake_with(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    notice: HarnessNotice,
) -> Result<(), Error> {
    hears_next(ctx, thread, Body::Harness { notice })
}

pub(crate) fn hears_next(ctx: &ExecCtx, thread: &mut ThreadRow, body: Body) -> Result<(), Error> {
    say(ctx, thread, body)?;
    THREADS.put(ctx, &thread.id, thread);
    let resume = crate::Op::Resume { thread: thread.id };
    ctx.emit(&ctx.env().program, &resume, ::program::Reply::None);
    Ok(())
}

pub(crate) fn say_with(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
    pictures: Vec<Picture>,
) -> Result<(), Error> {
    say_from_activity(ctx, thread, body, pictures, None)
}

pub(crate) fn say_from_activity(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
    pictures: Vec<Picture>,
    activity: Option<String>,
) -> Result<(), Error> {
    say_from_input(ctx, thread, body, pictures, activity, false)
}

pub(crate) fn continue_turn(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
    pictures: Vec<Picture>,
) -> Result<(), Error> {
    say_from_input(ctx, thread, body, pictures, None, true)
}

/// What harness tells the model about its request goes into that request, even where more input
/// is held. Only the continuation of a paused turn has no room for it.
pub(crate) fn goes_with_the_request(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
) -> Result<(), Error> {
    match thread.paused() {
        true => hold(ctx, thread, body, Vec::new(), None, true),
        false => take(ctx, thread, body, Vec::new(), None, true),
    }
}

fn say_from_input(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
    pictures: Vec<Picture>,
    activity: Option<String>,
    continuation: bool,
) -> Result<(), Error> {
    let activity = match &body {
        #[allow(deprecated)]
        Body::Light { .. } => None,
        _ => activity,
    };
    let behind_others = thread.held > 0;
    let waits = thread.asking != Asking::Idle || behind_others || holds_what_comes(ctx, thread);
    match waits {
        true => hold(ctx, thread, body, pictures, activity, continuation),
        false => take(ctx, thread, body, pictures, activity, continuation),
    }
}

fn take(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
    pictures: Vec<Picture>,
    activity: Option<String>,
    continuation: bool,
) -> Result<(), Error> {
    if shows_where_it_came_from(ctx, thread, activity.as_deref(), &body)? {
        crate::public_activity::input(ctx, thread, activity.as_deref(), continuation)?;
    }
    append(ctx, thread, body)?;
    pictures::keep(ctx, thread.id, thread.frames, pictures);
    Ok(())
}

fn shows_where_it_came_from(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    activity: Option<&str>,
    body: &Body,
) -> Result<bool, Error> {
    let gives_a_turn = body.heard_input()
        && body.input()
        && !crate::watches::only_says_how_its_run_goes_on(ctx, thread.id, body)?;
    Ok(activity.is_some() || gives_a_turn)
}

fn hold(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    body: Body,
    pictures: Vec<Picture>,
    activity: Option<String>,
    continuation: bool,
) -> Result<(), Error> {
    let key = (thread.id, held(ctx, thread)?.end);
    pictures::hold(ctx, thread.id, key.1, pictures);
    HELD.put(ctx, &key, &body)?;
    if let Some(place) = activity {
        if let Some(at) = crate::Place::of_key(&place) {
            crate::public_activity::held(ctx, thread.id, &at)?;
        }
        crate::state::HELD_ACTIVITY.put(ctx, &key, &place);
    }
    if continuation {
        crate::state::HELD_CONTINUATIONS.insert(ctx, &key);
    }
    thread.held += 1;
    Ok(())
}

/// Where in `HELD` a conversation's input waits, in the order it came.
pub(crate) fn held(ctx: &QueryCtx, thread: &ThreadRow) -> Result<std::ops::Range<u64>, Error> {
    let first = match thread.held {
        0 => None,
        _ => HELD.first_of(ctx, &thread.id)?,
    };
    let from = first.map_or(0, |(_, index)| index);
    Ok(from..from + thread.held)
}

/// Whether what is heard now waits though nothing is asked this moment. Behind a paused turn it would sit
/// between a server tool's use and its result, which the continuation carries.
fn holds_what_comes(ctx: &QueryCtx, thread: &ThreadRow) -> bool {
    thread.paused() || crate::refusals::holds_what_comes(ctx, thread)
}

pub(crate) fn hears_what_came(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    match holds_what_comes(ctx, thread) {
        true => Ok(()),
        false => unhold(ctx, thread),
    }
}

/// Whether more was held than the runs so far took in. The next goes on with it, and only then is the
/// model asked, with all of it at once.
fn hears_more(ctx: &QueryCtx, thread: &ThreadRow) -> bool {
    let idle = thread.asking == Asking::Idle;
    idle && thread.held > 0 && !holds_what_comes(ctx, thread)
}

pub(crate) fn settle(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    hears_what_came(ctx, thread)?;
    let finished = thread.last_stop != Some(Stop::ToolUse);
    let clear_activity_tools = finished && crate::gather::no_call_runs(ctx, thread)?;
    if clear_activity_tools {
        crate::public_activity::clear_tools(ctx, thread.id)?;
    }
    thread.asking = Asking::Idle;
    MODEL_ASKS.remove(ctx, &thread.id);
    ASKED_BY.remove(ctx, &thread.id);
    if thread.closed {
        let_go(ctx, thread)?;
    }
    Ok(())
}

/// Hears what was held, a page of it a run.
pub(crate) fn unhold(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    if thread.held == 0 {
        return Ok(());
    }
    let page = HELD.scan(ctx, HELD.prefix_of(&thread.id).limit(LISTED))?;
    let is_last = (page.len() as u64) < LISTED;
    thread.held = match is_last {
        true => 0,
        false => thread.held.saturating_sub(LISTED),
    };
    for (key, body) in page {
        let activity = crate::state::HELD_ACTIVITY.get(ctx, &key)?;
        let continuation = crate::state::HELD_CONTINUATIONS.has(ctx, &key);
        if shows_where_it_came_from(ctx, thread, activity.as_deref(), &body)? {
            crate::public_activity::input(ctx, thread, activity.as_deref(), continuation)?;
        }
        append(ctx, thread, body)?;
        pictures::unhold(ctx, thread.id, key.1, thread.frames)?;
        if let Some(place) = activity.as_deref().and_then(crate::Place::of_key) {
            crate::public_activity::heard(ctx, thread.id, &place)?;
        }
        HELD.remove(ctx, &key);
        crate::state::HELD_ACTIVITY.remove(ctx, &key);
        crate::state::HELD_CONTINUATIONS.remove(ctx, &key);
    }
    match thread.held {
        0 => crate::public_activity::read_held(ctx, thread.id),
        _ => Ok(()),
    }
}

pub(crate) fn give_up(ctx: &ExecCtx, thread: &mut ThreadRow, text: String) -> Result<(), Error> {
    gave_up(ctx, thread, false, text)
}

pub(crate) fn give_up_compacting(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    text: String,
) -> Result<(), Error> {
    gave_up(ctx, thread, true, text)
}

pub(crate) const COMPACTION_PASSED_OVER: &str = "the next turn is asked uncompacted, and the conversation compacts before the turn after it if it is still due to";

pub(crate) fn go_on_uncompacted(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    text: String,
) -> Result<(), Error> {
    crate::usage::model_failed(ctx, thread, &text)?;
    let text = format!("{text}; {COMPACTION_PASSED_OVER}");
    append(ctx, thread, Body::Notice { text })
}

fn gave_up(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    compacting: bool,
    text: String,
) -> Result<(), Error> {
    let leaves_input_unanswered = thread.due();
    let compacting_idle = crate::idle_compaction::due(ctx, thread.id);
    crate::idle_compaction::ended(ctx, thread.id);
    crate::refusals::cleared(ctx, thread.id);
    if crate::model_change::failed(ctx, thread.id, text.clone())? {
        append(ctx, thread, Body::Notice { text: text.clone() })?;
        crate::usage::model_failed(ctx, thread, &text)?;
        return Ok(());
    }
    if thread.paused() {
        unpause(ctx, thread)?;
    }
    append(ctx, thread, Body::Notice { text: text.clone() })?;
    crate::failures::gave_up(ctx, thread, compacting || compacting_idle, text.clone())?;
    if let Err(error) = crate::left_to_listeners::pass_on(ctx, thread, &text) {
        let text = format!(
            "what people asked here goes to no other agent: {}",
            refusal(&error)
        );
        append(ctx, thread, Body::Notice { text })?;
    }
    thread.seen = thread.seen.max(thread.last_input);
    if leaves_input_unanswered {
        thread.last_stop = None;
    }
    RETRIES.remove(ctx, &thread.id);
    talks::lets_go(ctx, thread)
}

fn unpause(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let mut paused = None;
    for seq in (thread.base..=thread.frames).rev() {
        if let Some(frame) = FRAMES.get(ctx, &(thread.id, seq))?
            && matches!(frame.body, Body::Turn { .. })
        {
            paused = Some(frame);
            break;
        }
    }
    let Some(mut frame) = paused else {
        return Ok(());
    };
    let unanswered = crate::pairing::unanswered_server_uses(&frame);
    let Body::Turn { said, .. } = &mut frame.body else {
        return Ok(());
    };
    crate::pairing::leave_out_uses(said, &unanswered);
    let spoken = !said.is_empty();
    if !spoken {
        let text = "the model paused its turn mid server tool and the turn was given up before the tool answered, so it is left out".into();
        frame.body = Body::Notice { text };
    }
    if !spoken || frame.seq < thread.tail_from {
        unseal(thread);
    }
    FRAMES.put(ctx, &(thread.id, frame.seq), &frame)?;
    Ok(())
}

pub(crate) fn answerable(ctx: &QueryCtx, provider: &str, asker: Option<u64>) -> Result<(), Error> {
    match model_program::answering(ctx, provider, None, asker, None)? {
        Answering::Now(_) | Answering::Later => Ok(()),
        Answering::Held(why) | Answering::Refused(why) => {
            Err(not_found(model_program::no_answer_now(ctx, provider, &why)))
        }
        Answering::Never => Err(not_found(model_program::unknown(provider))),
    }
}

async fn call_model(
    ctx: &Ctx,
    asked: &Asked,
    mut head: http::Head,
    parts: Vec<BlobId>,
    delivery: Delivery,
    purpose: Option<&str>,
) -> Result<http::Response, Failure> {
    let holder = asked.held_by.clone();
    let holder = holder.map(|account| (model_wire::budget::ACCOUNT.to_owned(), account));
    head.headers.extend(holder);
    let prompted = !parts.is_empty();
    let requested = Requested {
        service: asked.service.clone(),
        head: head.clone(),
        body: parts.clone(),
    };
    let request = harness_provider_trait::Request {
        provider: asked.provider.clone(),
        talk: Some(asked.talk.clone()),
        needs: None,
        head,
        body: parts,
        delivery,
    };
    let started = ctx.env().time;
    let own = asked.own.as_deref().filter(|_| prompted).cloned();
    let answer = asked_of_its_program(ctx, asked.thread, request, own).await;
    if let Some(purpose) = purpose {
        let clock = crate::threads::clock(ctx, asked.thread, purpose)
            .map_err(|error| Failure::unreached(&error))?;
        if let Some(execution) = clock.and_then(|clock| clock.execution) {
            crate::usage::egress::called(
                ctx,
                asked.thread,
                &execution,
                &requested,
                started,
                answer.as_deref(),
            )
            .map_err(|error| Failure::unreached(&error))?;
        }
    }
    heard_answer(ctx, asked.thread, &asked.service, prompted, answer).await
}

async fn asked_of_its_program(
    ctx: &Ctx,
    id: u64,
    request: harness_provider_trait::Request,
    own: Option<Own>,
) -> Result<Vec<u8>, Error> {
    let program = model_program::of(ctx, &request.provider)?;
    model_program::asks(ctx, id, &program);
    model_program::asked(ctx, thread(ctx, id)?.agent, program, request, own).await
}

async fn heard_answer(
    ctx: &Ctx,
    thread: u64,
    service: &str,
    prompted: bool,
    answer: Result<Vec<u8>, Error>,
) -> Result<http::Response, Failure> {
    let bytes = answer.map_err(|error| Failure::unreached(&error))?;
    let response: http::Response = abi::decode(&bytes)
        .map_err(|_| Failure::last("the model answer is not an HTTP response"))?;
    routes::heard(ctx, thread, &response);
    let answered_a_prompt = prompted && response.status == 200;
    if answered_a_prompt {
        resume::answered_on(ctx, service, thread).await;
    }
    Ok(response)
}

fn put_constant(
    ctx: &ExecCtx,
    name: &[u8],
    wire: Wire,
    target: &model_wire::Target,
    text: String,
) -> Result<BlobId, Error> {
    let aimed = match target {
        model_wire::Target::Unpinned => vec![1],
        model_wire::Target::Pinned { service, account } => {
            [vec![2], abi::encode(&(service, account))].concat()
        }
    };
    let line = [
        b"const/".as_slice(),
        name,
        b"/",
        &abi::encode(&wire),
        &aimed,
    ]
    .concat();
    ctx.blob_put_on(HashKind::Sha256, PART, text.into_bytes(), line)
}

fn put_on(ctx: &ExecCtx, thread: u64, line: &[u8], text: String) -> Result<BlobId, Error> {
    ctx.blob_put_on(
        HashKind::Sha256,
        PART,
        text.into_bytes(),
        held_on(thread, line),
    )
}

pub(crate) fn held_on(thread: u64, line: &[u8]) -> Vec<u8> {
    [thread.to_be_bytes().as_slice(), b"/", line].concat()
}

pub(crate) fn sealed_line(n: u64) -> Vec<u8> {
    [b"sealed/".as_slice(), &n.to_be_bytes()].concat()
}

type Group = (Role, Vec<Frame>);

fn grouped(frames: impl IntoIterator<Item = Frame>) -> Vec<Group> {
    let mut groups: Vec<Group> = Vec::new();
    for frame in frames {
        let Some(role) = frame.body.role() else {
            continue;
        };
        match groups.last_mut() {
            Some((last, frames)) if *last == role => frames.push(frame),
            _ => groups.push((role, vec![frame])),
        }
    }
    groups
}

fn summary_part(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Option<BlobId>, Error> {
    let Some(seq) = thread.summary else {
        return Ok(None);
    };
    let (written, block) = summary_written(ctx, thread.id, seq)?;
    let answerer = ANSWERED.get(ctx, &(thread.id, seq))?;
    let by = answerer.map(|by| (by.service, by.account));
    let summary = wire::summary(written, &block, by);
    Ok(Some(put_on(ctx, thread.id, b"summary", summary)?))
}

fn summary_written(ctx: &ExecCtx, thread: u64, seq: u64) -> Result<(Wire, String), Error> {
    match FRAMES.get(ctx, &(thread, seq))?.map(|frame| frame.body) {
        Some(Body::Compaction { wire, block }) => Ok((wire, block)),
        _ => {
            let key = FRAMES.key(&(thread, seq));
            let why = "is not the thread's summary";
            Err(::program::corrupt("frame", &key, why))
        }
    }
}

pub(crate) fn summary_words(ctx: &ExecCtx, thread: u64, seq: u64) -> Result<String, Error> {
    let (written, block) = summary_written(ctx, thread, seq)?;
    Ok(wire::summary_words(written, &block))
}

fn lanes(ctx: &ExecCtx, thread: u64, frames: &[Frame]) -> Result<Lanes, Error> {
    let mut lanes = Lanes::new();
    for frame in frames
        .iter()
        .filter(|frame| frame.body.role() == Some(Role::Assistant))
    {
        let Some(lane) = LANES.get(ctx, &(thread, frame.seq))? else {
            continue;
        };
        let answerer = ANSWERED.get(ctx, &(thread, frame.seq))?;
        let (service, account) = match answerer {
            Some(by) => (Some(by.service), by.account),
            None => (None, None),
        };
        let lane = model_wire::Lane {
            provider: lane.provider,
            model: lane.model,
            service,
            account,
        };
        lanes.insert(frame.seq, lane);
    }
    Ok(lanes)
}

fn opens(thread: &ThreadRow) -> bool {
    thread.sealed == 0 && thread.summary.is_none()
}

fn too_large(seq: u64, body: &Body) -> String {
    let size = match body {
        Body::Read { len, .. } => format!("{len} bytes"),
        _ => {
            let text = body.text();
            format!("{} bytes in {} lines", text.len(), text.split('\n').count())
        }
    };
    format!(
        "left out of your context: frame {seq} is {size}, too large for the model to take whole. Find lines in it with thread_search (frame {seq}) and read parts of it with thread_read (frame {seq}, an offset and a length)."
    )
}

pub(crate) fn withheld(body: Body, note: String) -> Body {
    match body {
        Body::Result {
            call, tool, failed, ..
        } => Body::Result {
            call,
            tool,
            text: note,
            failed,
        },
        Body::Refused { call, tool, .. } => Body::Refused {
            call,
            tool,
            problem: note,
        },
        Body::Post { author, .. } => Body::Post { author, text: note },
        Body::Heard { items } => Body::Heard {
            items: told_withheld(items, note),
        },
        Body::Harness { notice } => Body::Harness {
            notice: notice.left_out(note),
        },
        #[allow(deprecated)]
        Body::Light { author, .. } => Body::Light { author, text: note },
        Body::Arrived {
            call, tool, failed, ..
        } => Body::Arrived {
            call,
            tool,
            text: note,
            failed,
        },
        Body::Read { call, tool, .. } => Body::Arrived {
            call,
            tool,
            text: note,
            failed: false,
        },
        Body::Turn { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. }
        | Body::Receipt { .. } => body,
    }
}

fn told_withheld(items: Vec<crate::HeardInput>, note: String) -> Vec<crate::HeardInput> {
    let last = items.len().saturating_sub(1);
    let kept = items.into_iter().enumerate().map(|(index, mut told)| {
        told.envelope.names = None;
        told.envelope.text = match index == last {
            true => note.clone(),
            false => String::new(),
        };
        told
    });
    kept.collect()
}

/// The frame as the model is sent it: a note where it was refused, or is too large to take whole.
pub(crate) fn shown(ctx: &QueryCtx, thread: u64, frame: Frame) -> Frame {
    if crate::refusals::REFUSED.has(ctx, &(thread, frame.seq)) {
        return crate::refusals::left_out(frame, crate::refusals::LEFT_OUT);
    }
    if !WITHHELD.has(ctx, &(thread, frame.seq)) {
        return match crate::timelines::body_now(ctx, &frame.body) {
            Some(body) => Frame { body, ..frame },
            None => frame,
        };
    }
    let note = match talks::is_talk(ctx, thread) {
        true => talks::TOO_MUCH.to_owned(),
        false => too_large(frame.seq, &frame.body),
    };
    leaving_out(frame, note)
}

fn leaving_out(frame: Frame, note: String) -> Frame {
    Frame {
        body: withheld(frame.body, note),
        ..frame
    }
}

pub(crate) fn is_left_out(ctx: &QueryCtx, thread: u64, seq: u64) -> bool {
    let key = (thread, seq);
    WITHHELD.has(ctx, &key) || crate::refusals::REFUSED.has(ctx, &key)
}

fn tail(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Vec<Frame>, Error> {
    let whole = FRAMES.prefix_of(&thread.id);
    let range = Range::new(FRAMES.key(&(thread.id, thread.tail_from)), whole.end);
    let frames = FRAMES.walk(ctx, range)?.frames();
    frames
        .map(|read| read.map(|frame| shown(ctx, thread.id, frame)))
        .collect()
}

fn beside(ctx: &ExecCtx, thread: u64, frames: &[Frame], asked: &Asked) -> Result<Beside, Error> {
    Ok(Beside {
        looks: pictures::looks(ctx, thread, asked.wire, frames)?,
        questions: crate::calls::questions(ctx, thread, frames)?,
        of_others: talks::of_others(ctx, thread, frames)?,
        files_left_out: talks::files_left_out(ctx, thread)?,
    })
}

fn newest_turn_awaits_server_result(frames: &[Frame]) -> bool {
    frames
        .iter()
        .rev()
        .find(|frame| frame.body.role() == Some(Role::Assistant))
        .is_some_and(crate::pairing::awaits_server_result)
}

pub(crate) fn ends_with_an_input(ctx: &ExecCtx, thread: &ThreadRow) -> Result<bool, Error> {
    let frames = tail(ctx, thread)?;
    let newest = frames.iter().rev().find_map(|frame| frame.body.role());
    Ok(newest == Some(Role::User) && !newest_turn_awaits_server_result(&frames))
}

fn seal(ctx: &ExecCtx, thread: &mut ThreadRow, turn: &Turn) -> Result<Option<Vec<Group>>, Error> {
    let asked = &turn.asked;
    let wire = asked.wire;
    sealed_paired(ctx, thread)?;
    sealed_checked(ctx, thread);
    let newest_sealed = last_sealed_spoken(ctx, thread)?;
    let sealed_before_its_server_result = newest_sealed
        .as_ref()
        .is_some_and(crate::pairing::awaits_server_result);
    let owed = match sealed_before_its_server_result {
        true => {
            unseal(thread);
            crate::pairing::Owed::default()
        }
        false => newest_sealed
            .as_ref()
            .map(crate::pairing::owed_by)
            .unwrap_or_default(),
    };
    let unpaired = turn.opening.still_told(tail(ctx, thread)?);
    let reads = read_marks(&unpaired);
    let receipts_by_call = crate::pairing::receipts_by_call(&unpaired);
    let paused = newest_turn_awaits_server_result(&unpaired);
    let mut groups = grouped(crate::pairing::paired(owed, unpaired));
    let Some(last) = groups.len().checked_sub(1) else {
        return Ok(None);
    };
    let newest_turn = groups
        .iter()
        .rposition(|(role, _)| *role == Role::Assistant);
    let held_from = match paused {
        true => newest_turn.unwrap_or(last),
        false => last,
    };
    let held = groups.split_off(held_from);
    for (role, frames) in groups {
        let end = frames
            .iter()
            .map(|frame| frame.seq)
            .max()
            .unwrap_or_default();
        let beside = beside(ctx, thread.id, &frames, asked)?;
        let lanes = lanes(ctx, thread.id, &frames)?;
        let message = wire::message(role, &frames, &beside, &lanes, opens(thread));
        let at = (thread.id, thread.sealed);
        let line = sealed_line(thread.sealed);
        if SEALED.has(ctx, &at) {
            SEALED_PARTS.remove(ctx, &at);
            ctx.blob_release_lines(held_on(thread.id, &line));
        }
        let mut marks = reads.clone();
        marks.extend(pictures::marks(&beside.looks));
        let parts = spliced(ctx, thread.id, &line, message, &marks)?;
        let sealed = Sealed {
            end,
            role,
            wire,
            part: parts[0],
        };
        if parts.len() > 1 {
            SEALED_PARTS.put(ctx, &at, &parts);
        }
        SEALED.put(ctx, &at, &sealed);
        thread.sealed += 1;
    }
    let held_frames = held.iter().flat_map(|(_, frames)| frames);
    thread.tail_from =
        crate::pairing::first_seq_counting_settled_receipts(held_frames, &receipts_by_call)
            .unwrap_or(thread.tail_from);
    Ok(Some(held))
}

fn sealed_paired(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    let checked = PAIRED_WITH_SETTLED_RECEIPTS.has(ctx, &thread.id);
    if checked {
        return Ok(());
    }
    PAIRED_WITH_SETTLED_RECEIPTS.insert(ctx, &thread.id);
    let from = FRAMES.key(&(thread.id, thread.base));
    let range = Range::new(from, Some(FRAMES.key(&(thread.id, thread.tail_from))));
    let sealed = FRAMES.walk(ctx, range)?.frames();
    let sealed: Vec<Frame> = sealed
        .map(|read| read.map(|frame| shown(ctx, thread.id, frame)))
        .collect::<Result<_, _>>()?;
    let repaired = crate::pairing::paired(crate::pairing::Owed::default(), sealed.clone());
    if repaired != sealed {
        unseal(thread);
    }
    Ok(())
}

fn sealed_checked(ctx: &ExecCtx, thread: &mut ThreadRow) {
    if !SPLICES_CHECKED.has(ctx, &thread.id) {
        SPLICES_CHECKED.insert(ctx, &thread.id);
        unseal(thread);
    }
}

fn last_sealed_spoken(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Option<Frame>, Error> {
    for seq in (thread.base..thread.tail_from).rev() {
        let Some(frame) = FRAMES.get(ctx, &(thread.id, seq))? else {
            continue;
        };
        let frame = shown(ctx, thread.id, frame);
        let spoken = frame.body.role().is_some();
        if spoken {
            return Ok(Some(frame));
        }
    }
    Ok(None)
}

fn read_marks(frames: &[Frame]) -> Vec<(String, BlobId)> {
    frames
        .iter()
        .filter_map(|frame| match &frame.body {
            Body::Read { blob, .. } => Some((crate::reading::mark(blob), *blob)),
            _ => None,
        })
        .collect()
}

pub(crate) fn spliced(
    ctx: &ExecCtx,
    thread: u64,
    line: &[u8],
    message: String,
    marks: &[(String, BlobId)],
) -> Result<Vec<BlobId>, Error> {
    if marks.is_empty() {
        return Ok(vec![put_on(ctx, thread, line, message)?]);
    }
    let mut parts = Vec::new();
    let mut pieces: u64 = 0;
    let mut piece = |text: String| -> Result<BlobId, Error> {
        let at = [line, b"/", &pieces.to_be_bytes()].concat();
        pieces += 1;
        put_on(ctx, thread, &at, text)
    };
    let mut rest = message.as_str();
    loop {
        let next = marks
            .iter()
            .filter_map(|(mark, blob)| rest.find(mark.as_str()).map(|at| (at, mark.len(), *blob)))
            .min_by_key(|(at, _, _)| *at);
        let before = next.map_or(rest, |(at, _, _)| &rest[..at]);
        if parts.is_empty() || !before.is_empty() {
            parts.push(piece(before.to_owned())?);
        }
        let Some((at, len, blob)) = next else {
            return Ok(parts);
        };
        let part = match crate::reading::spliceable(ctx, &blob) {
            Ok(()) => blob,
            Err(why) => piece(crate::reading::left_out(&blob, &why))?,
        };
        parts.push(part);
        rest = &rest[at + len..];
    }
}

fn sealed_blobs(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    sealed: &[(u64, Sealed)],
) -> Result<Vec<BlobId>, Error> {
    let from = SEALED_PARTS.key(&(thread.id, 0u64));
    let range = Range::new(from, Some(SEALED_PARTS.key(&(thread.id, thread.sealed))));
    let spliced: std::collections::BTreeMap<u64, Vec<BlobId>> = SEALED_PARTS
        .scan(ctx, range)?
        .into_iter()
        .map(|((_, n), parts)| (n, parts))
        .collect();
    Ok(sealed
        .iter()
        .flat_map(|(n, sealed)| spliced.get(n).cloned().unwrap_or_else(|| vec![sealed.part]))
        .collect())
}

fn opening(ctx: &ExecCtx, thread: &ThreadRow, turn: &Turn) -> Result<Vec<BlobId>, Error> {
    crate::asked_with::note(ctx, thread, &turn.opening.parts)?;
    let mut parts = turn.opening.parts.clone();
    parts.extend(summary_part(ctx, thread)?);
    Ok(parts)
}

pub(crate) fn sealed_parts(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Vec<(u64, Sealed)>, Error> {
    let from = SEALED.key(&(thread.id, 0u64));
    let range = Range::new(from, Some(SEALED.key(&(thread.id, thread.sealed))));
    let sealed = SEALED.scan(ctx, range)?;
    Ok(sealed
        .into_iter()
        .map(|((_, n), sealed)| (n, sealed))
        .collect())
}

pub(crate) fn unseal(thread: &mut ThreadRow) {
    thread.sealed = 0;
    thread.tail_from = thread.base;
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    crate::failures::cleared(ctx, thread)?;
    hears_what_came(ctx, thread)?;
    PAIRED_WITH_SETTLED_RECEIPTS.remove(ctx, &thread.id);
    SPLICES_CHECKED.remove(ctx, &thread.id);
    crate::optional_compaction::cleared(ctx, thread.id);
    crate::unsummarized::closed(ctx, thread.id);
    crate::idle_compaction::ended(ctx, thread.id);
    talks::closed(ctx, thread.id)?;
    crate::kept_system::let_go(ctx, thread.id);
    crate::kept_tools::let_go(ctx, thread.id);
    crate::prepared::let_go(ctx, thread.id);
    crate::light::let_go(ctx, thread.id);
    whole_turns::let_go(ctx, thread)?;
    crate::conversations::carry_to_heir(ctx, thread.id)?;
    unseal(thread);
    match hears_more(ctx, thread) {
        true => own_runs::follow(ctx, own_runs::OwnRun::Wake { thread: thread.id }),
        false => crate::leaving::leave(ctx, thread.id)?,
    }
    THREADS.put(ctx, &thread.id, thread);
    crate::owed::returned(ctx, thread)
}

fn reseal(ctx: &ExecCtx, thread: &mut ThreadRow, asked: &Asked) -> Result<(), Error> {
    let other_wire = sealed_parts(ctx, thread)?
        .iter()
        .any(|(_, sealed)| sealed.wire != asked.wire);
    if other_wire {
        unseal(thread);
    }
    Ok(())
}

fn turn_parts(ctx: &ExecCtx, thread: &mut ThreadRow, turn: &Turn) -> Result<Vec<BlobId>, Error> {
    let Some(held) = seal(ctx, thread, turn)? else {
        return Err(wrong_state(
            "a thread with nothing said asks no model: send a message before asking the model",
        ));
    };
    let mut parts = opening(ctx, thread, turn)?;
    let sealed = sealed_parts(ctx, thread)?;
    parts.extend(sealed_blobs(ctx, thread, &sealed)?);
    let mut last = String::new();
    let mut marks = Vec::new();
    for (index, (role, frames)) in held.iter().enumerate() {
        let beside = beside(ctx, thread.id, frames, &turn.asked)?;
        marks.extend(pictures::marks(&beside.looks));
        let lanes = lanes(ctx, thread.id, frames)?;
        let first = index == 0 && opens(thread);
        last.push_str(&wire::message(*role, frames, &beside, &lanes, first));
    }
    marks.extend(read_marks(&tail(ctx, thread)?));
    parts.extend(last_parts(ctx, thread.id, last, &marks)?);
    parts.push(close_part(ctx, &turn.asked)?);
    Ok(parts)
}

/// The one message a whole turn is asked with: what is new.
fn news_parts(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    turn: &Turn,
    known: Known,
) -> Result<Vec<BlobId>, Error> {
    let news = whole_turns::news(ctx, thread, known)?;
    let beside = beside(ctx, thread.id, &news, &turn.asked)?;
    let message = wire::message(Role::User, &news, &beside, &Lanes::new(), true);
    let mut marks = read_marks(&news);
    marks.extend(pictures::marks(&beside.looks));
    crate::asked_with::note(ctx, thread, &turn.opening.parts)?;
    let mut parts = turn.opening.parts.clone();
    parts.extend(last_parts(ctx, thread.id, message, &marks)?);
    parts.push(close_part(ctx, &turn.asked)?);
    Ok(parts)
}

fn last_parts(
    ctx: &ExecCtx,
    thread: u64,
    last: String,
    marks: &[(String, BlobId)],
) -> Result<Vec<BlobId>, Error> {
    ctx.blob_release_lines(held_on(thread, b"last/"));
    spliced(ctx, thread, b"last", last, marks)
}

fn close_part(ctx: &ExecCtx, asked: &Asked) -> Result<BlobId, Error> {
    let target = asked.target();
    let close = wire::close(&target);
    put_constant(ctx, b"close", asked.wire, &target, close)
}

/// What came of a call, as the turn that made it and goes on is handed it.
pub(crate) async fn result_parts(
    ctx: &Ctx,
    id: u64,
    index: u64,
    result: &Body,
) -> Result<Option<Vec<BlobId>>, Error> {
    let Some(call) = result.ends() else {
        return Ok(None);
    };
    let looks = pictures::of_a_call(ctx, id, index, call, Wire::Harness).await?;
    let Some(text) = wire::returned(result, &looks) else {
        return Ok(None);
    };
    let mut marks = pictures::marks_of(&looks);
    if let Body::Read { blob, .. } = result {
        marks.push((crate::reading::mark(blob), *blob));
    }
    spliced(ctx, id, &returned_line(index), text, &marks).map(Some)
}

fn returned_line(index: u64) -> Vec<u8> {
    [b"returned/".as_slice(), &index.to_be_bytes()].concat()
}

pub(crate) fn let_go_of_result(ctx: &ExecCtx, id: u64, index: u64) {
    ctx.blob_release_lines(held_on(id, &returned_line(index)));
}

fn answered_and_settled(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Vec<(u64, Sealed)>, Error> {
    let answered = |sealed: &Sealed| {
        let seen = sealed.end <= thread.seen;
        let allowed = thread
            .compact_before
            .is_none_or(|before| sealed.end < before);
        seen && allowed
    };
    let mut covered: Vec<(u64, Sealed)> = sealed_parts(ctx, thread)?
        .into_iter()
        .take_while(|(_, sealed)| answered(sealed))
        .collect();
    let settled = match covered.last() {
        Some((_, last)) => settled(ctx, thread, last.end)?,
        None => std::collections::BTreeSet::new(),
    };
    let cut = covered
        .iter()
        .rposition(|(_, sealed)| sealed.role == Role::User && settled.contains(&sealed.end));
    covered.truncate(cut.map_or(0, |index| index + 1));
    Ok(covered)
}

pub(crate) fn has_a_settled_prefix(ctx: &ExecCtx, thread: &ThreadRow) -> Result<bool, Error> {
    Ok(last_covered(&answered_and_settled(ctx, thread)?).is_some())
}

fn last_covered(covered: &[(u64, Sealed)]) -> Option<u64> {
    covered.last().map(|(_, sealed)| sealed.end)
}

fn summarize_parts(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    turn: &Turn,
) -> Result<Option<(u64, Vec<BlobId>)>, Error> {
    let wire = turn.asked.wire;
    seal(ctx, thread, turn)?;
    let covered = answered_and_settled(ctx, thread)?;
    let Some(through) = last_covered(&covered) else {
        return Ok(None);
    };
    let mut parts = opening(ctx, thread, turn)?;
    parts.extend(sealed_blobs(ctx, thread, &covered)?);
    let target = turn.asked.target();
    let instruction = crate::prompts::compaction_instruction(ctx, thread.agent)?;
    let tail = match instruction.as_deref() {
        Some(instruction) => {
            let summarize = wire::summarize(&target, instruction);
            put_on(ctx, thread.id, b"summary-tail", summarize)?
        }
        None => {
            let summarize = wire::close(&target);
            put_constant(ctx, b"summarize", wire, &target, summarize)?
        }
    };
    parts.push(tail);
    Ok(Some((through, parts)))
}

fn settled(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    through: u64,
) -> Result<std::collections::BTreeSet<u64>, Error> {
    let from = FRAMES.key(&(thread.id, thread.base));
    let whole = FRAMES.prefix_of(&thread.id);
    let frames = FRAMES.walk(ctx, Range::new(from, whole.end))?.frames();
    let without_the_withheld = |frame: Frame| match WITHHELD.has(ctx, &(thread.id, frame.seq)) {
        true => leaving_out(frame, String::new()),
        false => frame,
    };
    let frames: Vec<Frame> = frames
        .map(|read| read.map(without_the_withheld))
        .collect::<Result<_, _>>()?;
    let kept = crate::pairing::server_uses_kept(frames.clone());
    let mut open = std::collections::BTreeSet::new();
    let mut waiting = std::collections::BTreeSet::new();
    let mut settled = std::collections::BTreeSet::new();
    for frame in frames.iter().take_while(|frame| frame.seq <= through) {
        match &frame.body {
            Body::Turn { said, .. } => {
                let answered = crate::pairing::answered_server_uses(said);
                waiting.retain(|id| !answered.contains(id));
                let unanswered = crate::pairing::unanswered_server_uses(frame);
                waiting.extend(unanswered.into_iter().filter(|id| kept.contains(id)));
                open.extend(said.iter().filter_map(|said| match said {
                    Said::ToolUse { id, .. } => Some(id.clone()),
                    _ => None,
                }));
            }
            Body::Result { call, .. }
            | Body::Refused { call, .. }
            | Body::Arrived { call, .. }
            | Body::Read { call, .. } => {
                open.remove(call);
            }
            _ => {}
        }
        if open.len() + waiting.len() == 0 {
            settled.insert(frame.seq);
        }
    }
    Ok(settled)
}

enum Step {
    Learn {
        asked: Asked,
        model: Reach,
    },
    Compact {
        asked: Asked,
        through: u64,
        parts: Vec<BlobId>,
    },
    Ask {
        asked: Asked,
        upto: u64,
        parts: Vec<BlobId>,
    },
    Again(Failure),
    Look {
        wire: Wire,
        unshown: Vec<Unshown>,
    },
    Hear(Vec<Unwritten>),
    HearMore,
    Take(Vec<Unread>),
    List(Vec<(String, BlobId)>),
}

// what this drive looked at and took already: what did not read then is not asked for again
#[derive(Default)]
struct Tried {
    pictures: pictures::Tried,
    voices: BTreeSet<u64>,
    files: BTreeSet<Unread>,
    // the lines of the program list, or more that was held, take runs of their own, and one behind
    // them asks
    asks_behind: bool,
}

impl Step {
    fn asked(&self) -> Option<&Asked> {
        match self {
            Step::Learn { asked, .. } | Step::Compact { asked, .. } | Step::Ask { asked, .. } => {
                Some(asked)
            }
            Step::Again(_)
            | Step::Look { .. }
            | Step::Hear(_)
            | Step::HearMore
            | Step::Take(_)
            | Step::List(_) => None,
        }
    }
}

pub(crate) async fn converse(ctx: &Ctx, id: u64) {
    if crate::external::is_external(ctx, id) {
        return;
    }
    let driven = match resume::recover(ctx, id).await {
        Ok((calls, rejoins)) => drive(ctx, id, calls, rejoins).await,
        Err(error) => Err(error),
    };
    if let Err(error) = driven {
        stall(ctx, id, &error).await;
    }
    if let Err(error) = crate::resting::rest(ctx, id).await {
        stall(ctx, id, &error).await;
    }
    if let Ok(row) = thread(ctx, id) {
        resume::book_report(ctx, row.manager).await;
    }
}

pub(crate) type Calls = Vec<(u64, String)>;

enum Work {
    Step(Step),
    Rejoin(resume::Rejoin),
}

async fn work(ctx: &Ctx, id: u64, work: Work) -> Result<Calls, Error> {
    match work {
        Work::Step(step) => take_step(ctx, id, step).await,
        Work::Rejoin(rejoin) => rejoined(ctx, id, rejoin).await,
    }
}

async fn run_each(ctx: &Ctx, id: u64, calls: Calls) -> Result<(), Error> {
    for (index, call) in calls {
        run_call(ctx, id, index, call).await?;
    }
    Ok(())
}

async fn rejoined(ctx: &Ctx, id: u64, rejoin: resume::Rejoin) -> Result<Calls, Error> {
    match rejoin {
        resume::Rejoin::Turn { upto, config, cut } => {
            let heard = heard_again(ctx, id, config).await?;
            let answer = heard.unwrap_or_else(|| Err(Failure::lost(cut)));
            answered_turn(ctx, id, upto, config, answer).await
        }
        resume::Rejoin::Summary {
            through,
            config,
            cut,
        } => {
            let heard = heard_again(ctx, id, config).await?;
            let answer = heard.unwrap_or_else(|| Err(Failure::lost(cut)));
            compacted(ctx, id, Wire::Harness, through, answer).await?;
            Ok(Vec::new())
        }
        resume::Rejoin::Watch { watch } => {
            crate::watches::rejoined(ctx, watch).await?;
            Ok(Vec::new())
        }
    }
}

async fn heard_again(
    ctx: &Ctx,
    id: u64,
    config: BlobId,
) -> Result<Option<Result<http::Response, Failure>>, Error> {
    let Some(answer) = resume::rejoin(ctx, id, config).await else {
        return Ok(None);
    };
    let service = ASKED.get(ctx, &id)?.map(|lane| lane.provider);
    let service = service.unwrap_or_default();
    Ok(Some(heard_answer(ctx, id, &service, true, answer).await))
}

async fn take_step(ctx: &Ctx, id: u64, step: Step) -> Result<Calls, Error> {
    if let Some(asked) = step.asked() {
        resume::asking(ctx, id, asked.config);
    }
    match step {
        Step::Learn { asked, model } => learn(ctx, id, asked, model).await?,
        Step::Compact {
            asked,
            through,
            parts,
        } => compact(ctx, id, asked, through, parts).await?,
        Step::Ask { asked, upto, parts } => return ask(ctx, id, asked, upto, parts).await,
        Step::Again(failure) => resume::again(ctx, id, failure).await?,
        Step::Look { wire, unshown } => pictures::show(ctx, id, wire, unshown).await?,
        Step::Hear(unwritten) => voices::hear(ctx, id, unwritten).await?,
        Step::Take(unread) => copies::take_for(ctx, id, unread).await?,
        Step::List(programs) => {
            for (program, code) in programs {
                own_runs::apart(ctx, own_runs::OwnRun::ListProgram { program, code }).await;
            }
            own_runs::go_on(ctx, id).await;
        }
        Step::HearMore => own_runs::go_on(ctx, id).await,
    }
    Ok(Vec::new())
}

async fn drive(
    ctx: &Ctx,
    id: u64,
    calls: Calls,
    rejoins: Vec<resume::Rejoin>,
) -> Result<(), Error> {
    run_each(ctx, id, calls).await?;
    let mut pending: Vec<_> = rejoins
        .into_iter()
        .map(|rejoin| Box::pin(work(ctx, id, Work::Rejoin(rejoin))))
        .collect();
    let mut tried = Tried::default();
    loop {
        if let Some(step) = claim(ctx, id, &tried)? {
            match &step {
                Step::Look { unshown, .. } => {
                    let looked = unshown.iter().map(|at| (at.seq, at.index));
                    tried.pictures.extend(looked);
                }
                Step::Hear(unwritten) => {
                    let heard = unwritten.iter().map(|message| message.seq);
                    tried.voices.extend(heard);
                }
                Step::Take(unread) => {
                    tried.files.extend(unread.iter().cloned());
                }
                Step::List(_) | Step::HearMore => tried.asks_behind = true,
                Step::Learn { .. } | Step::Compact { .. } | Step::Ask { .. } | Step::Again(_) => {}
            }
            pending.push(Box::pin(work(ctx, id, Work::Step(step))));
        }
        if pending.is_empty() {
            return Ok(());
        }
        let completed = poll_fn(|context| {
            let mut completed = Vec::new();
            for (index, future) in pending.iter_mut().enumerate() {
                if let Poll::Ready(result) = future.as_mut().poll(context) {
                    completed.push((index, result));
                }
            }
            match completed.is_empty() {
                true => Poll::Pending,
                false => Poll::Ready(completed),
            }
        })
        .await;
        for (index, result) in completed.into_iter().rev() {
            drop(pending.swap_remove(index));
            run_each(ctx, id, result?).await?;
        }
    }
}

fn may_ask(thread: &ThreadRow) -> bool {
    let idle = thread.asking == Asking::Idle;
    !thread.closed && idle && thread.due()
}

fn claim(ctx: &ExecCtx, id: u64, tried: &Tried) -> Result<Option<Step>, Error> {
    if tried.asks_behind {
        return Ok(None);
    }
    let mut thread = thread(ctx, id)?;
    // more was held than one run takes in, or a paused turn ended without its continuation (given up,
    // refused)
    if hears_more(ctx, &thread) {
        unhold(ctx, &mut thread)?;
        let is_over = thread.closed && thread.held == 0;
        if is_over {
            crate::leaving::leave(ctx, id)?;
        }
        THREADS.put(ctx, &id, &thread);
    }
    if hears_more(ctx, &thread) {
        return Ok(Some(Step::HearMore));
    }
    let cut_off = voices::cut_off(ctx, id)?;
    if !cut_off.is_empty() {
        return Ok(Some(Step::Hear(cut_off)));
    }
    let changing = crate::model_change::active(ctx, id)?;
    let idle = !thread.closed && thread.asking == Asking::Idle;
    let compacting_idle = crate::idle_compaction::due(ctx, id);
    let ready = idle && (changing || compacting_idle) || may_ask(&thread);
    let stopped = !ready || resume::waits(ctx, id)?;
    if stopped {
        return Ok(None);
    }
    let Some(agent) = running(ctx, thread.agent)? else {
        return Ok(None);
    };
    let new_input = FRAMES
        .get(ctx, &(id, thread.last_input))?
        .is_some_and(|frame| frame.body.heard_input() || matches!(frame.body, Body::Notice { .. }));
    let new_turn = idle && new_input && crate::gather::no_call_runs(ctx, &thread)?;
    let (mut unread, bound) = copies::before_asking(ctx, &thread, &agent, new_turn)?;
    unread.retain(|one| !tried.files.contains(one));
    if !unread.is_empty() {
        let taking = pictures::looking(ctx, id)?;
        return Ok((!taking).then_some(Step::Take(unread)));
    }
    if new_turn {
        crate::public_activity::begin(ctx, &thread)?;
        crate::public_activity::clear_tools(ctx, id)?;
        bound.tell(ctx, &mut thread)?;
    }
    let summary_before = thread.summary;
    let planned = plan(ctx, &mut thread, &agent, tried)?;
    let idle_is_over = compacting_idle && !crate::idle_compaction::due(ctx, id);
    let left_out = thread.summary != summary_before;
    let input_is_next = planned.is_none() && (idle_is_over || left_out) && may_ask(&thread);
    let step = match input_is_next {
        true => plan(ctx, &mut thread, &agent, tried)?,
        false => planned,
    };
    THREADS.put(ctx, &id, &thread);
    Ok(step)
}

fn owes_an_unread_message(ctx: &ExecCtx, thread: &ThreadRow) -> Result<bool, Error> {
    let whole = FRAMES.prefix_of(&thread.id);
    let unread = Range::new(FRAMES.key(&(thread.id, thread.seen + 1)), whole.end);
    for read in FRAMES.walk(ctx, unread)?.frames() {
        if read?.body.owes_an_answer() {
            return Ok(true);
        }
    }
    Ok(false)
}

fn plan(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    agent: &Agent,
    tried: &Tried,
) -> Result<Option<Step>, Error> {
    let (configured, pin, tool_continuation, compact_source) =
        crate::model_change::configured(ctx, thread, agent)?;
    let is_talk = talks::is_talk(ctx, thread.id);
    let waits_for_all = is_talk | (tool_continuation == crate::config::ToolContinuation::Sync);
    let awaiting_tools = waits_for_all
        && thread.open_calls > 0
        && crate::calls::waited_open(ctx, thread.id)?
        && !owes_an_unread_message(ctx, thread)?;
    let waits = awaiting_tools || crate::light::is_posting(ctx, thread.id)?;
    if waits {
        return Ok(None);
    }
    let (config, model) = match configured {
        Configured::Provided {
            config,
            provider,
            window,
            ..
        } => {
            let reach = Reach {
                word: model_program::word(ctx, &provider)?,
                provider,
                name: config.model.clone(),
                window,
            };
            (config, reach)
        }
        unready @ (Configured::Unreadable { .. }
        | Configured::Malformed { .. }
        | Configured::Unprovided { .. }
        | Configured::External) => {
            let text = unready.problem(&agent.path).unwrap_or_default();
            give_up(ctx, thread, text)?;
            return Ok(None);
        }
    };
    let is_told_by_nobody = match talks::person(ctx, thread.id)? {
        Some(person) => {
            let between = (person, agent.number);
            model_program::own_answered_on(ctx, &model.provider, between)?.is_none()
        }
        None => false,
    };
    if is_told_by_nobody {
        give_up(ctx, thread, talks::TOLD_BY_NOBODY.to_owned())?;
        return Ok(None);
    }
    seed(ctx, thread, agent, &config.listen)?;
    let pick = match routes::pick(ctx, thread, &model)? {
        Picked::Chosen(pick) => pick,
        Picked::Held(pick, why) => {
            crate::failures::held(ctx, thread, &model.provider, &why)?;
            pick
        }
        Picked::Refused(why) => {
            let text = model_program::no_answer_now(ctx, &model.provider, &why);
            give_up(ctx, thread, text)?;
            return Ok(None);
        }
        Picked::Unserved(why) => {
            let text = format!("{why}: the model was not asked");
            return Ok(Some(Step::Again(Failure::lost(text))));
        }
    };
    let whole = whole_turns::plan(ctx, thread, &model.provider)?;
    let holder = routes::holder(ctx, thread, &pick)?;
    let gives_way = holder.as_ref().is_some_and(|holder| holder.gives_way);
    let asked = Asked {
        wire: Wire::Harness,
        provider: model.provider.clone(),
        service: pick.service,
        account: pick.account,
        held_by: holder.map(|holder| holder.account),
        thread: thread.id,
        talk: whole_turns::name(ctx, thread, whole)?,
        config: copies::head(ctx)?.id(),
        own: None,
    };
    let fits_what_it_is_told = whole.is_some() || model.window != Window::Unasked;
    if !fits_what_it_is_told {
        thread.asking = Asking::Learning;
        return Ok(Some(Step::Learn { asked, model }));
    }
    let window = model.window.tokens();
    crate::refusals::leave_out(ctx, thread)?;
    reseal(ctx, thread, &asked)?;
    if pictures::looking(ctx, thread.id)? {
        return Ok(None);
    }
    let unshown = pictures::unshown(ctx, thread, asked.wire, &tried.pictures)?;
    if !unshown.is_empty() {
        let wire = asked.wire;
        return Ok(Some(Step::Look { wire, unshown }));
    }
    let unwritten = voices::unwritten(ctx, thread, &tried.voices)?;
    if !unwritten.is_empty() {
        return Ok(Some(Step::Hear(unwritten)));
    }
    if voices::holds(ctx, thread)? {
        return Ok(None);
    }
    let opening = match prepared::opening(
        ctx,
        thread,
        agent,
        &pin,
        (&config, &model.provider),
        whole,
        &tried.files,
    )? {
        Opens::With(opening) => opening,
        Opens::Reads(unread) => return Ok(Some(Step::Take(unread))),
        Opens::Lists(programs) => {
            return Ok(Some(Step::List(programs)));
        }
    };
    let as_it_moves = gives_way.then_some(crate::optional_compaction::MOVING_COMPACTION_TOKENS);
    let threshold = config.compact_at.into_iter().chain(as_it_moves).min();
    let asks = match talks::tools(ctx, thread.id)? {
        Some(tools) => crate::light::Asks {
            tools: Some(tools),
            text_answers: true,
        },
        None => crate::light::Asks {
            tools: whole_turns::tools(&pin, whole),
            text_answers: whole.is_some() || pin.light.is_some(),
        },
    };
    let turn = Turn {
        asked,
        thinking: config.thinking,
        lane: Lane {
            provider: model.word,
            model: model.name.clone(),
        },
        model: model.name.clone(),
        max_tokens: config.max_tokens,
        opening,
        asks,
        whole,
    };
    if whole.is_some() {
        return plan_turn(ctx, thread, turn);
    }
    let changing = crate::model_change::active(ctx, thread.id)?;
    let compacting_idle = crate::idle_compaction::due(ctx, thread.id);
    let must_fit = crowded(thread.context, window, turn.max_tokens, None);
    let reached_compact_at = crowded(thread.context, window, turn.max_tokens, threshold);
    let passed_over = crate::optional_compaction::passed_over(ctx, thread.id)?;
    let may_wait_a_turn = reached_compact_at && !must_fit && !passed_over;
    let a_person_waits =
        may_wait_a_turn && crate::owed::a_persons_answer_is_on_its_way(ctx, thread.id)?;
    let by_size = must_fit || (may_wait_a_turn && !a_person_waits);
    let refused_twice = crate::refusals::compacts(ctx, thread.id)?;
    let must_compact = compact_source || compacting_idle || refused_twice;
    let compact = must_compact || (!changing && by_size);
    let optional = compact && !must_compact && !must_fit;
    match compact {
        true => plan_summary(ctx, thread, turn, optional, tried),
        false => plan_turn(ctx, thread, turn),
    }
}

fn plan_turn(ctx: &ExecCtx, thread: &mut ThreadRow, turn: Turn) -> Result<Option<Step>, Error> {
    let has_nothing_to_tell = turn.whole.is_some() && !whole_turns::has_news(ctx, thread)?;
    if has_nothing_to_tell {
        thread.seen = thread.seen.max(thread.last_input);
        return Ok(None);
    }
    talks::tell_notes(ctx, thread)?;
    prepared::delivered(ctx, thread, &turn.opening)?;
    let parts = match turn.whole {
        Some(known) => news_parts(ctx, thread, &turn, known)?,
        None => turn_parts(ctx, thread, &turn)?,
    };
    let upto = thread.frames;
    thread.asking = Asking::Asked { upto };
    crate::light::asked(ctx, thread, turn.asks)?;
    talks::asked(ctx, thread)?;
    crate::optional_compaction::cleared(ctx, thread.id);
    crate::replies::fresh(ctx, thread.id, &Partial::new(turn.asked.wire))?;
    PASSES.remove(ctx, &thread.id);
    ASKED.put(ctx, &thread.id, &turn.lane);
    match turn.thinking {
        Some(level) => crate::state::ASKED_THINKING.put(ctx, &thread.id, &level),
        None => crate::state::ASKED_THINKING.remove(ctx, &thread.id),
    }
    let own = talks::own_turn(ctx, thread)?.map(Box::new);
    Ok(Some(Step::Ask {
        asked: Asked { own, ..turn.asked },
        upto,
        parts,
    }))
}

fn plan_summary(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    turn: Turn,
    optional: bool,
    tried: &Tried,
) -> Result<Option<Step>, Error> {
    let instruction = crate::prompts::compaction_files(ctx, thread.agent)?;
    let mut unread = copies::unread(ctx, instruction)?;
    unread.retain(|one| !tried.files.contains(one));
    if !unread.is_empty() {
        return Ok(Some(Step::Take(unread)));
    }
    crate::optional_compaction::due(ctx, thread.id, optional)?;
    let compacting_idle = crate::idle_compaction::due(ctx, thread.id);
    let summarized = summarize_parts(ctx, thread, &turn)?;
    let every_prefix_refused = thread.compact_before.is_some();
    let nothing_to_cover = summarized.is_none() && !every_prefix_refused;
    let idle_is_over = compacting_idle && nothing_to_cover;
    if idle_is_over {
        crate::failures::compaction_over(ctx, thread)?;
        crate::idle_compaction::ended(ctx, thread.id);
        return Ok(None);
    }
    let Some((through, parts)) = summarized else {
        if crate::model_change::active(ctx, thread.id)? {
            crate::model_change::failed(
                ctx,
                thread.id,
                "no settled prefix can be compacted for the destination".into(),
            )?;
            return Ok(None);
        }
        if every_prefix_refused {
            thread.compact_before = None;
            let covered = answered_and_settled(ctx, thread)?;
            let why = "no settled prefix fits the model's summary request".to_owned();
            if let Some(through) = last_covered(&covered) {
                crate::summaries::refused(ctx, thread, through, why)?;
                return Ok(None);
            }
            crate::summaries::unanswered(ctx, thread, Failure::last(why))?;
            return match optional {
                true => plan_turn(ctx, thread, turn),
                false => Ok(None),
            };
        }
        return match thread.context {
            Context::Measured(_) => {
                deferred(ctx, thread)?;
                plan_turn(ctx, thread, turn)
            }
            Context::Overflowed => plan_without_largest(ctx, thread, turn),
        };
    };
    talks::asked(ctx, thread)?;
    crate::summaries::clear(ctx, thread.id);
    thread.asking = Asking::Compacting { through };
    let own = talks::own_summary(ctx, thread)?.map(Box::new);
    Ok(Some(Step::Compact {
        asked: Asked { own, ..turn.asked },
        through,
        parts,
    }))
}

pub(crate) const COMPACTION_DEFERRED: &str = "this conversation is due to compact, but nothing since its last summary has settled to summarize through yet: it goes on and compacts at the next settled input";

fn deferred(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    if crate::state::COMPACTION_NOTED.has(ctx, &thread.id) {
        return Ok(());
    }
    crate::state::COMPACTION_NOTED.insert(ctx, &thread.id);
    let text = COMPACTION_DEFERRED.to_owned();
    append(ctx, thread, Body::Notice { text })?;
    Ok(())
}

fn plan_without_largest(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    turn: Turn,
) -> Result<Option<Step>, Error> {
    let too_large = format!("the request does not fit {}'s context window", turn.model);
    let leaves_files_out = talks::is_talk(ctx, thread.id) && unpictured(ctx, thread, &too_large)?;
    if leaves_files_out {
        return plan_turn(ctx, thread, turn);
    }
    let Some(largest) = largest_unseen(ctx, thread, turn.asked.wire)? else {
        let text = format!(
            "the conversation does not fit {}'s context window, even summarized and with everything new left out: start a new conversation or choose a model with a larger context window",
            turn.model
        );
        give_up(ctx, thread, text)?;
        thread.context = Context::Measured(0);
        thread.compact_before = None;
        return Ok(None);
    };
    let model = &turn.model;
    let text = match &largest.pdf {
        Some(pdf) => {
            let why = format!("as it does not fit {model}'s context window");
            pictures::leave_out(ctx, thread.id, turn.asked.wire, pdf, &why)?;
            format!(
                "the PDF {} does not fit {model}'s context window, so the model is told so in its place: send a shorter PDF or choose a model with a larger context window",
                pdf.name
            )
        }
        None => {
            WITHHELD.insert(ctx, &(thread.id, largest.frame.seq));
            let what = named(&largest.frame);
            format!(
                "{what} alone does not fit {model}'s context window, so the model reads it in parts: use thread_search and thread_read to inspect the omitted content"
            )
        }
    };
    append(ctx, thread, Body::Notice { text })?;
    plan_turn(ctx, thread, turn)
}

fn named(frame: &Frame) -> String {
    match &frame.body {
        Body::Result { call, tool, .. }
        | Body::Read { call, tool, .. }
        | Body::Refused { call, tool, .. }
        | Body::Receipt { call, tool }
        | Body::Arrived { call, tool, .. } => {
            format!("the result of {tool} call {call}")
        }
        #[allow(deprecated)]
        Body::Post { .. }
        | Body::Light { .. }
        | Body::Turn { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. }
        | Body::Heard { .. }
        | Body::Harness { .. } => {
            format!("message {}", frame.seq)
        }
    }
}

struct Outsized {
    frame: Frame,
    pdf: Option<pictures::Pdf>,
}

// an image is scaled before it is shown, so only a PDF counts beside a frame's words
fn largest_unseen(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    wire: Wire,
) -> Result<Option<Outsized>, Error> {
    let unseen = tail(ctx, thread)?.into_iter().filter(|frame| {
        let new = frame.seq > thread.seen;
        let input = frame.body.role() == Some(Role::User);
        let kept = !is_left_out(ctx, thread.id, frame.seq);
        new && input && shrinks(&frame.body) && kept
    });
    let mut sized = Vec::new();
    for frame in unseen {
        let one = std::slice::from_ref(&frame);
        let none = Beside::default();
        let message = wire::message(Role::User, one, &none, &Lanes::new(), true);
        let read = match &frame.body {
            Body::Read { len, .. } => *len,
            _ => 0,
        };
        let words = message.len() as u64 + read;
        let pdf = pictures::largest_pdf(ctx, thread.id, frame.seq, wire)?;
        let pdf = pdf.filter(|pdf| pdf.size > words);
        let size = pdf.as_ref().map_or(words, |pdf| pdf.size);
        sized.push((size, Outsized { frame, pdf }));
    }
    let largest = sized.into_iter().max_by_key(|(size, _)| *size);
    Ok(largest.map(|(_, largest)| largest))
}

fn crowded(context: Context, window: Option<u64>, max_tokens: u32, threshold: Option<u64>) -> bool {
    match (context, window) {
        (Context::Overflowed, _) => true,
        (Context::Measured(tokens), _) if threshold.is_some_and(|at| tokens >= at) => true,
        (Context::Measured(_), None) => false,
        (Context::Measured(tokens), Some(window)) => {
            tokens.saturating_add(u64::from(max_tokens)) > window
        }
    }
}

async fn learn(ctx: &Ctx, id: u64, asked: Asked, model: Reach) -> Result<(), Error> {
    crate::threads::model_called(ctx, id, "metadata");
    let head = wire::model_head(&model.name);
    let answer = call_model(
        ctx,
        &asked,
        head,
        Vec::new(),
        crate::metadata_as(id),
        Some("metadata"),
    )
    .await;
    let mut thread = thread(ctx, id)?;
    let read = answer.and_then(|response| {
        let read = wire::learned(&response);
        read.map_err(|text| Failure::answered(text, &response))
    });
    let again = match read {
        Ok(window) => {
            let window = window.map_or(Window::Unreported, Window::Tokens);
            providers::learned(ctx, &model, window);
            None
        }
        Err(failure) => failed(ctx, &mut thread, failure)?,
    };
    settle(ctx, &mut thread)?;
    THREADS.put(ctx, &id, &thread);
    retried(ctx, id, again).await
}

fn failed(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    failure: Failure,
) -> Result<Option<Failure>, Error> {
    let again = failure.again.is_some() && !thread.closed;
    if again {
        return Ok(Some(failure));
    }
    give_up(ctx, thread, failure.text)?;
    Ok(None)
}

async fn retried(ctx: &Ctx, id: u64, again: Option<Failure>) -> Result<(), Error> {
    match again {
        Some(failure) => resume::again(ctx, id, failure).await,
        None => {
            resume::answered(ctx, id);
            Ok(())
        }
    }
}

async fn compact(
    ctx: &Ctx,
    id: u64,
    asked: Asked,
    through: u64,
    parts: Vec<BlobId>,
) -> Result<(), Error> {
    crate::threads::model_called(ctx, id, "summary");
    let head = wire::summary_head();
    let delivery = summary_delivered(ctx, id);
    let answer = call_model(ctx, &asked, head, parts, delivery, Some("summary")).await;
    compacted(ctx, id, asked.wire, through, answer).await
}

async fn compacted(
    ctx: &Ctx,
    id: u64,
    wire: Wire,
    through: u64,
    answer: Result<http::Response, Failure>,
) -> Result<(), Error> {
    let mut thread = thread(ctx, id)?;
    let read = answer.map(|response| {
        let read = crate::summaries::read(ctx, id, &response);
        (read, response)
    });
    let mut again = None;
    match read {
        Ok((Summarized::Summary(summary), _)) => {
            summarize(ctx, &mut thread, wire, through, summary)?;
        }
        Ok((Summarized::Overflow, _)) => {
            thread.compact_before = Some(through);
        }
        Ok((Summarized::Pictures(text), _)) => {
            if crate::model_change::failed(ctx, id, text.clone())? {
                append(ctx, &mut thread, Body::Notice { text })?;
            } else if !unpictured(ctx, &mut thread, &text)? {
                crate::summaries::refused(ctx, &mut thread, through, text)?;
            }
        }
        Ok((Summarized::Refused(text), response)) => {
            let text = crate::summaries::with_request_ids(text, &response);
            crate::summaries::refused(ctx, &mut thread, through, text)?;
        }
        Ok((Summarized::Failed(text), response)) => {
            let text = crate::summaries::with_request_ids(text, &response);
            again = crate::summaries::failed(ctx, &mut thread, text, &response)?;
        }
        Ok((Summarized::TooLarge(text), _)) => {
            if crate::model_change::failed(ctx, id, text.clone())? {
                append(ctx, &mut thread, Body::Notice { text })?;
            } else if !lightened(ctx, &mut thread, &text)? {
                crate::summaries::refused(ctx, &mut thread, through, text)?;
            }
        }
        Err(failure) => again = failed(ctx, &mut thread, failure)?,
    }
    crate::summaries::clear(ctx, id);
    settle(ctx, &mut thread)?;
    THREADS.put(ctx, &id, &thread);
    retried(ctx, id, again).await
}

fn summarize(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    wire: Wire,
    through: u64,
    summary: Summary,
) -> Result<(), Error> {
    crate::threads::model_call_ended(ctx, thread.id, "summary")?;
    crate::usage::summary(
        ctx,
        thread.id,
        thread.frames + 1,
        summary.model,
        summary.usage,
    );
    let block = summary.block;
    talks::tells_notes_anew(ctx, thread.id)?;
    append(ctx, thread, Body::Compaction { wire, block })?;
    routes::answered(ctx, thread.id, thread.frames)?;
    tallies::summarized(ctx, thread.id)?;
    goes_on_from(ctx, thread, through, summary.tokens)?;
    crate::model_change::prepared(ctx, thread.id)
}

pub(crate) fn goes_on_from(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    through: u64,
    tokens: u64,
) -> Result<(), Error> {
    crate::room_rules::forget_through(ctx, thread.id, through)?;
    thread.summary = Some(thread.frames);
    thread.context = Context::Measured(tokens);
    thread.base = through + 1;
    thread.compact_before = None;
    crate::state::COMPACTION_NOTED.remove(ctx, &thread.id);
    crate::optional_compaction::cleared(ctx, thread.id);
    crate::failures::compaction_over(ctx, thread)?;
    crate::refusals::compacted(ctx, thread.id)?;
    crate::idle_compaction::ended(ctx, thread.id);
    pictures::let_go_through(ctx, thread.id, through)?;
    unseal(thread);
    Ok(())
}

/// How whatever a conversation asks for itself may be delivered.
pub(crate) fn deliveries(ctx: &QueryCtx, id: u64) -> Vec<Delivery> {
    match talks::delivered(ctx, id) {
        Some(delivery) => vec![delivery],
        None => crate::deliveries(id).into(),
    }
}

pub(crate) fn delivered(ctx: &QueryCtx, id: u64) -> Delivery {
    let in_batches = || Delivery::Batches {
        deliver: crate::streamed_batch_as(id),
    };
    talks::delivered(ctx, id).unwrap_or_else(in_batches)
}

pub(crate) fn summary_delivered(ctx: &QueryCtx, id: u64) -> Delivery {
    let by_events = || Delivery::Events {
        deliver: streamed_as(id),
    };
    talks::delivered(ctx, id).unwrap_or_else(by_events)
}

async fn ask(
    ctx: &Ctx,
    id: u64,
    asked: Asked,
    upto: u64,
    parts: Vec<BlobId>,
) -> Result<Calls, Error> {
    crate::threads::model_called(ctx, id, "");
    let mut head = wire::turn_head();
    let forming = crate::heard_live::forming(ctx, id)?;
    head.headers.push(forming.header());
    let delivery = delivered(ctx, id);
    let answer = call_model(ctx, &asked, head, parts, delivery, Some("")).await;
    answered_turn(ctx, id, upto, asked.config, answer).await
}

async fn answered_turn(
    ctx: &Ctx,
    id: u64,
    upto: u64,
    config: BlobId,
    answer: Result<http::Response, Failure>,
) -> Result<Calls, Error> {
    let is_whole = talks::is_talk(ctx, id);
    let read = |partial: Option<Partial>| {
        answer.and_then(|response| match is_whole {
            true => read_whole(&response),
            false => read_answer(&response, partial),
        })
    };
    conclude(ctx, id, upto, config, read).await
}

pub(crate) async fn conclude(
    ctx: &Ctx,
    id: u64,
    upto: u64,
    config: BlobId,
    read: impl FnOnce(Option<Partial>) -> Result<Answered, Failure>,
) -> Result<Calls, Error> {
    let partial = crate::replies::read(ctx, id)?;
    let answered = read(partial.clone());
    let called = answered.iter().flat_map(Answered::tools);
    let written = crate::tools::written_in(ctx, thread(ctx, id)?.agent, called)?;
    copies::ready(ctx, written).await?;
    let last_words = crate::unsettled::text_of_the_last(ctx, id, partial.as_ref());
    crate::replies::clear(ctx, id)?;
    let Turned {
        calls,
        again,
        told,
        cut,
    } = turned(ctx, id, upto, config, answered, partial)?;
    crate::unsettled::reply_is_over(ctx, id, last_words)?;
    let mut thread = thread(ctx, id)?;
    settle(ctx, &mut thread)?;
    if let Some(cut) = cut {
        cut.settled(ctx, &mut thread)?;
    }
    THREADS.put(ctx, &id, &thread);
    retried(ctx, id, again).await?;
    crate::refusals::tell(ctx, id, told).await;
    Ok(calls)
}

/// A talk's answer lands whole.
fn read_whole(response: &http::Response) -> Result<Answered, Failure> {
    match wire::whole(response) {
        Answered::Failed(text) if response.status == 200 => Err(Failure::broke(text)),
        Answered::Failed(text) => Err(Failure::answered(text, response)),
        answered => Ok(answered),
    }
}

fn read_answer(response: &http::Response, partial: Option<Partial>) -> Result<Answered, Failure> {
    let stream_ended = response.status == 200 && response.body.is_empty();
    let streamed = partial.filter(|partial| stream_ended && partial.next_seq > 0);
    match streamed {
        Some(partial) => match wire::folded(partial) {
            Answered::Failed(text) => Err(Failure::broke(text)),
            answered => Ok(answered),
        },
        None => match wire::answered(response) {
            Answered::Failed(text) => Err(Failure::answered(text, response)),
            answered => Ok(answered),
        },
    }
}

enum Ending {
    Closed,
    Reply(wire::Reply),
    Overflow,
    Pictures(String),
    Failed(Failure),
    TooLarge(String),
    Refused(wire::Reply),
}

fn ending(closed: bool, answered: Result<Answered, Failure>) -> Ending {
    match (closed, answered) {
        (true, _) => Ending::Closed,
        (false, Ok(Answered::Reply(reply))) if reply.stop == Stop::Refusal => {
            Ending::Refused(reply)
        }
        (false, Ok(Answered::Reply(reply))) => Ending::Reply(reply),
        (false, Ok(Answered::Overflow)) => Ending::Overflow,
        (false, Ok(Answered::Pictures(text))) => Ending::Pictures(text),
        (false, Ok(Answered::Failed(text))) => Ending::Failed(Failure::last(text)),
        (false, Ok(Answered::TooLarge(text))) => Ending::TooLarge(text),
        (false, Err(failure)) => Ending::Failed(failure),
    }
}

fn whole_blocks(partial: Partial) -> wire::Reply {
    let mut said = partial.said;
    if let Forming::Kept { .. } = partial.forming {
        said.pop();
    }
    wire::Reply {
        model: partial.model,
        said,
        stop: partial.stop.unwrap_or(Stop::ToolUse),
        usage: partial.usage,
        stop_details: None,
    }
}

/// What stands of a reply that is not asked for again, though it broke: one that made a call, which
/// runs or is about to, and a whole turn that has begun, since either has done some of its work.
fn what_stands(ctx: &QueryCtx, id: u64, partial: Option<Partial>) -> Option<wire::Reply> {
    let partial = partial?;
    let has_begun = whole_turns::asks(ctx, id) && partial.next_seq > 0;
    let reply = whole_blocks(partial);
    let is_a_call = |said: &Said| matches!(said, Said::ToolUse { .. });
    let stands = has_begun || reply.said.iter().any(is_a_call);
    stands.then_some(reply)
}

struct Turned {
    calls: Vec<(u64, String)>,
    again: Option<Failure>,
    told: Option<crate::refusals::Told>,
    cut: Option<crate::output_limit::Cut>,
}

fn turned(
    ctx: &ExecCtx,
    id: u64,
    upto: u64,
    config: BlobId,
    answered: Result<Answered, Failure>,
    partial: Option<Partial>,
) -> Result<Turned, Error> {
    let mut thread = thread(ctx, id)?;
    thread.asking = Asking::Running;
    let mut again = None;
    let mut told = None;
    let mut cut = None;
    let calls = match ending(thread.closed, answered) {
        Ending::Closed => match what_stands(ctx, id, partial) {
            Some(reply) => record(ctx, &mut thread, upto, config, reply)?,
            None => Vec::new(),
        },
        Ending::Reply(reply) if reply.stop == Stop::MaxTokens => {
            cut = Some(crate::output_limit::Cut::of(ctx, &thread, &reply)?);
            record(ctx, &mut thread, upto, config, reply)?
        }
        Ending::Reply(reply) => {
            let was_cut = whole_turns::was_cut(ctx, id, &reply);
            let calls = record(ctx, &mut thread, upto, config, reply)?;
            if was_cut {
                let text = crate::room_for_a_person::SAID.to_owned();
                append(ctx, &mut thread, Body::Notice { text })?;
            }
            calls
        }
        Ending::Refused(reply) => match what_stands(ctx, id, partial) {
            Some(whole) => {
                let refusal = crate::refusals::described(ctx, &thread, &reply)?;
                let calls = record(ctx, &mut thread, upto, config, whole)?;
                crate::refusals::refused_after_calls(ctx, &mut thread, refusal)?;
                calls
            }
            None => {
                told = crate::refusals::refused(ctx, &mut thread, &reply)?;
                Vec::new()
            }
        },
        Ending::Overflow => {
            crate::model_change::overflowed(ctx, id)?;
            let calls = match what_stands(ctx, id, partial) {
                Some(reply) => record(ctx, &mut thread, upto, config, reply)?,
                None => Vec::new(),
            };
            thread.context = Context::Overflowed;
            calls
        }
        Ending::Pictures(text) => {
            let reply = what_stands(ctx, id, partial);
            let called = reply.is_some();
            let calls = match reply {
                Some(reply) => record(ctx, &mut thread, upto, config, reply)?,
                None => Vec::new(),
            };
            let changing = crate::model_change::failed(ctx, id, text.clone())?;
            let hidden = !changing && unpictured(ctx, &mut thread, &text)?;
            if changing {
                append(ctx, &mut thread, Body::Notice { text })?;
            } else if !hidden {
                match called {
                    true => append(ctx, &mut thread, Body::Notice { text })?,
                    false => again = failed(ctx, &mut thread, Failure::last(text))?,
                };
            }
            calls
        }
        Ending::TooLarge(text) => {
            if crate::model_change::failed(ctx, id, text.clone())? {
                append(ctx, &mut thread, Body::Notice { text })?;
            } else if !lightened(ctx, &mut thread, &text)? {
                again = failed(ctx, &mut thread, Failure::last(text))?;
            }
            Vec::new()
        }
        Ending::Failed(failure) => match what_stands(ctx, id, partial) {
            Some(reply) => {
                let calls = record(ctx, &mut thread, upto, config, reply)?;
                let text = crate::room_for_a_person::why_it_ended(ctx, id, failure)?;
                append(ctx, &mut thread, Body::Notice { text })?;
                calls
            }
            None => {
                again = failed(ctx, &mut thread, failure)?;
                Vec::new()
            }
        },
    };
    for (block, live) in LIVE.of(ctx, id)? {
        let_go_of_a_call(ctx, id, block, live)?;
    }
    BEFORE.remove(ctx, &id);
    THREADS.put(ctx, &id, &thread);
    Ok(Turned {
        calls,
        again,
        told,
        cut,
    })
}

async fn stall(ctx: &Ctx, id: u64, error: &Error) {
    let text = format!("the agent stopped: {}", refusal(error));
    let ended = crate::replies::clear(ctx, id).and_then(|()| stopped(ctx, id, text));
    if ended.is_ok() {
        asks_what_came(ctx, id).await;
    }
}

fn stopped(ctx: &ExecCtx, id: u64, text: String) -> Result<(), Error> {
    let mut thread = thread(ctx, id)?;
    let compacting = matches!(thread.asking, Asking::Compacting { .. });
    if compacting {
        crate::summaries::clear(ctx, id);
    }
    gave_up(ctx, &mut thread, compacting, text)?;
    settle(ctx, &mut thread)?;
    THREADS.put(ctx, &id, &thread);
    Ok(())
}

/// What was heard while a step went on that was given up is asked in a run of its own.
async fn asks_what_came(ctx: &Ctx, id: u64) {
    let asks = thread(ctx, id).is_ok_and(|thread| may_ask(&thread) || hears_more(ctx, &thread));
    if asks {
        own_runs::go_on(ctx, id).await;
    }
}

/// Gives up the step that a refused run of harness left open, by the little that says so: what the
/// run was at may be what was too much for it.
pub(crate) async fn broke_off(ctx: &Ctx, id: u64, text: String) -> Result<(), Error> {
    let asking = thread(ctx, id)?.asking;
    if asking != Asking::Idle {
        let _the_answer_is_in_as_a_rule = resume::withdraw(ctx, id).await;
    }
    if matches!(asking, Asking::Asked { .. }) {
        for (index, _) in LIVE.of(ctx, id)? {
            whole_turns::over(ctx, id, index)?;
        }
        crate::calls::void_reply(ctx, id, "harness could not take the model's reply in").await?;
        BEFORE.remove(ctx, &id);
        crate::replies::clear(ctx, id)?;
    }
    stopped(ctx, id, text)?;
    asks_what_came(ctx, id).await;
    Ok(())
}

fn unpictured(ctx: &ExecCtx, thread: &mut ThreadRow, text: &str) -> Result<bool, Error> {
    if !pictures::hide(ctx, thread.id, text)? {
        return Ok(false);
    }
    unseal(thread);
    let text = format!(
        "{text}: every image and file so far reaches the model as words from now on, and it is asked again"
    );
    append(ctx, thread, Body::Notice { text })?;
    Ok(true)
}

fn lightened(ctx: &ExecCtx, thread: &mut ThreadRow, text: &str) -> Result<bool, Error> {
    if unpictured(ctx, thread, text)? {
        return Ok(true);
    }
    let Some(frame) = largest_input(ctx, thread)? else {
        return Ok(false);
    };
    WITHHELD.insert(ctx, &(thread.id, frame.seq));
    if frame.seq < thread.tail_from {
        unseal(thread);
    }
    let text = format!(
        "{} makes the request larger than the model's service takes ({text}), so the model reads it in parts: use thread_search and thread_read to inspect the omitted content",
        named(&frame)
    );
    append(ctx, thread, Body::Notice { text })?;
    Ok(true)
}

fn largest_input(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Option<Frame>, Error> {
    let whole = FRAMES.prefix_of(&thread.id);
    let range = Range::new(FRAMES.key(&(thread.id, thread.base)), whole.end);
    let mut largest: Option<(u64, Frame)> = None;
    for read in FRAMES.walk(ctx, range)?.frames() {
        let frame = read?;
        let is_input = frame.body.role() == Some(Role::User);
        let may_go = is_input && shrinks(&frame.body) && !is_left_out(ctx, thread.id, frame.seq);
        if !may_go {
            continue;
        }
        let size = frame.body.size();
        let is_largest = largest.as_ref().is_none_or(|(most, _)| size >= *most);
        if is_largest {
            largest = Some((size, frame));
        }
    }
    Ok(largest.map(|(_, frame)| frame))
}

fn shrinks(body: &Body) -> bool {
    let is_whole_as_it_stands =
        matches!(body, Body::Receipt { .. }) || crate::kept_tools::changes_tools(body);
    !is_whole_as_it_stands
}

/// Whether the turn ends with this call. A turn that a program does whole ends as that program says.
pub(crate) fn ends_its_turn(
    ctx: &QueryCtx,
    thread: u64,
    tool: &str,
    input: &serde_json::Value,
) -> bool {
    ends_turn(tool, input) == Some(true) && !whole_turns::asks(ctx, thread)
}

fn acknowledge(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    call: &str,
    tool: &str,
    input: &str,
    answer: crate::tools::Answer,
) -> Result<bool, Error> {
    let input: Option<serde_json::Value> = serde_json::from_str(input).ok();
    let key = (thread.id, call.to_owned());
    let quiet = answer == crate::tools::Answer::Nil;
    let body = match quiet {
        true => {
            crate::calls::QUIET.insert(ctx, &key);
            let ends = input.as_ref();
            let ends = ends.is_some_and(|input| ends_its_turn(ctx, thread.id, tool, input));
            let its_words_are_posted = crate::light::answering(ctx, thread.id)?.is_some();
            let only_posts_reach = posts(tool) && !its_words_are_posted;
            let text = match (ends, only_posts_reach) {
                (true, _) => crate::tools::POSTED,
                (false, true) => crate::tools::POSTED_AND_GOES_ON,
                (false, false) => crate::tools::NIL_ANSWER,
            };
            let text = text.to_owned();
            Body::Result {
                call: call.to_owned(),
                tool: tool.to_owned(),
                text,
                failed: false,
            }
        }
        false => {
            if !input.as_ref().is_some_and(crate::tools::detached) {
                crate::threads::note_call(ctx, thread.id, call, |open| open.waited = true);
            }
            Body::Receipt {
                call: call.to_owned(),
                tool: tool.to_owned(),
            }
        }
    };
    append(ctx, thread, body)?;
    Ok(quiet)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Recorded {
    Settled,
    Due,
}

impl Recorded {
    fn or(self, other: Recorded) -> Recorded {
        match self {
            Recorded::Settled => other,
            Recorded::Due => Recorded::Due,
        }
    }
}

struct Made {
    at: (u64, u64),
    block_of_the_turn: u64,
    call: String,
    tool: String,
    input: String,
    answer: crate::tools::Answer,
    carries_on: bool,
    /// Whether the turn's agent took its result while it went on.
    was_had: bool,
}

/// One call of a turn that is over, its frames written: whether the model is asked again for it, and
/// the call where it is still to run.
fn recorded_call(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    made: Made,
) -> Result<(Recorded, Option<(u64, String)>), Error> {
    let Made {
        at,
        block_of_the_turn,
        call,
        tool,
        input,
        answer,
        carries_on,
        was_had,
    } = made;
    if let Some(body) = talks::answered_here(ctx, thread, [&call, &tool, &input])? {
        append(ctx, thread, body)?;
        return Ok((Recorded::Due, None));
    }
    let acknowledged = match carries_on {
        true => Recorded::Due,
        false => Recorded::Settled,
    };
    let outcome = match LIVE.get(ctx, &(thread.id, block_of_the_turn))? {
        Some(Live { outcome, .. }) => outcome,
        None => match place(ctx, thread, &call, &tool, &input, at)? {
            Placed::Refused { problem } => Some(Body::Refused {
                call: call.clone(),
                tool: tool.clone(),
                problem,
            }),
            Placed::Relaying => {
                acknowledge(ctx, thread, &call, &tool, &input, answer)?;
                return Ok((acknowledged, Some((block_of_the_turn, call))));
            }
        },
    };
    if let Some(refused @ Body::Refused { .. }) = outcome {
        append(ctx, thread, refused)?;
        return Ok((Recorded::Due, None));
    }
    let quiet = acknowledge(ctx, thread, &call, &tool, &input, answer)?;
    let left = match outcome {
        Some(body) => came_of(ctx, thread, call, quiet, body, was_had)?,
        None => Recorded::Settled,
    };
    Ok((left.or(acknowledged), None))
}

fn came_of(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    call: String,
    quiet: bool,
    body: Body,
    was_had: bool,
) -> Result<Recorded, Error> {
    let key = (thread.id, call);
    crate::calls::QUIET.remove(ctx, &key);
    let rests = crate::calls::rests(ctx, &key);
    let pictures = pictures::taken(ctx, thread.id, &key.1)?;
    let settled = quiet && matches!(body, Body::Arrived { failed: false, .. });
    match (settled, was_had) {
        (true, _) => {}
        (false, true) => {
            append(ctx, thread, body)?;
            pictures::keep(ctx, thread.id, thread.frames, pictures);
        }
        (false, false) => say_with(ctx, thread, body, pictures)?,
    }
    Ok(match settled || rests {
        true => Recorded::Settled,
        false => Recorded::Due,
    })
}

/// What a whole turn said up to a step of its, as it goes on.
pub(crate) struct Page {
    pub(crate) upto: u64,
    pub(crate) blocks_before: u64,
    pub(crate) model: String,
    pub(crate) said: Vec<Said>,
}

pub(crate) fn write_page(ctx: &ExecCtx, thread: &mut ThreadRow, page: Page) -> Result<u64, Error> {
    let Page {
        upto,
        blocks_before,
        model,
        said,
    } = page;
    let id = thread.id;
    let seen = thread.seen.max(upto);
    let only_it_came_since = thread.last_input <= seen;
    let asked = calls_in(&said);
    let lane = ASKED.get(ctx, &id)?;
    let model = match &lane {
        Some(lane) if model.is_empty() => lane.model.clone(),
        _ => model,
    };
    let turn = Body::Turn {
        model,
        config: resume::asked_config(ctx, MODEL_ASKS.get(ctx, &id)?, thread)?,
        said,
        stop: Stop::Pause,
        usage: Usage::default(),
    };
    append(ctx, thread, turn)?;
    let frame = thread.frames;
    if let Some(lane) = lane {
        LANES.put(ctx, &(id, frame), &lane);
    }
    if !asked.is_empty() {
        crate::light::called(ctx, id, frame)?;
    }
    let by_tool = ByTool::of(ctx, thread.agent);
    let earlier = LIVE.of(ctx, id)?.into_iter();
    let earlier: Vec<_> = earlier
        .filter(|(block, _)| *block < blocks_before && whole_turns::had(ctx, id, *block))
        .collect();
    for (index, call, tool, input) in asked {
        let block_of_the_turn = blocks_before + index;
        let answer = by_tool.answer(&tool);
        if !whole_turns::had(ctx, id, block_of_the_turn) {
            acknowledge(ctx, thread, &call, &tool, &input, answer)?;
            crate::calls::QUIET.remove(ctx, &(id, call));
            continue;
        }
        let made = Made {
            at: (frame, index),
            block_of_the_turn,
            call,
            tool,
            input,
            answer,
            carries_on: false,
            was_had: true,
        };
        recorded_call(ctx, thread, made)?;
        if let Some(live) = LIVE.get(ctx, &(id, block_of_the_turn))? {
            crate::public_activity::uncalled(ctx, &(id, live.call.clone()));
            let_go_of_a_call(ctx, id, block_of_the_turn, live)?;
        }
    }
    for (block, live) in earlier {
        came_of_an_earlier_page(ctx, thread, &live, true)?;
        crate::public_activity::uncalled(ctx, &(id, live.call.clone()));
        let_go_of_a_call(ctx, id, block, live)?;
    }
    whole_turns::told(ctx, thread)?;
    thread.seen = match only_it_came_since {
        true => seen.max(thread.last_input),
        false => seen,
    };
    Ok(frame)
}

fn came_of_an_earlier_page(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    live: &Live,
    was_had: bool,
) -> Result<Recorded, Error> {
    let key = (thread.id, live.call.clone());
    let made = CALLS.get(ctx, &key)?;
    let by_tool = ByTool::of(ctx, thread.agent);
    let quiet = made.is_some_and(|made| by_tool.answer(&made.tool) == crate::tools::Answer::Nil);
    match live.outcome.clone().and_then(whole_turns::as_news) {
        Some(body) => came_of(ctx, thread, key.1, quiet, body, was_had),
        None => {
            if quiet {
                crate::calls::QUIET.insert(ctx, &key);
            }
            Ok(Recorded::Settled)
        }
    }
}

fn let_go_of_a_call(ctx: &ExecCtx, id: u64, block: u64, live: Live) -> Result<(), Error> {
    let key = (id, live.call);
    if live.outcome.is_some() {
        crate::gather::forget(ctx, id, &key.1)?;
        SHOWN.remove(ctx, &key);
    }
    LIVE.remove(ctx, &(id, block));
    whole_turns::over(ctx, id, block)
}

fn calls_in(said: &[Said]) -> Vec<(u64, String, String, String)> {
    let calls = (0u64..).zip(said).filter_map(|(index, said)| match said {
        Said::ToolUse { id, name, input } => Some((index, id.clone(), name.clone(), input.clone())),
        Said::Text(_)
        | Said::Thinking { .. }
        | Said::RedactedThinking(_)
        | Said::ServerToolUse { .. }
        | Said::ServerToolResult(_)
        | Said::Cited { .. } => None,
    });
    calls.collect()
}

fn record(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    upto: u64,
    config: BlobId,
    mut reply: wire::Reply,
) -> Result<Vec<(u64, String)>, Error> {
    let goes_on = whole_turns::goes_on(ctx, thread, &mut reply);
    let blocks_before = crate::turn_pages::before(ctx, thread.id)?.blocks;
    let says_nothing = blocks_before == 0 && whole_turns::may_not_have_heard(&reply.said);
    let may_not_have_heard = goes_on && says_nothing;
    thread.seen = thread.seen.max(upto);
    let stop = reply.stop;
    thread.last_stop = Some(stop);
    crate::failures::cleared(ctx, thread)?;
    crate::threads::model_call_ended(ctx, thread.id, "")?;
    let usage = reply.usage;
    let summed = match whole_turns::asks(ctx, thread.id) {
        true => 0,
        false => usage.input + usage.cache_read + usage.cache_write + usage.output,
    };
    let tokens = PASSES.get(ctx, &thread.id)?.unwrap_or(summed);
    PASSES.remove(ctx, &thread.id);
    thread.context = Context::Measured(tokens);
    let asked = calls_in(&reply.said);
    let answer = match (stop, goes_on) {
        (Stop::MaxTokens, _) => None,
        (_, true) => crate::light::asked_on(ctx, thread, &reply.said)?,
        (_, false) => crate::light::answer(ctx, thread, &reply)?,
    };
    whole_turns::ASKED_ON.remove(ctx, &thread.id);
    let answers_from = reply.said.len() as u64;
    let posts = match &answer {
        Some(crate::light::Answer::Posted { call, .. }) => Some(call.as_str()),
        Some(crate::light::Answer::HeldBack { .. } | crate::light::Answer::GoesOn { .. })
        | None => None,
    };
    let made: Vec<&str> = (asked.iter().map(|(_, call, _, _)| call.as_str()))
        .chain(posts)
        .collect();
    let window = match ASKED.get(ctx, &thread.id)? {
        Some(lane) => crate::kept::window(ctx, thread.id, &lane.provider, &reply.model)?.tokens(),
        None => None,
    };
    crate::post_facts::recorded(
        ctx,
        thread.id,
        &made,
        crate::state::ASKED_THINKING.get(ctx, &thread.id)?,
        &crate::PostTurn {
            model: reply.model.clone(),
            usage,
            context: thread.context,
            window,
        },
    );
    let actual_model = reply.model.clone();
    let turn = Body::Turn {
        model: reply.model,
        config,
        said: reply.said,
        stop,
        usage,
    };
    append(ctx, thread, turn)?;
    if let Some(lane) = ASKED.get(ctx, &thread.id)? {
        LANES.put(ctx, &(thread.id, thread.frames), &lane);
    }
    routes::answered(ctx, thread.id, thread.frames)?;
    if let Some(lane) = ASKED.get(ctx, &thread.id)? {
        crate::model_change::answered(ctx, thread, &lane.provider, &actual_model)?;
    }
    tallies::turned(ctx, thread.id, &usage)?;
    let by_tool = ByTool::of(ctx, thread.agent);
    let inputs = asked
        .iter()
        .map(|(_, _, _, input)| serde_json::from_str(input));
    let inputs: Vec<serde_json::Value> = inputs.map(Result::unwrap_or_default).collect();
    let names = asked.iter().map(|(_, _, tool, _)| tool.as_str());
    let answers: Vec<_> = names.clone().map(|tool| by_tool.answer(tool)).collect();
    let after = turn_end::after(names.clone().zip(&inputs), &mut |tool| by_tool.answer(tool));
    let whole = whole_turns::asks(ctx, thread.id);
    let says_it_ends = !whole && turn_end::says_it_ends(names.zip(&inputs));
    let answers_carry_on = !whole && after == After::AskedAtOnce;
    let turn_frame = thread.frames;
    let made_calls = !asked.is_empty() && whole;
    if made_calls {
        crate::light::called(ctx, thread.id, turn_frame)?;
    }
    let more_came = thread.last_input > thread.seen;
    let mut recorded = Recorded::Settled;
    let made = asked.into_iter().zip(answers);
    let made = made.map(|((index, call, tool, input), answer)| Made {
        at: (turn_frame, index),
        block_of_the_turn: blocks_before + index,
        call,
        tool,
        input,
        answer,
        carries_on: answers_carry_on,
        was_had: whole_turns::had(ctx, thread.id, blocks_before + index),
    });
    let (had, untold): (Vec<Made>, Vec<Made>) = made.partition(|made| made.was_had);
    let mut earlier = LIVE.of(ctx, thread.id)?;
    earlier.retain(|(block, _)| *block < blocks_before);
    let was_had = |(block, _): &(u64, Live)| whole_turns::had(ctx, thread.id, *block);
    let (had_earlier, untold_earlier): (Vec<_>, Vec<_>) = earlier.into_iter().partition(was_had);
    for made in had {
        recorded_call(ctx, thread, made)?;
    }
    for (_, live) in had_earlier {
        came_of_an_earlier_page(ctx, thread, &live, true)?;
    }
    if !may_not_have_heard {
        whole_turns::told(ctx, thread)?;
    }
    for (_, live) in untold_earlier {
        recorded = recorded.or(came_of_an_earlier_page(ctx, thread, &live, false)?);
    }
    let mut calls = Vec::new();
    for made in untold {
        let (left, to_run) = recorded_call(ctx, thread, made)?;
        recorded = recorded.or(left);
        calls.extend(to_run);
    }
    match answer {
        Some(crate::light::Answer::Posted { call, input }) => {
            crate::light::is_written(ctx, thread.id)?;
            let position = (turn_frame, answers_from);
            match crate::calls::place_answer(ctx, thread, &call, &input, position)? {
                Placed::Refused { problem } => {
                    let told = crate::light::not_posted(ctx, thread.id, &call, &input, &problem)?;
                    if told.input() {
                        recorded = Recorded::Due;
                    }
                    append(ctx, thread, told)?;
                }
                Placed::Relaying => calls.push((answers_from, call)),
            }
        }
        Some(crate::light::Answer::HeldBack {
            call,
            answers,
            had_words,
        }) => {
            let told = crate::light::held_back(ctx, thread.id, &call, &answers, had_words)?;
            append(ctx, thread, told)?;
            recorded = Recorded::Due;
        }
        Some(crate::light::Answer::GoesOn {
            call,
            answers,
            had_answered,
        }) => {
            let told = crate::light::goes_on(ctx, thread.id, &call, &answers, had_answered);
            append(ctx, thread, told)?;
            recorded = Recorded::Due;
        }
        None => {}
    }
    let is_over = match stop {
        Stop::MaxTokens => false,
        Stop::ToolUse | Stop::Pause => says_it_ends,
        _ => true,
    };
    let ended = is_over && recorded == Recorded::Settled;
    if ended {
        crate::owed::turn_ended(ctx, thread)?;
    }
    let settled = recorded == Recorded::Settled || stop == Stop::MaxTokens;
    let seen = settled && !more_came;
    if seen {
        thread.seen = thread.seen.max(thread.last_input);
    }
    Ok(calls)
}
