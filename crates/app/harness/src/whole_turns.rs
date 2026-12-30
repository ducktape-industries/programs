//! An agent whose provider's program does its turns whole (`Turns::Whole`): an agent of
//! somebody else's making, which keeps its conversation itself. Each thread and each direct room is a
//! talk of its own. It is told only what is new there, and once; its calls of this network's tools
//! run while it goes on, and each result is handed to it at once; the text its turn ends on is posted
//! as its answer. It has the tools its settings name and no other, and some ops it never sends.
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, Range};
use abi::role::halo::Capability;
use harness_provider_trait::{Op as Tells, Returned, Turns, UnderWay};
use identity_contract::CallsAccount as _;
use messaging_trait::{Address, Message, PageRequest, Resource};
use store::{Map, Set};

use crate::agents::{Agent, name_of, running, thread};
use crate::config::{Pin, ToolContinuation};
use crate::model_program;
use crate::state::{FRAMES, LIVE, MODEL_ASKS, MODEL_KEPT, PASSES, THREADS};
use crate::threads::Lasting;
use crate::tools::Answer;
use crate::tools::turn_end::ByTool;
use crate::unsettled::Between;
use crate::wire::harness::{ToACall, to_a_call};
use crate::{Body, Event, Frame, Op, Place, Said, Stop, ThreadRow, wire};

/// The newest frame a conversation's talk was told, while its agent's turns are whole.
pub(crate) const TOLD: Map<u64, u64> = Map::new("whole-turns-told/");

/// The calls of the turn that goes on, by where they stand in it, whose results its agent took. That
/// one was handed to the turn doesn't say so: only the turn itself does (`model_wire::Event::Had`).
pub(crate) const HAD: Set<(u64, u64)> = Set::new("whole-turns-had/");

/// The calls of the turn that goes on, by where they stand in it, that its agent goes on without: it was
/// told that they are under way (`model_wire::Event::UnderWay`).
pub(crate) const WENT_ON: Set<(u64, u64)> = Set::new("whole-turns-went-on/");

/// The conversations whose last turn broke off and was asked on, and whether that turn had answered by
/// then: the text the next one ends on is the end of both, and would answer a second time.
pub(crate) const ASKED_ON: Map<u64, bool> = Map::new("whole-turns-asked-on/");

/// How many tokens fit in the context of a conversation's agent, as the agent said last. Two agents of
/// one provider differ in it, and one agent's talks do where each chooses its own model.
pub(crate) const FITS: Map<u64, u64> = Map::new("whole-turns-fits/");

/// The talk of a conversation that is held at no one place.
const EVERYWHERE: &str = "everywhere";

/// How much of what was said at its places a talk that is not known is told, newest first.
const RECORD_BYTES: usize = 120_000;
const RECORD_PAGE: u64 = 50;

pub(crate) fn asks(ctx: &QueryCtx, thread: u64) -> bool {
    TOLD.has(ctx, &thread)
}

/// The name a conversation's requests carry for it.
pub(crate) fn name(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    whole: Option<Known>,
) -> Result<String, Error> {
    match whole {
        Some(_) => talk(ctx, thread),
        None => Ok(thread.id.to_string()),
    }
}

/// A talk is named by its place, since another conversation takes the place when this one closes, and
/// the talk goes on.
pub(crate) fn talk(ctx: &QueryCtx, thread: &ThreadRow) -> Result<String, Error> {
    Ok(talk_at(crate::conversations::binding(ctx, thread)?))
}

/// `talk`, of what no step of the conversation moves.
pub(crate) fn talk_of(ctx: &QueryCtx, one: &Lasting) -> Result<String, Error> {
    Ok(talk_at(crate::conversations::binding_of(ctx, one)?))
}

fn talk_at(bound: Option<Place>) -> String {
    bound.map_or_else(|| EVERYWHERE.to_owned(), |place| place.key())
}

pub(crate) fn of_provider(ctx: &QueryCtx, provider: &str, agent: u64) -> Result<bool, Error> {
    let turns = model_program::turns(ctx, provider, agent, String::new())?;
    Ok(turns != Turns::Replies)
}

/// Whether the turns of the agent are whole by what its settings name now.
pub(crate) fn does(ctx: &QueryCtx, agent: &Agent) -> Result<bool, Error> {
    match crate::agents::provider(ctx, &agent.path) {
        Some(provider) => of_provider(ctx, &provider, agent.number),
        None => Ok(false),
    }
}

/// Notes how a conversation is about to be asked. A talk that is not known is told again all that
/// an agent is told once.
pub(crate) fn plan(
    ctx: &ExecCtx,
    thread: &ThreadRow,
    provider: &str,
) -> Result<Option<Known>, Error> {
    let talk = talk(ctx, thread)?;
    let turns = model_program::turns(ctx, provider, thread.agent, talk)?;
    let is_new_to_it = matches!(turns, Turns::Replies) == asks(ctx, thread.id);
    if is_new_to_it {
        crate::prepared::let_go(ctx, thread.id);
    }
    let Turns::Whole { knows_the_talk } = turns else {
        TOLD.remove(ctx, &thread.id);
        return Ok(None);
    };
    if is_new_to_it {
        TOLD.put(ctx, &thread.id, &thread.seen);
    }
    if !knows_the_talk {
        crate::kept_system::let_go(ctx, thread.id);
    }
    // the program is sent the tools whole at each turn, so none is told as a change of the last
    crate::kept_tools::let_go(ctx, thread.id);
    Ok(Some(Known(knows_the_talk)))
}

/// Whether whoever does the turn still has what was said before in the talk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Known(pub bool);

/// The only tools an agent is asked with: those its settings name, and none where a whole turn's name
/// none, since harness has no other bound on what it may call.
pub(crate) fn tools(pin: &Pin, whole: Option<Known>) -> Option<Vec<String>> {
    let named = pin.named_tools().map(<[String]>::to_vec);
    named.or_else(|| whole.map(|_| Vec::new()))
}

/// Before a turn is told the network's rules: a talk that is not known is told all of them again.
pub(crate) fn told_afresh(ctx: &ExecCtx, thread: &ThreadRow, agent: &Agent) -> Result<(), Error> {
    let kept = MODEL_KEPT.get(ctx, &thread.id)?.map(|kept| kept.provider);
    let provider = kept.or_else(|| crate::agents::provider(ctx, &agent.path));
    let Some(provider) = provider else {
        return Ok(());
    };
    let turns = model_program::turns(ctx, &provider, agent.number, talk(ctx, thread)?)?;
    let is_unknown = turns
        == Turns::Whole {
            knows_the_talk: false,
        };
    if is_unknown {
        crate::network_context::forget(ctx, thread.id);
    }
    Ok(())
}

/// Whether a closed conversation is at a turn of a talk that another has by now. The agent keeps one
/// session of a talk, and two turns at once would write in it, so the older ends as it is resumed.
pub(crate) fn lost_its_talk(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let row = thread(ctx, id)?;
    let is_at_its_last_turn = row.closed && row.asking != crate::Asking::Idle && asks(ctx, id);
    if !is_at_its_last_turn {
        return Ok(false);
    }
    let heir = crate::conversations::heir(ctx, id)?;
    Ok(heir.is_some_and(|heir| heir.place == row.place))
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    TOLD.remove(ctx, &thread);
    FITS.remove(ctx, &thread);
    ASKED_ON.remove(ctx, &thread);
}

/// Whether a turn that broke off through nothing its agent did (`Stop::Pause`) is asked on. It is once,
/// so a turn that breaks what runs it doesn't do so for ever: where the one asked on breaks off too, it is
/// over, and its last words, which say so, are its answer. The reply is left with the stop it has here.
pub(crate) fn goes_on(ctx: &QueryCtx, thread: &ThreadRow, reply: &mut wire::Reply) -> bool {
    let broke_off = asks(ctx, thread.id) & (reply.stop == Stop::Pause);
    if !broke_off {
        return false;
    }
    let goes_on = !(ASKED_ON.has(ctx, &thread.id) | thread.closed);
    reply.stop = match goes_on {
        true => Stop::ToolUse,
        false => Stop::EndTurn,
    };
    goes_on
}

/// Whether the turn that goes on is the rest of one that had answered before it broke off.
pub(crate) fn had_answered(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    Ok(ASKED_ON.get(ctx, &thread)?.unwrap_or(false))
}

/// Whether nothing in a turn that broke off shows that its agent heard what it was asked: all it holds
/// is the word that it broke off.
pub(crate) fn may_not_have_heard(said: &[Said]) -> bool {
    said.len() < 2
}

/// Keeps what the agent of a conversation says of its context as its turn ends.
pub(crate) fn fills(ctx: &ExecCtx, id: u64, events: &[Event]) {
    if !asks(ctx, id) {
        return;
    }
    let mut said = events
        .iter()
        .filter_map(|event| model_wire::event_data(&event.data));
    let Some(over) = said.find_map(|data| crate::wire::harness::over(&data)) else {
        return;
    };
    if let Some(filled) = &over.context {
        PASSES.put(ctx, &id, &filled.tokens);
    }
    match over.context.and_then(|filled| filled.window) {
        Some(tokens) => FITS.put(ctx, &id, &tokens),
        None => FITS.remove(ctx, &id),
    }
}

pub(crate) fn window(ctx: &QueryCtx, thread: u64) -> Result<Option<u64>, Error> {
    match asks(ctx, thread) {
        true => FITS.get(ctx, &thread),
        false => Ok(None),
    }
}

/// Whether a conversation's turn was handed to its agent's program and the agent has not begun it, as
/// where the computer it works on is off. No account of a provider is waited for then.
pub(crate) fn is_on_its_way(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let is_handed_on = asks(ctx, thread) && MODEL_ASKS.has(ctx, &thread);
    if !is_handed_on {
        return Ok(false);
    }
    let Some(program) = model_program::of_conversation(ctx, thread)? else {
        return Ok(false);
    };
    let delivered = vec![crate::turns::delivered(thread)];
    Ok(!model_program::waiting(ctx, &program, delivered)?.is_empty())
}

/// What the computer is called that such a turn is on its way to, where no other may take it.
pub(crate) fn its_computer(ctx: &QueryCtx, thread: u64) -> Result<Option<String>, Error> {
    let Some(node) = model_program::open_on(ctx, thread, crate::turns::delivered(thread))? else {
        return Ok(None);
    };
    crate::agents::holder(ctx, node)?
        .map(|account| ctx.called(account))
        .transpose()
}

pub(crate) fn has_news(ctx: &ExecCtx, thread: &ThreadRow) -> Result<bool, Error> {
    Ok(!untold(ctx, thread)?.is_empty())
}

fn untold(ctx: &ExecCtx, thread: &ThreadRow) -> Result<Vec<Frame>, Error> {
    let told = TOLD.get(ctx, &thread.id)?.unwrap_or(0);
    let whole = FRAMES.prefix_of(&thread.id);
    let since = Range::new(FRAMES.key(&(thread.id, told + 1)), whole.end);
    let mut news = Vec::new();
    for (_, frame) in FRAMES.scan(ctx, since)? {
        let Some(body) = as_news(frame.body) else {
            continue;
        };
        news.push(crate::turns::shown(ctx, thread.id, Frame { body, ..frame }));
    }
    Ok(news)
}

/// What the talk was not told yet, before it all that was said at its places where it is not known.
pub(crate) fn news(ctx: &ExecCtx, thread: &ThreadRow, known: Known) -> Result<Vec<Frame>, Error> {
    let mut news = untold(ctx, thread)?;
    let record = match known.0 {
        true => None,
        false => record(ctx, thread, &news)?,
    };
    if let Some(text) = record {
        let author = Principal::Account(thread.agent);
        let first = Frame {
            seq: 0,
            height: ctx.env().height,
            time: ctx.env().time,
            body: Body::Post { author, text },
        };
        news.insert(0, first);
    }
    Ok(news)
}

fn as_news(body: Body) -> Option<Body> {
    match body {
        Body::Refused {
            call,
            tool,
            problem,
        } => Some(Body::Arrived {
            call,
            tool,
            text: problem,
            failed: true,
        }),
        Body::Result {
            call,
            tool,
            text,
            failed,
        } => Some(Body::Arrived {
            call,
            tool,
            text,
            failed,
        }),
        Body::Arrived { .. } | Body::Read { .. } => Some(body),
        body => body.heard_input().then_some(body),
    }
}

/// The messages of a resource that the news brings: a number names one only within its resource.
fn heard_seqs(news: &[Frame], resource: &Resource) -> Vec<u64> {
    let heard = news.iter().filter_map(|frame| match &frame.body {
        Body::Heard { items } => Some(items),
        _ => None,
    });
    heard
        .flatten()
        .filter(|item| item.envelope.place.resource == *resource)
        .filter_map(|item| item.envelope.seq)
        .collect()
}

const RECORD: &str = "Said here before, as this network keeps it, oldest first:";
const FORGOTTEN: &str = "You spoke here before and no longer remember it. Open your answer by saying so in one short sentence, in the language spoken here. What was said is below, as this network keeps it, oldest first:";
const OLDER: &str = "(What was said earlier still is left out here.)";

/// What was said at each place of the conversation. Each may take an equal share of the bytes the ones
/// read before it left, and the first place, where the talk began, is read last and may take the rest.
fn record(ctx: &QueryCtx, thread: &ThreadRow, news: &[Frame]) -> Result<Option<String>, Error> {
    let first = crate::conversations::binding(ctx, thread)?;
    let also = crate::conversations::also(ctx, thread.id)?;
    let places: Vec<Place> = first.into_iter().chain(also).collect();
    let myself = Principal::Account(thread.agent);
    let mut left = RECORD_BYTES;
    let mut spoke = false;
    let mut last_first = Vec::new();
    for (before, place) in places.iter().enumerate().rev() {
        let read = Reading {
            ctx,
            agent: thread.agent,
            left_out: heard_seqs(news, &place.resource()),
            most: left / (before + 1),
        };
        let mut newest_first = Vec::new();
        let is_whole = read.place(place, &mut newest_first)?;
        if newest_first.is_empty() {
            continue;
        }
        left = left.saturating_sub(bytes(&newest_first));
        spoke |= newest_first.iter().any(|said| said.by == myself);
        let names_it = (places.len() > 1).then(|| format!("In {}:", place.words()));
        let older = (!is_whole).then(|| OLDER.to_owned());
        let lines = newest_first.into_iter().rev().map(|said| said.line);
        let there: Vec<String> = names_it.into_iter().chain(older).chain(lines).collect();
        last_first.push(there.join("\n\n"));
    }
    if last_first.is_empty() {
        return Ok(None);
    }
    let head = match spoke {
        true => FORGOTTEN,
        false => RECORD,
    };
    last_first.push(head.to_owned());
    last_first.reverse();
    Ok(Some(last_first.join("\n\n")))
}

struct Line {
    by: Principal,
    line: String,
}

fn bytes(lines: &[Line]) -> usize {
    lines.iter().map(|said| said.line.len()).sum()
}

struct Reading<'a> {
    ctx: &'a QueryCtx,
    agent: u64,
    left_out: Vec<u64>,
    most: usize,
}

impl Reading<'_> {
    /// Whether all of it was taken.
    fn place(&self, place: &Place, into: &mut Vec<Line>) -> Result<bool, Error> {
        let at = place.address();
        let Some(root) = place.root() else {
            return self.timeline(&at, into, true);
        };
        let replies = crate::rooms::thread_at(at.clone(), Some(root));
        let is_whole = self.timeline(&replies, into, false)?;
        let opened = crate::messages::said_at(self.ctx, self.agent, &at.resource, root);
        if let Some(opened) = opened {
            self.take(&opened, into);
        }
        Ok(is_whole)
    }

    fn timeline(
        &self,
        at: &Address,
        into: &mut Vec<Line>,
        with_threads: bool,
    ) -> Result<bool, Error> {
        let mut page = PageRequest::first(RECORD_PAGE);
        loop {
            let said = crate::messages::newest_first(self.ctx, self.agent, at, page)?;
            for message in &said.items {
                let answered = with_threads && message.replies > 0;
                if answered {
                    let replies = crate::rooms::thread_at(at.clone(), Some(message.seq));
                    self.timeline(&replies, into, false)?;
                }
                self.take(message, into);
                if bytes(into) > self.most {
                    return Ok(false);
                }
            }
            let Some(next) = said.next else {
                return Ok(true);
            };
            page = PageRequest {
                after: Some(next),
                limit: Some(RECORD_PAGE),
            };
        }
    }

    fn take(&self, said: &Message, into: &mut Vec<Line>) {
        let is_told_apart = self.left_out.contains(&said.seq);
        let text = heard_text::text_read_alone(self.ctx, &said.blocks);
        let says_nothing = said.deleted || text.trim().is_empty();
        if is_told_apart || says_nothing {
            return;
        }
        let name = name_of(self.ctx, &said.author);
        let at = crate::clock::utc(said.time);
        into.push(Line {
            by: said.author.clone(),
            line: format!("{name}, seq={} time={at}:\n{text}", said.seq),
        });
    }
}

/// The conversation of the thread or the direct room a message stands in, opened with the first
/// words said to the agent there; a message at the top level of a room opens its own thread's.
pub(crate) fn apart(
    ctx: &ExecCtx,
    agent: &Agent,
    said: &Message,
    actor: &Principal,
) -> Result<Option<(ThreadRow, String, bool)>, Error> {
    if !does(ctx, agent)? {
        return Ok(None);
    }
    let room = crate::rooms::room(said);
    let between_two = chat_contract::dm_peers(&room).is_some();
    let root = match between_two {
        true => None,
        false => said
            .thread()
            .or_else(|| said.takes_threads().then_some(said.seq)),
    };
    crate::conversations::given_at(ctx, agent, Place::at(&room, root)?, actor)
}

/// Has the turn go on without a call that is not back soon: one it asked that of (`detach`), and each
/// where its agent's settings don't have it wait. One that answers nothing, or only that it started, is
/// answered soon enough. The turn waits for it where the program that does it can't be told.
pub(crate) async fn called(
    ctx: &Ctx,
    id: u64,
    call: &str,
    tool: &str,
    input: &str,
) -> Result<(), Error> {
    if !asks(ctx, id) {
        return Ok(());
    }
    let agent = thread(ctx, id)?.agent;
    let goes_on = is_detached(input) || goes_on_by_itself(ctx, agent)?;
    let is_told = goes_on && brings_a_result(ctx, agent, tool);
    if !is_told {
        return Ok(());
    }
    let under_way = UnderWay {
        delivery: crate::turns::delivered(id),
        calls: vec![call.to_owned()],
    };
    let _waits_for_it_when_refused =
        model_program::told(ctx, id, agent, &Tells::UnderWay(under_way)).await;
    Ok(())
}

fn is_detached(input: &str) -> bool {
    let input = serde_json::from_str(input).unwrap_or_default();
    crate::tools::detached(&input)
}

fn goes_on_by_itself(ctx: &QueryCtx, agent: u64) -> Result<bool, Error> {
    let settings = running(ctx, agent)?;
    let continuation = settings.map(|agent| crate::agents::tool_continuation(ctx, &agent.path));
    Ok(continuation == Some(ToolContinuation::Async))
}

fn brings_a_result(ctx: &QueryCtx, agent: u64, tool: &str) -> bool {
    ByTool::of(ctx, agent).answer(tool) == Answer::Result
}

/// Whether a turn whose agent has nothing left to say may end though calls of its still run: its
/// conversation is closed, something else waits to be heard, or each of them was asked not to be waited
/// for.
pub(crate) fn had_enough(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let row = thread(ctx, id)?;
    let waits_for_no_call = row.closed || row.held > 0;
    if waits_for_no_call {
        return Ok(true);
    }
    let Some(partial) = crate::replies::read(ctx, id)? else {
        return Ok(true);
    };
    let is_waited_for = |said: &Said| match said {
        Said::ToolUse { input, .. } => !is_detached(input),
        _ => false,
    };
    let mut live = LIVE.of(ctx, id)?.into_iter();
    let waits = live.any(|(index, _)| {
        let made = usize::try_from(index)
            .ok()
            .and_then(|at| partial.said.get(at));
        !had(ctx, id, index) && made.is_some_and(is_waited_for)
    });
    Ok(!waits)
}

/// Hands what came of a call to the turn that made it, while that goes on. Until the turn says that its
/// agent took it, it counts as not told, and is told with what comes next.
pub(crate) async fn returned(
    ctx: &Ctx,
    id: u64,
    index: u64,
    call: &str,
    result: &Body,
) -> Result<(), Error> {
    if !asks(ctx, id) {
        return Ok(());
    }
    let Some(parts) = crate::turns::result_parts(ctx, id, index, result).await? else {
        return Ok(());
    };
    let is_of_this_call = |live: crate::state::Live| live.call == call;
    if !LIVE.get(ctx, &(id, index))?.is_some_and(is_of_this_call) {
        return over(ctx, id, index);
    }
    let agent = thread(ctx, id)?.agent;
    let returned = Returned {
        delivery: crate::turns::delivered(id),
        call: call.to_owned(),
        result: parts,
    };
    let _told_with_what_comes_next_when_refused =
        model_program::told(ctx, id, agent, &Tells::Returned(returned)).await;
    Ok(())
}

/// Notes what the turn says its agent was answered for each call.
pub(crate) fn answered(ctx: &ExecCtx, id: u64, said: &[Said], events: &[Event]) {
    if !asks(ctx, id) {
        return;
    }
    let answered = events
        .iter()
        .filter_map(|event| model_wire::event_data(&event.data))
        .filter_map(|data| to_a_call(&data));
    for answered in answered {
        let (call, noted) = match answered {
            ToACall::Had(call) => (call, &HAD),
            ToACall::UnderWay(call) => (call, &WENT_ON),
        };
        let is_it = |said: &Said| matches!(said, Said::ToolUse { id, .. } if *id == call);
        if let Some(index) = said.iter().position(is_it) {
            noted.insert(ctx, &(id, index as u64));
        }
    }
}

pub(crate) fn had(ctx: &QueryCtx, id: u64, index: u64) -> bool {
    HAD.has(ctx, &(id, index))
}

/// Lets go of what a turn that is over had while it went on.
pub(crate) fn over(ctx: &ExecCtx, id: u64, index: u64) -> Result<(), Error> {
    if !asks(ctx, id) {
        return Ok(());
    }
    HAD.remove(ctx, &(id, index));
    WENT_ON.remove(ctx, &(id, index));
    crate::turns::let_go_of_result(ctx, id, index);
    crate::pictures::no_longer_of_a_call(ctx, id, index)
}

/// The talk was told every frame there is, so no request reads one of them again.
pub(crate) fn told(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    if !asks(ctx, thread.id) {
        return Ok(());
    }
    TOLD.put(ctx, &thread.id, &thread.frames);
    thread.tail_from = thread.frames + 1;
    crate::pictures::let_go_through(ctx, thread.id, thread.frames)
}

/// What answers is what a turn wrote since it began its last step or call. A step may end behind those
/// words, as a command does that its agent left running: it takes nothing away from them.
pub(crate) fn between_words(said: &Said) -> Between {
    match said {
        Said::ServerToolResult(_) => Between::Parts,
        Said::ServerToolUse { .. } | Said::ToolUse { .. } => Between::Passes,
        Said::Text(_) | Said::Cited { .. } | Said::Thinking { .. } | Said::RedactedThinking(_) => {
            Between::Nothing
        }
    }
}

/// Whether the turn that goes on may end for a message that waits: no step of its own runs, nobody
/// can have read a word of the answer it writes, and it took a step, was answered a call or begins an
/// answer that is to answer that message too.
pub(crate) fn may_end(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let Some(partial) = crate::replies::read(ctx, id)? else {
        return Ok(false);
    };
    let runs_a_step = !crate::pairing::unanswered_in(&partial.said).is_empty();
    if runs_a_step || crate::unsettled::are_read(ctx, id)? {
        return Ok(false);
    }
    let is_done = |said: &Said| matches!(said, Said::ServerToolResult(_));
    let took_a_step = partial.said.iter().any(is_done) || was_answered(ctx, id)?;
    Ok(took_a_step || crate::light::begins_behind(ctx, id, &partial.said)?)
}

fn was_answered(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    for answered in [&HAD, &WENT_ON] {
        let first = answered.prefix_of(&id).limit(1);
        if !answered.scan(ctx, first)?.is_empty() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Why harness sends no such op for an agent whose turns are whole, whatever its settings name and
/// wherever the op stands: what it reads can mislead it, and it runs where nobody here looks.
pub(crate) fn refuses(
    ctx: &QueryCtx,
    agent: u64,
    thread: Option<u64>,
    target: &str,
    payload: &[u8],
) -> Result<(), Error> {
    let is_whole = match thread {
        Some(thread) => asks(ctx, thread),
        None => match running(ctx, agent)? {
            Some(agent) => does(ctx, &agent)?,
            None => false,
        },
    };
    if !is_whole {
        return Ok(());
    }
    let env = ctx.env();
    let filled = env.role(target).cloned();
    let program = ctx.runs_as(&filled.unwrap_or_else(|_| target.to_owned()))?;
    let is_harness = program == ctx.runs_as(&env.program)?;
    let is_identity = program == ctx.runs_as(env.role(abi::role::IDENTITY)?)?;
    let why = if is_harness {
        (!is_its_own(ctx, agent, payload)?).then_some("what agents are told and how they run")
    } else if is_identity {
        Some("who accounts are and whom they answer")
    } else {
        runs_commands(ctx, &program)?.then_some("what runs on a computer")
    };
    match why {
        Some(what) => Err(::program::unauthorized(format!(
            "harness sends no op to {target} for an agent that does its turns outside this network: it changes {what}. Ask a person, or an agent that may",
        ))),
        None => Ok(()),
    }
}

/// The ops of harness that touch only the agent's own waiting: what it booked, what it answered, and
/// which of its conversations hears a place, such as the change it opened.
fn is_its_own(ctx: &QueryCtx, agent: u64, payload: &[u8]) -> Result<bool, Error> {
    Ok(match abi::decode::<Op>(payload) {
        Ok(Op::Bind { thread, .. }) => {
            let row = THREADS.get(ctx, &thread)?;
            row.is_some_and(|row| row.agent == agent)
        }
        Ok(
            Op::Book { .. }
            | Op::BookAt { .. }
            | Op::Unbook { .. }
            | Op::NoteToSelf { .. }
            | Op::Answered { .. },
        ) => true,
        _ => false,
    })
}

fn starts_something(power: &Capability) -> bool {
    matches!(
        power,
        Capability::Process
            | Capability::Shell
            | Capability::Screen
            | Capability::Input
            | Capability::Command
    )
}

fn runs_commands(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let halo = ctx.env().role(abi::role::HALO)?.clone();
    let asked = halo_contract::Query::Grants {
        program: program.to_owned(),
    };
    let mut powers = match ctx.query(halo.clone(), &asked)? {
        halo_contract::Reply::Grants(row) => row.unwrap_or_default().grants,
        other => return Err(::program::unexpected_reply(&halo, "Grants", &other)),
    };
    let asked = halo_contract::Query::Optional {
        program: program.to_owned(),
    };
    match ctx.query(halo.clone(), &asked)? {
        halo_contract::Reply::Optional(optional) => powers.extend(optional),
        other => return Err(::program::unexpected_reply(&halo, "Optional", &other)),
    }
    Ok(powers.iter().any(starts_something))
}
