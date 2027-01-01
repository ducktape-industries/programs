//! An agent whose provider's program does its turns whole (`Turns::Whole`): an agent of
//! somebody else's making, which keeps one talk per harness conversation. It is told only what
//! is new, and once. Its calls run while it goes on, each result handed to it at once. The text
//! its turn ends on is posted as its answer. It has the tools its settings name and no other.
use ::program::{Ctx, Error, ExecCtx, Principal, QueryCtx, Range};
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use harness_provider_trait::{Returned, Turns, Waits};
use identity_role::CallsAccount as _;
use messaging_trait::{Address, Message, PageRequest, Resource};
use scheduler_role::run_apart;
use store::{Map, Set};
use subscriptions_trait::{Announced, announcement};

use crate::agents::{Agent, name_of, running, thread};
use crate::config::{Pin, ToolContinuation};
use crate::conversations::Opening;
use crate::model_program;
use crate::state::{FRAMES, LIVE, Live, MODEL_ASKS, PASSES, THREADS};
use crate::threads::Lasting;
use crate::tools::Answer;
use crate::tools::turn_end::ByTool;
use crate::unsettled::Between;
use crate::{Body, Event, Frame, HeardInput, HeardWhy, Op, Place, Said, Stop, ThreadRow, wire};

/// The newest frame a conversation's talk was told, while its agent's turns are whole.
pub(crate) const TOLD: Map<u64, u64> = Map::new("whole-turns-told/");

/// The calls of the turn that goes on, by where they stand in it, whose results its agent took. That
/// one was handed to the turn doesn't say so: only the turn itself does (`model_wire::Event::Had`).
pub(crate) const HAD: Set<(u64, u64)> = Set::new("whole-turns-had/");

/// The conversations whose last turn broke off and was asked on, and whether that turn had answered by
/// then: the text the next one ends on is the end of both, and would answer a second time.
pub(crate) const ASKED_ON: Map<u64, bool> = Map::new("whole-turns-asked-on/");

/// How many tokens fit in the context of a conversation's agent, as the agent said last. Two agents of
/// one provider differ in it, and one agent's talks do where each chooses its own model.
pub(crate) const FITS: Map<u64, u64> = Map::new("whole-turns-fits/");

/// Where harness says below its own name, by the agent's number, that a talk is over, and the word for
/// it (`docs/harness-wire.md`, "A talk that is over").
const OVER_AT: &str = "talks";
const IS_OVER: &str = "talk-over";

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

/// The canonical talk's name across reopenings and the last page of places it heard, newest first.
#[derive(Clone, Default, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Talk {
    began_with: Option<u64>,
    heard_at: Vec<Place>,
}

pub(crate) const TALKS: Map<u64, Talk> = Map::new("canonical-talks/");

pub(crate) fn succeeded(
    ctx: &ExecCtx,
    agent: &Agent,
    id: u64,
    previous: u64,
    opening: &Opening,
) -> Result<(), Error> {
    let mut talk = match TALKS.get(ctx, &previous)? {
        Some(talk) => talk,
        None if matches!(opening, Opening::Continue) => return Ok(()),
        None if does(ctx, agent)? => Talk::default(),
        None => return Ok(()),
    };
    match opening {
        Opening::Continue => {}
        Opening::Fresh | Opening::Fork { .. } => {
            talk.began_with = Some(id);
            if matches!(opening, Opening::Fresh) {
                talk.heard_at.clear();
            }
        }
        Opening::Bound(_) | Opening::External => return Ok(()),
    }
    TALKS.put(ctx, &id, &talk);
    Ok(())
}

pub(crate) fn talk(ctx: &QueryCtx, thread: &ThreadRow) -> Result<String, Error> {
    talk_at(ctx, thread.id, &thread.place, &thread.title)
}

pub(crate) fn talk_of(ctx: &QueryCtx, one: &Lasting) -> Result<String, Error> {
    talk_at(ctx, one.id, &one.place, &one.title)
}

fn talk_at(ctx: &QueryCtx, id: u64, place: &str, title: &str) -> Result<String, Error> {
    if let Some(bound) = crate::channels::opened_bound(place, title) {
        return Ok(bound.key());
    }
    let began = TALKS.get(ctx, &id)?.and_then(|talk| talk.began_with);
    Ok(match began {
        Some(first) => format!("{EVERYWHERE}/{first}"),
        None => EVERYWHERE.to_owned(),
    })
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
    let turns = model_program::turns(ctx, provider, thread.agent, talk.clone())?;
    let is_new_to_it = matches!(turns, Turns::Replies) == asks(ctx, thread.id);
    if is_new_to_it {
        crate::prepared::let_go(ctx, thread.id);
    }
    let Turns::Whole { knows_the_talk } = turns else {
        if is_new_to_it {
            says_it_is_over(ctx, thread.agent, &talk);
        }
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

pub(crate) fn unknown(ctx: &QueryCtx, thread: &ThreadRow, agent: &Agent) -> Result<bool, Error> {
    let kept = crate::kept::next(ctx, thread.id)?.map(|kept| kept.provider);
    let provider = kept.or_else(|| crate::agents::provider(ctx, &agent.path));
    let Some(provider) = provider else {
        return Ok(false);
    };
    let turns = model_program::turns(ctx, &provider, agent.number, talk(ctx, thread)?)?;
    Ok(turns
        == Turns::Whole {
            knows_the_talk: false,
        })
}

pub(crate) fn heard_at(ctx: &QueryCtx, thread: u64) -> Result<Vec<Place>, Error> {
    Ok(TALKS.get(ctx, &thread)?.unwrap_or_default().heard_at)
}

/// Whether a closed conversation is at a turn of a talk that another has by now. The agent keeps one
/// session of a talk, and two turns at once would write in it, so the older ends as it is resumed.
pub(crate) fn lost_its_talk(ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
    let row = thread(ctx, id)?;
    let is_at_its_last_turn = row.closed && row.asking != crate::Asking::Idle && asks(ctx, id);
    if !is_at_its_last_turn {
        return Ok(false);
    }
    let Some(heir) = crate::conversations::heir(ctx, id)? else {
        return Ok(false);
    };
    Ok(talk(ctx, &heir)? == talk(ctx, &row)?)
}

/// A conversation that is closed asks for no turn any more. Its talk is over where no other goes on with
/// it.
pub(crate) fn let_go(ctx: &ExecCtx, thread: &ThreadRow) -> Result<(), Error> {
    let id = thread.id;
    if asks(ctx, id) {
        let talk = talk(ctx, thread)?;
        let heir = crate::conversations::heir(ctx, id)?;
        let goes_on_in = heir.map(|heir| self::talk(ctx, &heir)).transpose()?;
        if goes_on_in.as_ref() != Some(&talk) {
            says_it_is_over(ctx, thread.agent, &talk);
        }
    }
    TOLD.remove(ctx, &id);
    FITS.remove(ctx, &id);
    ASKED_ON.remove(ctx, &id);
    Ok(())
}

/// Whoever did the turns of a talk may keep something running for the next one, which it ends then.
fn says_it_is_over(ctx: &ExecCtx, agent: u64, talk: &str) {
    let by_number = agent.to_string();
    let Some(address) = ducklink::path(&ctx.env().program, &[OVER_AT, &by_number]) else {
        return;
    };
    let over = Announced {
        addresses: vec![address],
        kind: IS_OVER.to_owned(),
        by: None,
        text: format!("a talk of agent {agent} is over"),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: abi::encode(&talk.to_owned()),
    };
    if let Some((subscriptions, announce)) = announcement(ctx, over) {
        run_apart(ctx, subscriptions, announce);
    }
}

/// Whether a turn that broke off through nothing its agent did (`Stop::Pause`) is asked on. It is once,
/// so a turn that breaks what runs it doesn't do so for ever: where the one asked on breaks off too, it is
/// over, and its last words, which say so, are its answer. The reply is left with the stop it has here.
pub(crate) fn goes_on(ctx: &QueryCtx, thread: &ThreadRow, reply: &mut wire::Reply) -> bool {
    let broke_off = asks(ctx, thread.id) & (reply.stop == Stop::Pause);
    if !broke_off {
        return false;
    }
    let paused_before = thread.last_stop == Some(Stop::ToolUse) && ASKED_ON.has(ctx, &thread.id);
    let goes_on = !(paused_before || thread.closed);
    reply.stop = match goes_on {
        true => Stop::ToolUse,
        false => Stop::EndTurn,
    };
    goes_on
}

/// Whether a turn stopped before its agent was done, as for a person's message.
pub(crate) fn was_cut(ctx: &QueryCtx, id: u64, reply: &wire::Reply) -> bool {
    reply.stop == Stop::ToolUse && asks(ctx, id)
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

/// A conversation's turn that was handed to its agent's program and that the agent has not begun, as
/// where the computer it works on is off. No account of a provider is waited for then.
pub(crate) fn on_its_way(ctx: &QueryCtx, thread: u64) -> Result<Option<Waits>, Error> {
    let is_handed_on = asks(ctx, thread) && MODEL_ASKS.has(ctx, &thread);
    if !is_handed_on {
        return Ok(None);
    }
    let Some(program) = model_program::of_conversation(ctx, thread)? else {
        return Ok(None);
    };
    let delivered = vec![crate::turns::delivered(ctx, thread)];
    let waiting = model_program::waiting(ctx, &program, delivered)?;
    Ok(waiting.into_iter().next())
}

/// What the computer is called that such a turn is on its way to, where no other may take it.
pub(crate) fn its_computer(ctx: &QueryCtx, on_its_way: Waits) -> Result<Option<String>, Error> {
    let Some(key) = on_its_way.on else {
        return Ok(None);
    };
    ctx.ask_role(identity_role::ask::OfKey { key })?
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
    for read in FRAMES.walk(ctx, since)?.frames() {
        let frame = read?;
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
    let record = record(ctx, thread, &news, known)?;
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

pub(crate) fn as_news(body: Body) -> Option<Body> {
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

pub(crate) fn discussion(item: &HeardInput) -> Option<Place> {
    let heard = &item.envelope;
    let at = heard.place.post.clone()?;
    let asks = heard.why.asks() || matches!(heard.why, HeardWhy::ToSay { .. });
    if !asks {
        return None;
    }
    let root = heard.thread.or(heard.seq.filter(|_| heard.threads));
    Some(Place::of(at, root))
}

pub(crate) fn places_of(body: &Body, places: &mut Vec<Place>) {
    let Body::Heard { items } = body else { return };
    for mut place in items.iter().rev().filter_map(discussion) {
        if rooms_trait::direct::peers(&place.room()).is_some() {
            place = Place::of(place.address(), None);
        }
        if !places.contains(&place) {
            places.push(place);
        }
    }
}

fn record(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    news: &[Frame],
    known: Known,
) -> Result<Option<String>, Error> {
    let bound = crate::channels::opened_bound(&thread.place, &thread.title);
    let mut places = Vec::new();
    let lost;
    if let Some(first) = bound {
        if known.0 {
            return Ok(None);
        }
        places.push(first);
        places.extend(crate::conversations::also(ctx, thread.id)?);
        lost = true;
    } else {
        let talk = TALKS.get(ctx, &thread.id)?.unwrap_or_default();
        for frame in news.iter().rev() {
            places_of(&frame.body, &mut places);
        }
        if known.0 {
            lost = false;
            places.retain(|place| !talk.heard_at.contains(place));
        } else {
            lost = !talk.heard_at.is_empty()
                && (talk.began_with != Some(thread.id)
                    || TOLD.get(ctx, &thread.id)?.unwrap_or(0)
                        > crate::state::INHERITED_THROUGH
                            .get(ctx, &thread.id)?
                            .unwrap_or(0));
            for place in talk.heard_at {
                if !places.contains(&place) {
                    places.push(place);
                }
            }
        }
    }
    let myself = Principal::Account(thread.agent);
    let mut left = RECORD_BYTES;
    let mut spoke = false;
    let mut last_first = Vec::new();
    for (before, place) in places.iter().enumerate().rev() {
        let share = left / (before + 1);
        let mut read = Reading {
            ctx,
            agent: thread.agent,
            left_out: heard_seqs(news, &place.resource()),
            remaining: share,
        };
        let mut newest_first = Vec::new();
        let is_whole = read.place(place, &mut newest_first)?;
        let empty = newest_first.is_empty() && is_whole;
        if empty {
            continue;
        }
        left -= share - read.remaining;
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
    let head = match lost && spoke {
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

struct Reading<'a> {
    ctx: &'a QueryCtx,
    agent: u64,
    left_out: Vec<u64>,
    remaining: usize,
}

impl Reading<'_> {
    /// Whether all of it was taken.
    fn place(&mut self, place: &Place, into: &mut Vec<Line>) -> Result<bool, Error> {
        let at = place.address();
        let Some(root) = place.root() else {
            return self.timeline(&at, into, true);
        };
        let replies = crate::timelines::thread_at(at.clone(), Some(root));
        let is_whole = self.timeline(&replies, into, false)?;
        let opened = crate::messages::said_at(self.ctx, self.agent, &at.resource, root);
        let took_root = opened.is_none_or(|message| self.take(&message, into));
        Ok(took_root && is_whole)
    }

    fn timeline(
        &mut self,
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
                    let replies = crate::timelines::thread_at(at.clone(), Some(message.seq));
                    if !self.timeline(&replies, into, false)? {
                        return Ok(false);
                    }
                }
                if !self.take(message, into) {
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

    fn take(&mut self, said: &Message, into: &mut Vec<Line>) -> bool {
        let is_told_apart = self.left_out.contains(&said.seq);
        let text = heard_text::text_read_alone(self.ctx, &said.blocks);
        let says_nothing = said.deleted || text.trim().is_empty();
        let omitted = is_told_apart || says_nothing;
        if omitted {
            return true;
        }
        let name = name_of(self.ctx, &said.author);
        let at = crate::clock::utc(said.time);
        let line = format!("{name}, seq={} time={at}:\n{text}", said.seq);
        let fits = line.len() <= self.remaining;
        let line = match fits {
            true => line,
            false if self.remaining > '…'.len_utf8() => {
                let end = line.floor_char_boundary(self.remaining - '…'.len_utf8());
                format!("{}…", &line[..end])
            }
            false => return false,
        };
        self.remaining -= line.len();
        into.push(Line {
            by: said.author.clone(),
            line,
        });
        fits
    }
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
    let goes_on_without = Returned {
        delivery: crate::turns::delivered(ctx, id),
        call: call.to_owned(),
        result: None,
    };
    let _waits_for_it_when_refused = model_program::told(ctx, id, agent, goes_on_without).await;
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
    for (_, live) in untaken(ctx, id)? {
        let input = match input_of(&partial.said, &live.call) {
            Some(input) => Some(input),
            None => crate::calls::in_its_turn(ctx, id, &live.call)?,
        };
        let is_waited_for = input.is_some_and(|input| !is_detached(&input));
        if is_waited_for {
            return Ok(false);
        }
    }
    Ok(true)
}

fn untaken(ctx: &QueryCtx, id: u64) -> Result<Vec<(u64, Live)>, Error> {
    let mut live = LIVE.of(ctx, id)?;
    live.retain(|(index, _)| !had(ctx, id, *index));
    Ok(live)
}

fn input_of(said: &[Said], made: &str) -> Option<String> {
    said.iter().find_map(|said| match said {
        Said::ToolUse { id, input, .. } if id == made => Some(input.clone()),
        _ => None,
    })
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
    let is_of_this_call = |live: Live| live.call == call;
    if !LIVE.get(ctx, &(id, index))?.is_some_and(is_of_this_call) {
        return over(ctx, id, index);
    }
    let agent = thread(ctx, id)?.agent;
    let returned = Returned {
        delivery: crate::turns::delivered(ctx, id),
        call: call.to_owned(),
        result: Some(parts),
    };
    let _told_with_what_comes_next_when_refused =
        model_program::told(ctx, id, agent, returned).await;
    Ok(())
}

/// Notes the calls whose results the turn says that its agent took.
pub(crate) fn answered(ctx: &ExecCtx, id: u64, events: &[Event]) -> Result<(), Error> {
    if !asks(ctx, id) {
        return Ok(());
    }
    let had = events
        .iter()
        .filter_map(|event| model_wire::event_data(&event.data))
        .filter_map(|data| crate::wire::harness::had(&data));
    for call in had {
        if let Some(index) = LIVE.index_of(ctx, id, &call)? {
            HAD.insert(ctx, &(id, index));
        }
    }
    Ok(())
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
    crate::turns::let_go_of_result(ctx, id, index);
    crate::pictures::no_longer_of_a_call(ctx, id, index)
}

/// The talk was told every frame there is, so no request reads one of them again.
pub(crate) fn told(ctx: &ExecCtx, thread: &mut ThreadRow) -> Result<(), Error> {
    if !asks(ctx, thread.id) {
        return Ok(());
    }
    if crate::channels::opened_bound(&thread.place, &thread.title).is_none() {
        let mut talk = TALKS.get(ctx, &thread.id)?.unwrap_or_default();
        let after = TOLD.get(ctx, &thread.id)?.unwrap_or(0);
        let mut heard = Vec::new();
        let mut back = FRAMES.back_from(thread.id, thread.frames);
        while let Some(frame) = back.next(ctx)? {
            if frame.seq <= after {
                break;
            }
            places_of(&frame.body, &mut heard);
        }
        talk.heard_at.retain(|place| !heard.contains(place));
        heard.append(&mut talk.heard_at);
        heard.truncate(RECORD_PAGE as usize);
        talk.heard_at = heard;
        TALKS.put(ctx, &thread.id, &talk);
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
            | Capability::Confined
            | Capability::Shell
            | Capability::Screen
            | Capability::Input
            | Capability::Command
    )
}

fn runs_commands(ctx: &QueryCtx, program: &str) -> Result<bool, Error> {
    let programs = vec![program.to_owned()];
    let permits = ctx.ask_role(halo_role::ask::Permits {
        programs,
        node: None,
    })?;
    let Some(permitted) = permits.into_iter().flatten().next() else {
        return Ok(false);
    };
    let read = permitted.read();
    let read = read.ok_or_else(|| ::program::unexpected_reply("halo", "Permits", &permitted))?;
    let mut powers = read.grants.grants.iter().chain(&read.optional);
    Ok(powers.any(starts_something))
}
