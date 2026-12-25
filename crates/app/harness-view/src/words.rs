//! The words both trees read a screen by: a state, a place, a conversation, an agent's setup,
//! a context and its usage. Each takes what the reads hold and gives a sentence or a few words;
//! the screens decide where they go.
use conversations_contract::view::called;
use harness_contract::{
    AgentSetup, Asking, Body, Configured, Flow, Frame, Partial, Place, ServerTool, Spoken, Stop,
    Thinking, ThreadRow, Usage, Window,
};
use identity_contract::Ownership;
use ownership_contract::{Party, Writers};
use policy_view::link;
use view::accounts::{Names, Principal};
use view::prelude::*;
use working_view::Waits;

use crate::places::Opening;
use crate::read::{Card, Changing, Detail, RoomNames, Transcript, Wait};
use crate::waits::newest_words;
use crate::{Agents, State, agent_state, thread_state};

/// What accounts and chat's rooms are called, as a screen draws them.
#[derive(Clone, Copy)]
pub(crate) struct Called<'a> {
    pub names: &'a Names,
    pub rooms: &'a RoomNames,
}

impl Called<'_> {
    pub fn name(self, account: u64) -> String {
        self.names.member(&Principal::Account(account))
    }

    pub fn room(self, channel: &str) -> Option<String> {
        self.rooms.get(channel).cloned()
    }
}

pub(crate) fn asking(asking: Asking) -> String {
    match asking {
        Asking::Idle => "Idle".into(),
        Asking::Learning => "Learning the model’s context window".into(),
        Asking::Compacting { through } => format!("Summarizing through frame {through}"),
        Asking::Asked { .. } => "Waiting for the model".into(),
        Asking::Running => "Running tool calls".into(),
    }
}

pub(crate) fn asking_lower(state: Asking) -> String {
    lower(&asking(state))
}

pub(crate) fn lower(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_lowercase().chain(chars).collect())
        .unwrap_or_default()
}

pub(crate) fn stop_words(stop: Stop) -> &'static str {
    match stop {
        Stop::EndTurn => "answered",
        Stop::ToolUse => "asked for tool calls",
        Stop::MaxTokens => "hit max tokens",
        Stop::StopSequence => "hit a stop sequence",
        Stop::Pause => "paused",
        Stop::Refusal => "refused",
    }
}

pub(crate) fn conversation_label(thread: &ThreadRow, called: Called) -> String {
    match Place::of_key(&thread.place) {
        None => format!("Conversation {}", thread.id),
        Some(place) => {
            let place = place_label(thread.agent, &place, called);
            format!("{} · {}", design::capital(&place), thread.id)
        }
    }
}

fn conversation_place(thread: &ThreadRow, called: Called) -> String {
    match Place::of_key(&thread.place) {
        None => conversation_label(thread, called),
        Some(place) => place_label(thread.agent, &place, called),
    }
}

pub(crate) fn place_label(agent: u64, place: &Place, names: Called) -> String {
    match place {
        Place::Channel { channel } | Place::Thread { channel, .. } => {
            room_label(agent, channel, names)
        }
        Place::Resource { .. } | Place::Part { .. } => called(&place.resource()),
    }
}

fn room_label(agent: u64, channel: &str, called: Called) -> String {
    match chat_contract::dm_peers(channel) {
        Some((a, b)) => {
            let other = if a == agent { b } else { a };
            let name = called.name(other);
            format!("DM · {name}")
        }
        None => called
            .room(channel)
            .map_or_else(|| "a chat room".to_owned(), |name| format!("#{name}")),
    }
}

pub(crate) fn agent_sentence(card: &Card, called: Called, waits: &Waits) -> String {
    sentence(card, called, waits, false)
}

pub(crate) fn agent_sentence_topic(card: &Card, called: Called, waits: &Waits) -> String {
    sentence(card, called, waits, true)
}

fn sentence(card: &Card, called: Called, waits: &Waits, with_topic: bool) -> String {
    let configured = &card.setup.configured;
    let (doing, reason) = match (agent_state(card), configured.reached()) {
        (State::Unconfigured, _) => {
            return configured.problem(&card.setup.path).unwrap_or_default();
        }
        (State::NoNode, Some(model)) => {
            return format!("No node holds a ready {} account", model.provider);
        }
        (State::NoNode, None) => return "No node holds a ready account of its model".to_owned(),
        (State::Stuck, _) => match card.failing.iter().find(|failing| !failing.goes_on) {
            Some(failing) => (
                stuck_words(failing, called),
                Some(failing.error.text.clone()),
            ),
            None => (doing_words(card, called), None),
        },
        (State::Working, _) => {
            let asks_again = card.failing.first();
            let doing = match (busiest(card), asks_again) {
                (None, Some(_)) => "asking its model again".to_owned(),
                _ => doing_words(card, called),
            };
            (doing, asks_again.map(|failing| failing.error.text.clone()))
        }
        (State::Idle, _) => (doing_words(card, called), None),
    };
    let topic = spoken_of(card)
        .and_then(|said| said.topic.as_deref())
        .filter(|_| with_topic)
        .map(quoted);
    let waiting = newest_words(card, called, waits);
    let parts = [Some(doing), topic, waiting, reason];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" · ")
}

fn doing_words(card: &Card, called: Called) -> String {
    if let Some(said) = busiest(card) {
        let thread = &said.thread;
        return format!(
            "in {} · {} since {}",
            conversation_place(thread, called),
            asking_lower(thread.asking),
            design::clock(thread.last_time)
        );
    }
    match card.newest.as_ref() {
        Some(newest) => format!("last in {}", conversation_place(&newest.thread, called)),
        None => "no conversation yet".to_owned(),
    }
}

fn stuck_words(failing: &crate::stats::Failing, called: Called) -> String {
    match failing.place() {
        Some(place) => {
            let label = place_label(failing.agent, &place, called);
            format!("stuck in {label}")
        }
        None => format!("stuck in conversation {}", failing.error.thread),
    }
}

fn busiest(card: &Card) -> Option<&Spoken> {
    let mut open = card.asking.iter().filter(|said| !said.thread.closed);
    open.find(|said| thread_state(&said.thread) == State::Working)
}

fn spoken_of(card: &Card) -> Option<&Spoken> {
    let Some(failing) = card.failing.first() else {
        return busiest(card).or(card.newest.as_ref());
    };
    let mut spoken = card.asking.iter().chain(card.newest.as_ref());
    spoken.find(|said| said.thread.id == failing.error.thread)
}

pub(crate) fn quoted(topic: &str) -> String {
    format!("“{topic}”")
}

/// What an agent's words take of one of its conversations, whose row moves at every frame it writes.
fn drawn_of(said: &Spoken) -> impl PartialEq + '_ {
    let Spoken { thread, topic } = said;
    let since = design::clock(thread.last_time);
    let doing = asking(thread.asking);
    (thread.id, &thread.place, thread.closed, doing, since, topic)
}

fn drawn(card: &Card, now: u64) -> impl PartialEq + '_ {
    let Card {
        name,
        setup,
        last_time,
        newest,
        asking,
        failing,
        serving,
        under_way,
        note,
    } = card;
    let moved = last_time.map(|then| design::ago(now, then));
    let spoken = (
        newest.as_ref().map(drawn_of),
        asking.iter().map(drawn_of).collect::<Vec<_>>(),
    );
    (
        name, note, setup, serving, moved, spoken, failing, under_way,
    )
}

/// Whether every screen draws an agent the same by either card.
pub(crate) fn draws_alike(held: &Card, card: &Card, now: u64) -> bool {
    drawn(held, now) == drawn(card, now)
}

pub(crate) fn last_moved(card: &Card) -> Option<u64> {
    card.last_time
}

/// When something was: its clock time on the reader's day, `yesterday` as it is given, else its day.
pub(crate) fn when(now: u64, then: u64, yesterday: &str) -> String {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    let day = design::day(then);
    match day {
        day if day == design::day(now) => design::clock(then),
        day if day == design::day(now.saturating_sub(DAY)) => yesterday.to_owned(),
        day => day,
    }
}

pub(crate) fn read_otherwise(now: u64, later: u64, then: u64) -> bool {
    design::ago(now, then) != design::ago(later, then)
}

pub(crate) fn mentions(text: &str, called: Called) -> String {
    let mut read = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<@") {
        read.push_str(&rest[..at]);
        let tail = &rest[at + 2..];
        let number = tail
            .find('>')
            .and_then(|end| Some((tail[..end].parse::<u64>().ok()?, end)));
        match number {
            Some((number, end)) => {
                let name = called.name(number);
                read.push('@');
                read.push_str(&name);
                rest = &tail[end + 1..];
            }
            None => {
                read.push_str("<@");
                rest = tail;
            }
        }
    }
    read.push_str(rest);
    read
}

pub(crate) fn context_words(context: harness_contract::Context, window: Option<u64>) -> String {
    match (context, window) {
        (harness_contract::Context::Measured(tokens), Some(window)) if window > 0 => format!(
            "{} / {} tokens · {}%",
            design::grouped(tokens),
            design::grouped(window),
            tokens.saturating_mul(100) / window
        ),
        (harness_contract::Context::Measured(tokens), _) => {
            format!("{} tokens", design::grouped(tokens))
        }
        (harness_contract::Context::Overflowed, _) => "over the model’s window".to_owned(),
    }
}

pub(crate) fn short(tokens: u64) -> String {
    match tokens {
        0..1_000 => tokens.to_string(),
        1_000..1_000_000 => format!("{}K", tokens / 1_000),
        _ => format!("{}M", tokens / 1_000_000),
    }
}

pub(crate) fn full(context: harness_contract::Context, window: Option<u64>) -> Option<u64> {
    let window = window.filter(|window| *window > 0)?;
    Some(match context {
        harness_contract::Context::Measured(tokens) => tokens.saturating_mul(100) / window,
        harness_contract::Context::Overflowed => 100,
    })
}

pub(crate) fn context_short(context: harness_contract::Context, window: Option<u64>) -> String {
    match (context, window.filter(|window| *window > 0)) {
        (harness_contract::Context::Measured(tokens), Some(window)) => format!(
            "{} of {} · {}%",
            short(tokens),
            short(window),
            tokens.saturating_mul(100) / window
        ),
        (harness_contract::Context::Measured(tokens), None) => format!("{} tokens", short(tokens)),
        (harness_contract::Context::Overflowed, _) => "over the model’s window".to_owned(),
    }
}

pub(crate) fn thinking_words(thinking: Option<Thinking>) -> &'static str {
    match thinking {
        None => "Model's default",
        Some(Thinking::Off) => "Off",
        Some(Thinking::Low) => "Low",
        Some(Thinking::Medium) => "Medium",
        Some(Thinking::High) => "High",
        Some(Thinking::Xhigh) => "Xhigh",
        Some(Thinking::Max) => "Max",
    }
}

pub(crate) fn thinking_short(thinking: Option<Thinking>) -> &'static str {
    match thinking {
        None => "Auto",
        Some(Thinking::Medium) => "Med",
        Some(Thinking::Xhigh) => "Xhi",
        thinking => thinking_words(thinking),
    }
}

pub(crate) fn window_words(window: Window) -> String {
    match window {
        Window::Unasked => "not asked yet".to_owned(),
        Window::Unreported => "not reported".to_owned(),
        Window::Tokens(tokens) => format!("{} tokens", design::grouped(tokens)),
    }
}

pub(crate) fn snapshot_words(snapshot: &harness_contract::BlobId) -> String {
    let short: String = snapshot
        .digest()
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    format!("snapshot {short}")
}

pub(crate) fn all_tokens(usage: &Usage) -> u64 {
    usage.input + usage.output + usage.cache_read + usage.cache_write
}

pub(crate) fn usage_words(usage: &Usage) -> String {
    let all = all_tokens(usage);
    format!(
        "input {} · output {} · cache read {} · cache write {} · all {}",
        design::grouped(usage.input),
        design::grouped(usage.output),
        design::grouped(usage.cache_read),
        design::grouped(usage.cache_write),
        design::grouped(all),
    )
}

pub(crate) struct Reach {
    pub place: Option<(String, String)>,
    pub dm: Option<(String, String)>,
}

pub(crate) fn reach(view: &Agents, detail: &Detail, agent: u64) -> Reach {
    let place = detail.opening.as_ref();
    let dm = view.me.filter(|me| *me != agent).and_then(|me| {
        let room = Opening::room(&chat_contract::dm_channel_id(me, agent), None);
        Some(("Send a DM".to_owned(), room.link(&view.chain)?))
    });
    Reach {
        place: place.and_then(|opening| opening.offered(&view.chain)),
        dm,
    }
}

pub(crate) fn about(
    setup: &AgentSetup,
    detail: &Detail,
    card: Option<&Card>,
    called: Called,
) -> String {
    let mut about = format!(
        "account {} · managed by {}",
        setup.agent,
        called.name(setup.manager)
    );
    if let Some((_, config)) = setup.configured.config() {
        about.push_str(&format!(" · {}", config.model));
    }
    about.push_str(&format!(
        " · {}",
        design::plural(detail.tools.len() as u64, "tool", "tools")
    ));
    if let Some(note) = card.and_then(|card| card.note) {
        about.push_str(&format!(" · {note}"));
    }
    about
}

pub(crate) const PROBLEM_CAPTION: &str = "Harness says so in a thread once for each message that reaches the agent, and asks no model until the file is fixed.";

pub(crate) const KEPT_OUTSIDE: &str = "Kept outside harness: its agent runs its own loop and records its conversations here, and harness asks no model for it";

pub(crate) fn runs_here(configured: &Configured) -> bool {
    !matches!(configured, Configured::External)
}

pub(crate) fn read_at(configured: &Configured) -> String {
    match configured {
        Configured::External => "recorded by its agent".to_owned(),
        Configured::Unreadable { .. } => "read at each model call".to_owned(),
        Configured::Malformed { snapshot, .. }
        | Configured::Provided { snapshot, .. }
        | Configured::Unprovided { snapshot, .. } => {
            format!("read at each model call · {}", snapshot_words(snapshot))
        }
    }
}

pub(crate) fn model_more(setup: &AgentSetup, serving: usize) -> Option<String> {
    let reached = setup.configured.reached()?;
    let ready = design::plural(serving as u64, "account", "accounts");
    Some(format!(" · {} · {ready} ready", reached.provider))
}

pub(crate) fn configured_words(configured: &Configured) -> String {
    match configured {
        Configured::Provided { .. } => "Ready".to_owned(),
        Configured::Unprovided { .. } => {
            "No provider: it names none, so harness asks no model; pick one in its front matter"
                .to_owned()
        }
        Configured::Malformed { malformed, .. } => format!("Malformed: {malformed}"),
        Configured::Unreadable { reason } => format!("Unreadable: {reason}"),
        Configured::External => KEPT_OUTSIDE.to_owned(),
    }
}

pub(crate) fn server_tools_words(tools: &[ServerTool]) -> String {
    match tools {
        [] => "None".to_owned(),
        tools => {
            let words: Vec<&str> = tools.iter().map(|tool| tool.word()).collect();
            words.join(", ")
        }
    }
}

pub(crate) fn listen_words(listen: &[String], called: Called) -> String {
    let rooms: Vec<String> = listen
        .iter()
        .map(|id| {
            called
                .room(id)
                .map_or_else(|| id.clone(), |name| format!("#{name}"))
        })
        .collect();
    match rooms.is_empty() {
        true => "None, only what is said to it".to_owned(),
        false => rooms.join(", "),
    }
}

pub(crate) fn tools_words(detail: &Detail, name: &str) -> String {
    let writes = detail.tools.iter().filter(|tool| tool.writes).count();
    format!("{} · {writes} write as {name}", detail.tools.len())
}

pub(crate) fn file_link(chain: &str, path: &str) -> Option<String> {
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::mint(chain, files_contract::PROGRAM, &segments)
}

pub(crate) fn prompt_words(configured: &Configured) -> String {
    match prompt(configured) {
        Ok("") => "No system prompt: harness sends its ducktape resource manual alone.".to_owned(),
        Ok(prompt) => format!(
            "{} · “{}”",
            design::plural(prompt.lines().count() as u64, "line", "lines"),
            first_words(prompt)
        ),
        Err(unread) => unread.to_owned(),
    }
}

pub(crate) fn prompt(configured: &Configured) -> Result<&str, &'static str> {
    match configured {
        Configured::Provided { config, .. } | Configured::Unprovided { config, .. } => {
            Ok(&config.system)
        }
        Configured::Unreadable { .. } | Configured::Malformed { .. } => {
            Err("No system prompt is read until the file is fixed.")
        }
        Configured::External => Err("Its loop runs outside harness, with a prompt of its own."),
    }
}

pub(crate) fn first_words(text: &str) -> String {
    let line = text.lines().next().unwrap_or_default();
    let mut ends = line.match_indices(['.', '!', '?']).map(|(end, _)| end + 1);
    let end = ends.find(|end| line[*end..].starts_with(char::is_whitespace));
    line[..end.unwrap_or(line.len())].to_owned()
}

pub(crate) fn no_sessions(closed: bool) -> &'static str {
    match closed {
        true => "No closed conversation yet.",
        false => "No open conversation: a mention or a direct message opens one.",
    }
}

pub(crate) fn answers(ownership: &Ownership, called: Called) -> String {
    match ownership {
        Ownership::Owner => "Its manager only".into(),
        Ownership::Anyone => "Anyone".into(),
        Ownership::Listed(parties) => format!("Its manager, {}", named_parties(parties, called)),
    }
}

pub(crate) fn named_parties(parties: &[identity_contract::Party], called: Called) -> String {
    let names: Vec<String> = parties
        .iter()
        .map(|party| party_name(&link::party(party), called))
        .collect();
    names.join(", ")
}

fn party_name(party: &Party, called: Called) -> String {
    match party {
        Party::Account(number) => called.name(*number),
        Party::Program(program) => format!("the {program} program"),
        Party::Group(_) | Party::Vote => party.to_string(),
    }
}

pub(crate) fn may_change(changing: &Changing, config: &str, called: Called) -> String {
    match changing {
        Changing::Guarded { at, owner, write } => {
            let owner = party_name(owner, called);
            let who = match write {
                Writers::Owner => format!("only {owner}"),
                Writers::Listed(parties) => {
                    let named = parties.iter().map(|party| party_name(party, called));
                    let all: Vec<String> = [owner].into_iter().chain(named).collect();
                    all.join(", ")
                }
                Writers::Anyone => "anyone".into(),
            };
            match at == config {
                true => format!("{who} may change it"),
                false => format!("{who} may change it, by the list on {at}"),
            }
        }
        Changing::Anyone => "anyone may change it".into(),
    }
}

pub(crate) fn removes(name: &str) -> String {
    format!(
        "Take {name} back from harness? Its script is cleared, so harness stops answering for it. Its conversations and its configuration file stay."
    )
}

pub(crate) fn renames(name: &str) -> String {
    format!("Rename {name}")
}

pub(crate) fn revokes(name: &str) -> String {
    format!(
        "Revoke {name}? It stops acting for good, and no one can resume it. Its conversations and its configuration file stay."
    )
}

pub(crate) fn thread_words(thread: &harness_contract::ThreadRow) -> Option<String> {
    match (thread.closed, thread_state(thread)) {
        (true, _) => Some(format!(
            "closed at block {}",
            design::grouped(thread.last_height)
        )),
        (false, State::Working) => Some(match thread.held {
            0 => asking_lower(thread.asking),
            held => format!("{} · {held} waiting", asking_lower(thread.asking)),
        }),
        (false, _) => None,
    }
}

pub(crate) struct Status {
    pub state: Option<State>,
    pub words: String,
    pub caption: String,
}

pub(crate) fn conversation_state(shown: &Transcript, serving: Option<usize>) -> State {
    let asks_a_model = shown
        .setup
        .as_ref()
        .is_none_or(|setup| runs_here(&setup.configured));
    let routed = shown.reach().is_some();
    match (asks_a_model, routed, serving) {
        (true, false, _) => State::Unconfigured,
        (true, true, Some(0)) => State::NoNode,
        _ => thread_state(&shown.thread),
    }
}

pub(crate) fn serving_of(view: &Agents, agent: u64) -> Option<usize> {
    let roll = view.roll();
    let card = roll.roster.ready()?.card(agent)?;
    card.serving
}

pub(crate) fn status(shown: &Transcript, serving: Option<usize>) -> Status {
    let row = &shown.thread;
    let frames = design::plural(row.frames, "frame", "frames");
    let turns_since_a_post = shown
        .frames
        .iter()
        .rev()
        .take_while(|frame| {
            !matches!(
                frame.body,
                Body::Post { .. } | Body::Heard { .. } | Body::Harness { .. }
            )
        })
        .filter(|frame| matches!(frame.body, Body::Turn { .. }))
        .count() as u64;
    let turns = match shown.reaches_the_tail() {
        true => turns_since_a_post,
        false => 0,
    };
    if row.closed {
        return Status {
            state: None,
            words: "Closed".to_owned(),
            caption: format!(
                "{frames} · closed at block {}",
                design::grouped(row.last_height)
            ),
        };
    }
    let state = conversation_state(shown, serving);
    let (words, caption) = match thread_state(row) {
        State::Working => (
            match row.held {
                0 => asking(row.asking),
                held => format!(
                    "{} · {} waiting",
                    asking(row.asking),
                    design::plural(held, "message", "messages")
                ),
            },
            match turns {
                0 => frames,
                turns => format!(
                    "{frames} · {} since the last message from a person",
                    design::plural(turns, "turn", "turns")
                ),
            },
        ),
        _ => (
            idle_words(shown),
            format!(
                "{frames} · last at {}, {}",
                design::clock(row.last_time),
                design::day(row.last_time)
            ),
        ),
    };
    Status {
        state: Some(state),
        words,
        caption,
    }
}

fn idle_words(shown: &Transcript) -> String {
    shown.thread.last_stop.map_or_else(
        || "Nothing asked yet".to_owned(),
        |stop| design::capital(stop_words(stop)),
    )
}

pub(crate) fn opened_words(shown: &Transcript, called: Called) -> String {
    let agent = called.name(shown.thread.agent);
    let day = shown
        .first
        .map(|time| format!(" {}", design::day(time)))
        .unwrap_or_default();
    let asks = match shown.reach() {
        Some(reached) => reached.name.to_owned(),
        None => "asks no model until its configuration is fixed".to_owned(),
    };
    format!(
        "{agent} · opened{day} at block {} · {asks}",
        design::grouped(shown.thread.opened)
    )
}

pub(crate) fn author(author: &harness_contract::Principal, called: Called) -> String {
    match author {
        harness_contract::Principal::Account(number) => called.name(*number),
        harness_contract::Principal::Root => "the chain".to_owned(),
    }
}

pub(crate) fn held_rest(shown: &Transcript) -> Option<String> {
    let rest = shown.thread.held.saturating_sub(shown.held.len() as u64);
    (rest > 0).then(|| format!("and {rest} more"))
}

pub(crate) fn held_author(body: &Body, called: Called) -> String {
    match body {
        #[allow(deprecated)]
        Body::Post { author: who, .. } | Body::Light { author: who, .. } => author(who, called),
        Body::Notice { .. } => "Notice".to_owned(),
        _ => "harness".to_owned(),
    }
}

pub(crate) fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}

pub(crate) fn frame_meta(frame: &Frame) -> String {
    let mut meta = format!(
        "#{} · block {} · timestamp {}",
        frame.seq,
        design::grouped(frame.height),
        frame.time
    );
    if let Body::Turn { config, .. } = &frame.body {
        meta.push_str(&format!(" · {}", snapshot_words(config)));
    }
    meta
}

pub(crate) fn flow_words(partial: &Partial) -> (String, Option<String>) {
    let events = design::plural(partial.next_seq, "event", "events");
    match &partial.flow {
        Flow::Open => ("is answering".to_owned(), Some(format!("{events} so far"))),
        Flow::Ended => ("finished answering".to_owned(), Some(events)),
        Flow::Overflowed => ("ran out of context as it answered".to_owned(), None),
        Flow::Broken { reason } => (format!("the reply broke: {reason}"), None),
        Flow::Failed { text } | Flow::Pictures { text } => (text.clone(), None),
    }
}

pub(crate) fn flow_failed(partial: &Partial) -> bool {
    matches!(
        partial.flow,
        Flow::Broken { .. } | Flow::Failed { .. } | Flow::Pictures { .. } | Flow::Overflowed
    )
}

pub(crate) fn size_words(text: &str) -> String {
    format!(
        "{} · {}",
        design::plural(text.len() as u64, "byte", "bytes"),
        design::plural(text.lines().count() as u64, "line", "lines")
    )
}

pub(crate) fn serving_words(serving: usize, theme: &Theme) -> (String, Hsla) {
    match serving {
        0 => ("no account is ready".to_owned(), theme.danger),
        serving => (
            format!(
                "{} ready",
                design::plural(serving as u64, "account", "accounts")
            ),
            theme.success,
        ),
    }
}

pub(crate) fn closes(shown: &Transcript) -> String {
    let current = shown
        .setup
        .as_ref()
        .is_some_and(|setup| setup.current == Some(shown.thread.id));
    let mut cost = match current {
        true => "Close this conversation? It is the agent's current one, so the next message to the agent opens a new conversation with fresh context.",
        false => "Close this conversation? It is not the agent's current one, so nothing more reaches it.",
    }
    .to_owned();
    if shown.thread.held > 0 {
        cost.push_str(&format!(
            " The {} waiting here do not carry over.",
            design::plural(shown.thread.held, "message", "messages")
        ));
    }
    cost
}

pub(crate) fn network(chain: &str) -> &str {
    chain.split_once('#').map_or(chain, |(label, _)| label)
}

pub(crate) fn no_node_words(serving: usize) -> Option<&'static str> {
    (serving == 0).then_some(
        "The model is not asked; the agent stays silent in chat. A node's owner says in model which of the service's accounts the node holds.",
    )
}

fn request_words(wait: &Wait) -> String {
    let place = match &wait.node {
        Some(node) => {
            let node: String = node.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("at node {node}")
        }
        None => "in the queue, taken by no node yet".to_owned(),
    };
    format!(
        "model call {} since block {} {place}",
        wait.id,
        design::grouped(wait.made)
    )
}

pub(crate) fn waiting_words(shown: &Transcript) -> Option<(String, bool)> {
    let row = &shown.thread;
    let waiting = matches!(
        row.asking,
        Asking::Asked { .. } | Asking::Learning | Asking::Compacting { .. }
    );
    if row.closed || !waiting {
        return None;
    }
    let waits = shown.waits.as_ref()?;
    Some(match waits.first() {
        Some(wait) => (format!("Waiting on {}", request_words(wait)), false),
        None => (
            format!(
                "No model call is open for it · it last moved at block {}",
                design::grouped(row.last_height)
            ),
            true,
        ),
    })
}

pub(crate) fn compacts_words(threshold: Option<u64>) -> String {
    match threshold {
        Some(tokens) => format!("{} tokens", design::grouped(tokens)),
        None => "When the window fills".to_owned(),
    }
}

pub(crate) fn threshold_source(threshold: Option<u64>) -> Option<String> {
    threshold.map(|_| "the agent's configuration".to_owned())
}

pub(crate) fn compacts_line(threshold: Option<u64>) -> String {
    match threshold_source(threshold) {
        Some(source) => format!("{} · {source}", compacts_words(threshold)),
        None => compacts_words(threshold),
    }
}

pub(crate) fn failing_words(failing: &harness_contract::FinalError) -> String {
    match failing.count {
        1 => format!(
            "Its last model ask got no answer at block {}: {}",
            failing.height, failing.text
        ),
        count => format!(
            "Its last {count} model asks got no answer since block {}, the newest at block {}: {}",
            failing.since, failing.height, failing.text
        ),
    }
}

pub(crate) fn called_lately(calls: u64, days: u64) -> String {
    let calls = match calls {
        1 => "1 call".to_owned(),
        calls => format!("{} calls", design::grouped(calls)),
    };
    format!("{calls} in the last {days} days")
}
