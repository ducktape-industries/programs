//! The words both trees read a screen by: a state, a place, a conversation, an agent's setup,
//! a context and its usage. Each takes what the reads hold and gives a sentence or a few words;
//! the screens decide where they go.
use access_contract::Writers;
use harness_contract::Awaited;
use harness_contract::{
    AgentSetup, Asking, Body, Configured, Flow, Frame, Partial, ServerTool, Spoken, Stop, Thinking,
    ThreadRow, Usage, Window,
};
use identity_contract::{Ownership, Party};
use view::prelude::*;

use crate::read::{Card, Detail, Roster, Transcript, Wait};
use crate::{Agents, State, agent_state, links, thread_state};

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

pub(crate) fn upper_first(words: &str) -> String {
    let mut chars = words.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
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

pub(crate) fn conversation_label(thread: &ThreadRow, roster: Option<&Roster>) -> String {
    match thread.place.is_empty() {
        true => format!("Conversation {}", thread.id),
        false => format!(
            "{} · {}",
            place_label(thread.agent, &thread.place, roster),
            thread.id
        ),
    }
}

fn conversation_place(thread: &ThreadRow, roster: &Roster) -> String {
    match thread.place.is_empty() {
        true => conversation_label(thread, Some(roster)),
        false => place_label(thread.agent, &thread.place, Some(roster)),
    }
}

pub(crate) fn place_label(agent: u64, place: &str, roster: Option<&Roster>) -> String {
    let Some(channel) = place.strip_prefix("chat/") else {
        return place.to_owned();
    };
    match chat_contract::dm_peers(channel) {
        Some((a, b)) => {
            let other = if a == agent { b } else { a };
            let name = roster.map_or_else(|| format!("account {other}"), |r| r.name(other));
            format!("DM · {name}")
        }
        None => roster
            .and_then(|roster| roster.rooms.borrow().get(channel).cloned())
            .map_or_else(|| "a chat room".to_owned(), |name| format!("#{name}")),
    }
}

pub(crate) fn agent_sentence(card: &Card, roster: &Roster) -> String {
    sentence(card, roster, false)
}

pub(crate) fn agent_sentence_topic(card: &Card, roster: &Roster) -> String {
    sentence(card, roster, true)
}

fn sentence(card: &Card, roster: &Roster, with_topic: bool) -> String {
    let configured = &card.setup.configured;
    let (doing, reason) = match (agent_state(card), configured.reached()) {
        (State::Unconfigured, _) => {
            return configured.problem(&card.setup.path).unwrap_or_default();
        }
        (State::NoNode, Some(model)) => {
            return format!("No node holds a ready {} account", model.provider);
        }
        (State::NoNode, None) => return "No node holds a ready account of its model".to_owned(),
        (State::Stuck, _) => match card.failing.first() {
            Some(failing) => (
                stuck_words(failing, roster),
                Some(failing.error.text.clone()),
            ),
            None => (doing_words(card, roster), None),
        },
        (State::Working | State::Idle, _) => (doing_words(card, roster), None),
    };
    let topic = spoken_of(card)
        .and_then(|said| said.topic.as_deref())
        .filter(|_| with_topic)
        .map(quoted);
    let parts = [Some(doing), topic, waits_words(card), reason];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" · ")
}

fn doing_words(card: &Card, roster: &Roster) -> String {
    if let Some(said) = busiest(card) {
        let thread = &said.thread;
        return format!(
            "in {} · {} since {}",
            conversation_place(thread, roster),
            asking_lower(thread.asking),
            design::clock(thread.last_time)
        );
    }
    match card.newest.as_ref() {
        Some(newest) => format!("last in {}", conversation_place(&newest.thread, roster)),
        None => "no conversation yet".to_owned(),
    }
}

fn stuck_words(failing: &crate::stats::Failing, roster: &Roster) -> String {
    match &failing.channel {
        Some(channel) => {
            let place = format!("chat/{channel}");
            let label = place_label(failing.agent, &place, Some(roster));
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

fn waits_words(card: &Card) -> Option<String> {
    let newest = card.waits.newest.as_ref()?;
    let what = wait_for_words(&newest.event);
    Some(match card.waits.count {
        1 => format!("waits for {what}"),
        more => format!("waits for {what} and {} more", more - 1),
    })
}

pub(crate) fn quoted(topic: &str) -> String {
    format!("“{topic}”")
}

pub(crate) fn last_moved(card: &Card) -> Option<u64> {
    card.last_time
}

pub(crate) fn ago(now: u64, then: u64) -> String {
    format!("{} ago", design::ago(now, then))
}

pub(crate) fn mentions(text: &str, roster: Option<&Roster>) -> String {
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
                let name = roster.map_or_else(|| format!("account {number}"), |r| r.name(number));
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

pub(crate) fn in_a_line(text: &str, roster: Option<&Roster>) -> String {
    let words = mentions(text, roster).replace("**", "").replace('`', "");
    let words = words.split_whitespace().filter(|word| {
        let shapes_only = word.chars().all(|c| matches!(c, '#' | '-' | '>' | '|'));
        !shapes_only
    });
    words.collect::<Vec<_>>().join(" ")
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
    pub chat: Option<String>,
    pub dm: Option<String>,
}

pub(crate) fn reach(view: &Agents, detail: &Detail, agent: u64) -> Reach {
    let place = detail
        .current
        .as_ref()
        .map(|thread| thread.place.as_str())
        .filter(|place| !place.is_empty());
    let link = |place: &str| links::place_link(&view.chain, place).map(|(_, link)| link);
    let dm = view.me.filter(|me| *me != agent).map(|me| {
        let channel = chat_contract::dm_channel_id(me, agent);
        harness_contract::Place::Channel { channel }.key()
    });
    Reach {
        chat: place.and_then(link),
        dm: dm.as_deref().and_then(link),
    }
}

pub(crate) fn about(setup: &AgentSetup, detail: &Detail, roster: &Roster) -> String {
    let mut about = format!(
        "account {} · managed by {}",
        setup.agent,
        roster.name(setup.manager)
    );
    if let Some((_, config)) = setup.configured.config() {
        about.push_str(&format!(" · {}", config.model));
    }
    about.push_str(&format!(
        " · {}",
        design::plural(detail.tools.len() as u64, "tool", "tools")
    ));
    if let Some(note) = roster.card(setup.agent).and_then(|card| card.note) {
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

pub(crate) fn model_more(setup: &AgentSetup, roster: &Roster) -> Option<String> {
    let reached = setup.configured.reached()?;
    let serving = roster
        .card(setup.agent)
        .and_then(|card| card.serving)
        .unwrap_or_default();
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
        [] => "none".to_owned(),
        tools => {
            let words: Vec<&str> = tools.iter().map(|tool| tool.word()).collect();
            words.join(", ")
        }
    }
}

pub(crate) fn listen_words(listen: &[String], roster: &Roster) -> String {
    let rooms: Vec<String> = listen
        .iter()
        .map(|id| {
            roster
                .rooms
                .borrow()
                .get(id)
                .map_or_else(|| id.clone(), |name| format!("#{name}"))
        })
        .collect();
    match rooms.is_empty() {
        true => "none: what reaches it".to_owned(),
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

fn first_words(prompt: &str) -> String {
    let line = prompt.lines().next().unwrap_or_default();
    let sentence = line.find(['.', '!', '?']).map_or(line, |end| &line[..=end]);
    sentence.to_owned()
}

pub(crate) fn no_sessions(closed: bool) -> &'static str {
    match closed {
        true => "No closed conversation yet.",
        false => "No open conversation: a mention or a direct message opens one.",
    }
}

pub(crate) fn answers(ownership: &Ownership, roster: &Roster) -> String {
    match ownership {
        Ownership::Owner => "Its manager only".into(),
        Ownership::Anyone => "Anyone".into(),
        Ownership::Listed(parties) => format!("Its manager, {}", named_parties(parties, roster)),
    }
}

pub(crate) fn named_parties(parties: &[Party], roster: &Roster) -> String {
    let names: Vec<String> = parties
        .iter()
        .map(|party| party_name(party, roster))
        .collect();
    names.join(", ")
}

fn party_name(party: &Party, roster: &Roster) -> String {
    match party {
        Party::Account(number) => roster.name(*number),
        Party::Program(program) => format!("the {program} program"),
    }
}

pub(crate) fn may_change(writers: &Writers, config: &str, roster: &Roster) -> String {
    let named = |owner: &Option<Party>| match owner {
        Some(owner) => party_name(owner, roster),
        None => "no account".into(),
    };
    match writers {
        Writers::Listed { at, owner, list } => {
            let who = match list {
                Ownership::Owner => format!("only {}", named(owner)),
                Ownership::Listed(parties) => {
                    format!("{}, {}", named(owner), named_parties(parties, roster))
                }
                Ownership::Anyone => "anyone".into(),
            };
            match at == config {
                true => format!("{who} may change it"),
                false => format!("{who} may change it, by the list on {at}"),
            }
        }
        Writers::Anyone => "anyone may change it".into(),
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
    view.roster.ready()?.card(agent)?.serving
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
        |stop| upper_first(stop_words(stop)),
    )
}

pub(crate) fn opened_words(shown: &Transcript, roster: Option<&Roster>) -> String {
    let agent = roster.map_or_else(
        || format!("account {}", shown.thread.agent),
        |roster| roster.name(shown.thread.agent),
    );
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

pub(crate) fn author(author: &harness_contract::Principal, roster: Option<&Roster>) -> String {
    match author {
        harness_contract::Principal::Account(number) => {
            roster.map_or_else(|| format!("account {number}"), |r| r.name(*number))
        }
        harness_contract::Principal::Root => "the chain".to_owned(),
    }
}

pub(crate) fn held_author(body: &Body, roster: Option<&Roster>) -> String {
    match body {
        #[allow(deprecated)]
        Body::Post { author: who, .. } | Body::Light { author: who, .. } => author(who, roster),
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

pub(crate) fn open_label(program: &str) -> String {
    match program == chat_contract::PROGRAM {
        true => "Open in chat".to_owned(),
        false => format!("Open in {program}"),
    }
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
    let name = shown.reach().map(|reached| reached.name);
    let open: Vec<&Wait> = waits
        .iter()
        .filter(|wait| match (&wait.on, row.asking) {
            (Awaited::Reply { thread }, Asking::Asked { .. }) => *thread == row.id,
            (Awaited::Window { name: asked }, Asking::Learning) => Some(asked.as_str()) == name,
            (Awaited::Summary, Asking::Compacting { .. }) => true,
            _ => false,
        })
        .collect();
    Some(match &open[..] {
        [] => (
            format!(
                "No model call is open for it · it last moved at block {}",
                design::grouped(row.last_height)
            ),
            true,
        ),
        [wait] => (format!("Waiting on {}", request_words(wait)), false),
        some => (
            format!("Waiting on one of {} model calls like it", some.len()),
            false,
        ),
    })
}

pub(crate) fn armed_words(shown: &Transcript) -> Option<String> {
    if shown.thread.closed || shown.armed.is_empty() {
        return None;
    }
    let each: Vec<String> = shown
        .armed
        .iter()
        .map(|row| {
            let what = wait_for_words(&row.event);
            format!("{what} (since block {})", design::grouped(row.made))
        })
        .collect();
    Some(format!("Waits for {}", each.join(" · ")))
}

fn wait_for_words(event: &harness_contract::WaitFor) -> String {
    match event {
        harness_contract::WaitFor::Height { height } => {
            format!("block {}", design::grouped(*height))
        }
        harness_contract::WaitFor::Pod { name } => format!("pod {name} to end"),
        harness_contract::WaitFor::Message { channel, .. } => {
            format!("a message in chat channel {channel}")
        }
        harness_contract::WaitFor::Change { repo, n } => format!("change {n} in {repo}"),
        harness_contract::WaitFor::Ref { repo, reference } => format!("{reference} in {repo}"),
        harness_contract::WaitFor::File { path } => format!("{path} in files"),
        harness_contract::WaitFor::Settled { repo, n, .. } => format!("change {n} in {repo}"),
        harness_contract::WaitFor::Status { repo, commit, .. } => {
            format!("a check on {commit} in {repo}")
        }
    }
}

pub(crate) fn compacts_words(threshold: Option<u64>) -> String {
    match threshold {
        Some(tokens) => format!("{} tokens", design::grouped(tokens)),
        None => "when the window fills".to_owned(),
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
