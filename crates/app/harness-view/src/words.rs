//! The words both trees read a screen by: a state, a place, a conversation, an agent's setup,
//! a context and its usage. Each takes what the reads hold and gives a sentence or a few words;
//! the screens decide where they go.
use harness_contract::{
    AgentSetup, Asking, Body, Configured, Flow, Frame, Partial, Place, ServerTool, Serving, Spoken,
    Stop, Thinking, ThreadRow, ToolKind, ToolOf, Usage, Window, moved_at,
};
use identity_contract::Ownership;
use ownership_contract::{Party, Writers};
use policy_view::link;
use resource_trait::called;
use view::accounts::{Names, Principal};
use view::prelude::*;
use working_view::{Doing, Waits};

use crate::places::Opening;
use crate::read::{Card, Changing, Detail, RoomNames, Transcript, Unserved, Wait, Working};
use crate::waits::newest_words;
use crate::{Agents, State, agent_state};

/// What accounts and chat's rooms are called, as a screen draws them.
#[derive(Clone, Copy)]
pub(crate) struct Called<'a> {
    pub names: &'a Names,
    pub rooms: &'a RoomNames,
}

/// What an account is called and no more, where how it stands is told beside it or its name is what
/// is written; [`Called::name`] says "Scout (suspended)".
pub(crate) fn name_alone(names: &Names, account: u64) -> String {
    let account = Principal::Account(account);
    let name = names.name(&account).filter(|name| !name.is_empty());
    name.map_or_else(|| names.member(&account), str::to_owned)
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
        Asking::Idle => say!(idle).into(),
        Asking::Learning => say!(learning_models_context_window).into(),
        Asking::Compacting { through } => say!(summarizing_through_frame_through, through),
        Asking::Asked { .. } => say!(waiting_for_model).into(),
        Asking::Running => say!(running_tool_calls).into(),
    }
}

pub(crate) fn stop_words(stop: Stop) -> &'static str {
    match stop {
        Stop::EndTurn => say!(answered_in_text),
        Stop::ToolUse => say!(asked_for_tool_calls),
        Stop::MaxTokens => say!(hit_max_tokens),
        Stop::StopSequence => say!(hit_stop_sequence),
        Stop::Pause => say!(paused),
        Stop::Refusal => say!(refused_in_text),
    }
}

pub(crate) fn conversation_label(thread: &ThreadRow, called: Called) -> String {
    match Place::of_key(&thread.place) {
        None => say!(conversation_id, id = thread.id),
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
    match rooms_trait::direct::peers(channel) {
        Some((a, b)) => {
            let other = if a == agent { b } else { a };
            let name = called.name(other);
            say!(dm_name, name)
        }
        None => called
            .room(channel)
            .map_or_else(|| say!(chat_room).to_owned(), |name| format!("#{name}")),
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
    let (doing, reason) = match agent_state(card) {
        State::Unconfigured => {
            return configured.problem(&card.setup.path).unwrap_or_default();
        }
        State::Unserved => {
            let unserved = card.unserved();
            return unserved.map(unserved_in_short).unwrap_or_default();
        }
        State::Stuck => match card.failing.iter().find(|failing| !failing.goes_on) {
            Some(failing) => (
                stuck_words(failing, called),
                Some(failing.error.text.clone()),
            ),
            None => (doing_words(card, called), None),
        },
        State::Working => {
            let asks_again = card.failing.first();
            let doing = match (card.at_work.first(), asks_again) {
                (None, Some(_)) => say!(asking_its_model_again_in_text).to_owned(),
                _ => doing_words(card, called),
            };
            (doing, asks_again.map(|failing| failing.error.text.clone()))
        }
        State::Idle | State::Suspended | State::Revoked => (doing_words(card, called), None),
    };
    let topic = topic_of(card).filter(|_| with_topic).map(quoted);
    let waiting = newest_words(card, called, waits);
    let parts = [Some(doing), topic, waiting, reason];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    parts.join(" · ")
}

fn doing_words(card: &Card, called: Called) -> String {
    if let Some(said) = card.asking.first() {
        let thread = &said.thread;
        return say!(
            in_called_asking_since_last_time,
            called = conversation_place(thread, called),
            asking = asking(thread.asking),
            last_time = design::clock(thread.last_time)
        );
    }
    if let Some(Working { now, does }) = card.at_work.first() {
        let place = match &now.place {
            Some(place) => place_label(now.agent, place, called),
            None => say!(conversation_conversation, conversation = now.conversation),
        };
        let does = does.as_ref().map(|does| format!(" · {}", does.act()));
        return say!(in_place_does, place, does = does.unwrap_or_default());
    }
    match card.newest.as_ref() {
        Some(newest) => say!(
            last_in_called,
            called = conversation_place(&newest.thread, called)
        ),
        None => say!(no_conversation_yet).to_owned(),
    }
}

fn stuck_words(failing: &crate::stats::Failing, called: Called) -> String {
    match failing.place() {
        Some(place) => {
            let label = place_label(failing.agent, &place, called);
            say!(stuck_in_label, label)
        }
        None => say!(stuck_in_conversation_thread, thread = failing.error.thread),
    }
}

fn topic_of(card: &Card) -> Option<&str> {
    let mut spoken = card.asking.iter().chain(card.newest.as_ref());
    if let Some(failing) = card.failing.first() {
        let failed = spoken.find(|said| said.thread.id == failing.error.thread);
        return failed?.topic.as_deref();
    }
    match (card.asking.first(), card.at_work.first()) {
        (None, Some(one)) => one.now.topic.as_deref(),
        _ => spoken.next()?.topic.as_deref(),
    }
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

fn drawn_at_work(one: &Working) -> impl PartialEq + '_ {
    let Working { now, does } = one;
    (now.conversation, &now.place, &now.topic, does)
}

fn drawn(card: &Card) -> impl PartialEq + '_ {
    let Card {
        name,
        setup,
        last_time,
        newest,
        asking,
        at_work,
        failing,
        serving,
        serving_in,
        under_way,
    } = card;
    let spoken = (
        newest.as_ref().map(drawn_of),
        asking.iter().map(drawn_of).collect::<Vec<_>>(),
        at_work.iter().map(drawn_at_work).collect::<Vec<_>>(),
    );
    let served = (serving, serving_in);
    (name, setup, served, last_time, spoken, failing, under_way)
}

/// Whether every screen draws an agent the same by either card.
pub(crate) fn draws_alike(held: &Card, card: &Card) -> bool {
    drawn(held) == drawn(card)
}

pub(crate) fn last_moved(card: &Card) -> Option<u64> {
    card.last_time
}

pub(crate) fn lasted(millis: u64) -> String {
    let minutes = millis / 60_000;
    match (minutes / 60, minutes % 60) {
        (0, 0) => say!(millis_s, millis = millis / 1_000),
        (0, minutes) => say!(minutes_min, minutes),
        (hours, 0) => say!(hours_h, hours),
        (hours, minutes) => say!(hours_h_minutes_min, hours, minutes),
    }
}

pub(crate) fn steps(count: u64) -> String {
    say!(steps, count)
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

pub(crate) fn age(now: u64, then: u64) -> String {
    say!(then_ago, then = design::ago(now, then))
}

pub(crate) fn last_active(now: u64, then: u64) -> String {
    say!(last_active_when, when = age(now, then))
}

pub(crate) fn since_it_moved(is_closed: bool, last: String) -> String {
    match is_closed {
        true => say!(last_active_when, when = last),
        false => say!(since_last, last),
    }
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
        (harness_contract::Context::Measured(tokens), Some(window)) if window > 0 => say!(
            tokens_window_tokens_saturating_mul,
            tokens,
            window,
            saturating_mul = tokens.saturating_mul(100) / window
        ),
        (harness_contract::Context::Measured(tokens), _) => {
            say!(tokens_tokens, tokens)
        }
        (harness_contract::Context::Overflowed, _) => say!(over_models_window).to_owned(),
    }
}

pub(crate) fn thinking_words(thinking: Option<Thinking>) -> &'static str {
    match thinking {
        None => say!(models_default),
        Some(Thinking::Off) => say!(off),
        Some(Thinking::Low) => say!(low),
        Some(Thinking::Medium) => say!(medium),
        Some(Thinking::High) => say!(high),
        Some(Thinking::Xhigh) => say!(xhigh),
        Some(Thinking::Max) => say!(max),
    }
}

pub(crate) fn thinking_short(thinking: Option<Thinking>) -> &'static str {
    match thinking {
        None => say!(auto),
        Some(Thinking::Medium) => say!(med),
        Some(Thinking::Xhigh) => say!(xhi),
        thinking => thinking_words(thinking),
    }
}

pub(crate) fn window_words(window: Window) -> String {
    match window {
        Window::Unasked => say!(not_asked_yet).to_owned(),
        Window::Unreported => say!(not_reported).to_owned(),
        Window::Tokens(tokens) => say!(tokens_tokens, tokens),
    }
}

pub(crate) fn snapshot_words(snapshot: &harness_contract::BlobId) -> String {
    let short: String = snapshot
        .digest()
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    say!(snapshot_short, short)
}

pub(crate) fn all_tokens(usage: &Usage) -> u64 {
    usage.input + usage.output + usage.cache_read + usage.cache_write
}

pub(crate) fn usage_words(usage: &Usage) -> String {
    let all = all_tokens(usage);
    say!(
        input_input_output_output_cache,
        input = usage.input,
        output = usage.output,
        cache_read = usage.cache_read,
        cache_write = usage.cache_write,
        all
    )
}

pub(crate) struct Reach {
    pub place: Option<(String, String)>,
    pub dm: Option<(String, String)>,
}

pub(crate) fn reach(view: &Agents, detail: &Detail, agent: u64) -> Reach {
    let place = detail.opening.as_ref();
    let dm = view.me.filter(|me| *me != agent).and_then(|me| {
        let room = Opening::room(&rooms_trait::direct::between(me, agent), None);
        Some((say!(send_dm).to_owned(), room.link(&view.chain)?))
    });
    Reach {
        place: place.and_then(|opening| opening.offered(&view.chain)),
        dm,
    }
}

pub(crate) fn about(setup: &AgentSetup, detail: &Detail, called: Called) -> String {
    let mut about = say!(
        account_agent_managed_by_manager,
        agent = setup.agent,
        manager = called.name(setup.manager)
    );
    if let Some((_, config)) = setup.configured.config() {
        about.push_str(&format!(" · {}", config.model));
    }
    about.push_str(&format!(
        " · {}",
        say!(count_of_tools, tools = detail.tools.len())
    ));
    about
}

pub(crate) fn runs_here(configured: &Configured) -> bool {
    !matches!(configured, Configured::External)
}

pub(crate) fn names_no_provider(configured: &Configured) -> bool {
    runs_here(configured) && configured.reached().is_none()
}

pub(crate) fn asks_a_model(setup: &AgentSetup) -> bool {
    setup.standing != identity_contract::Standing::Revoked && runs_here(&setup.configured)
}

pub(crate) fn problem_of(setup: &AgentSetup) -> Option<String> {
    let problem = setup.configured.problem(&setup.path);
    problem.filter(|_| asks_a_model(setup))
}

pub(crate) fn read_at(configured: &Configured) -> String {
    match configured {
        Configured::External => say!(recorded_by_its_agent).to_owned(),
        Configured::Unreadable { .. } => say!(read_at_each_model_call_in_text).to_owned(),
        Configured::Malformed { snapshot, .. }
        | Configured::Provided { snapshot, .. }
        | Configured::Unprovided { snapshot, .. } => {
            say!(
                read_at_each_model_call_snapshot,
                snapshot = snapshot_words(snapshot)
            )
        }
    }
}

pub(crate) fn model_served(setup: &AgentSetup, serving: Option<Serving>) -> Option<String> {
    let named = setup.configured.reached()?.provider;
    let by_accounts = serving.and_then(|serving| Some((serving.accounts_of?, serving.ready)));
    Some(match by_accounts {
        None => named.to_owned(),
        Some((provider, _)) if !asks_a_model(setup) => provider,
        Some((provider, ready)) => {
            let ready = say!(count_of_accounts, count = ready);
            say!(provider_ready_ready, provider, ready)
        }
    })
}

pub(crate) fn configured_words(setup: &AgentSetup) -> String {
    match &setup.configured {
        Configured::Provided { .. } => say!(ready).to_owned(),
        Configured::Unprovided { .. } if !asks_a_model(setup) => say!(no_provider).to_owned(),
        Configured::Unprovided { .. } => say!(no_provider_it_names_none).to_owned(),
        Configured::Malformed { malformed, .. } => say!(malformed_malformed, malformed),
        Configured::Unreadable { reason } => say!(unreadable_reason, reason),
        Configured::External => say!(it_runs_outside_and_records).to_owned(),
    }
}

pub(crate) fn server_tools_words(tools: &[ServerTool]) -> String {
    match tools {
        [] => say!(none).to_owned(),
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
        true => say!(none_only_what_is_said).to_owned(),
        false => rooms.join(", "),
    }
}

pub(crate) fn tools_words(detail: &Detail, name: &str) -> String {
    let writes = |tool: &&ToolOf| tool.kind == Some(ToolKind::Writes);
    let writes = detail.tools.iter().filter(writes).count();
    say!(
        tools_writes_write_as_name,
        tools = detail.tools.len(),
        writes,
        name
    )
}

pub(crate) fn tool_does(tool: &ToolOf, name: &str) -> Option<String> {
    match tool.kind {
        Some(ToolKind::Writes) => Some(say!(writes_as_name, name)),
        Some(ToolKind::Runs) => Some(say!(runs_on_computer).to_owned()),
        Some(ToolKind::Looks | ToolKind::Other(_)) | None => None,
    }
}

/// The link to a path in `files`, the program that keeps this network's files.
pub(crate) fn file_link(chain: &str, files: Option<&str>, path: &str) -> Option<String> {
    let segments: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    ducklink::mint(chain, files?, &segments)
}

/// The screen where the network's accounts of its providers are added and mended.
pub(crate) fn models_link(view: &Agents) -> Option<String> {
    ducklink::mint(&view.chain, view.models.program()?, &[])
}

pub(crate) fn prompt_words(configured: &Configured) -> String {
    match prompt(configured) {
        Ok("") => say!(no_system_prompt_only_the).to_owned(),
        Ok(prompt) => format!(
            "{} · “{}”",
            say!(lines, prompt = prompt.lines().count()),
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
            Err(say!(no_system_prompt_is_read))
        }
        Configured::External => Err(say!(it_runs_outside_this_network)),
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
        true => say!(no_closed_conversation_yet),
        false => say!(no_open_conversation_mention_or),
    }
}

pub(crate) fn answers(ownership: &Ownership, called: Called) -> String {
    match ownership {
        Ownership::Owner => say!(its_manager_only).into(),
        Ownership::Anyone => say!(anyone).into(),
        Ownership::Listed(parties) => {
            say!(its_manager_called, called = named_parties(parties, called))
        }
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
        Party::Program(_) => {
            let program = policy_view::party(party, called.names);
            say!(program_program, program)
        }
        Party::Group(_) | Party::Vote => policy_view::party(party, called.names),
    }
}

fn anyone_may_change(is_its_own: bool, at: &str) -> String {
    match is_its_own {
        true => say!(anyone_may_change_it).to_owned(),
        false => say!(anyone_may_change_it_by, at),
    }
}

pub(crate) fn may_change(changing: &Changing, config: &str, called: Called) -> String {
    match changing {
        Changing::Guarded { at, owner, write } => {
            let owner = party_name(owner, called);
            let who = match write {
                Writers::Owner => say!(only_owner, owner),
                Writers::Listed(parties) => {
                    let named = parties.iter().map(|party| party_name(party, called));
                    let all: Vec<String> = [owner].into_iter().chain(named).collect();
                    all.join(", ")
                }
                Writers::Anyone => return anyone_may_change(at == config, at),
            };
            match at == config {
                true => say!(who_may_change_this, who),
                false => say!(who_may_change_it_by, who, at),
            }
        }
        Changing::Anyone => say!(anyone_may_change_it).into(),
    }
}

pub(crate) fn renames(name: &str) -> String {
    say!(rename_name, name)
}

pub(crate) struct Status {
    pub state: Option<State>,
    pub words: String,
    pub caption: String,
}

fn conversation_state(shown: &Transcript, is_unserved: bool, works: bool) -> State {
    let asks_a_model = shown.setup.as_ref().is_none_or(asks_a_model);
    let routed = shown.reach().is_some();
    match (asks_a_model, routed, is_unserved) {
        (true, false, _) => State::Unconfigured,
        (true, true, true) => State::Unserved,
        _ if works => State::Working,
        _ => State::Idle,
    }
}

pub(crate) fn serving_of(view: &Agents, agent: u64) -> Option<Serving> {
    let roll = view.roll();
    let card = roll.roster.ready()?.card(agent)?;
    card.serving.clone()
}

pub(crate) fn unserved(view: &Agents, agent: u64) -> Option<Unserved> {
    let roll = view.roll();
    roll.roster.ready()?.card(agent)?.unserved()
}

pub(crate) fn unserved_in(view: &Agents, agent: u64, conversation: u64) -> Option<Unserved> {
    let roll = view.roll();
    let card = roll.roster.ready()?.card(agent)?;
    card.unserved_in(conversation)
}

fn at_work_words(row: &ThreadRow, does: &Doing) -> String {
    match row.asking {
        Asking::Idle => design::capital(&does.act()),
        doing => asking(doing),
    }
}

pub(crate) fn status(shown: &Transcript, is_unserved: bool, does: Option<&Doing>) -> Status {
    let row = &shown.thread;
    let frames = say!(frames, frames = row.frames);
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
    let last_moved = |frames: String| match moved_at(row.last_time) {
        None => frames,
        Some(last) => say!(
            frames_last_at_day,
            frames,
            last = design::clock(last),
            day = design::day(last)
        ),
    };
    if row.closed {
        return Status {
            state: None,
            words: say!(closed).to_owned(),
            caption: last_moved(frames),
        };
    }
    let state = conversation_state(shown, is_unserved, does.is_some());
    let (words, caption) = match does {
        Some(does) => (
            match row.held {
                0 => at_work_words(row, does),
                held => say!(does_messages_waiting, does = at_work_words(row, does), held),
            },
            match turns {
                0 => frames,
                turns => say!(frames_turns_since_last_message, frames, turns),
            },
        ),
        None => (idle_words(shown), last_moved(frames)),
    };
    Status {
        state: Some(state),
        words,
        caption,
    }
}

fn idle_words(shown: &Transcript) -> String {
    let was_answered = shown.tally.usage != Usage::default();
    match (shown.thread.last_stop, was_answered) {
        (Some(stop), _) => design::capital(stop_words(stop)),
        (None, true) => say!(at_rest).to_owned(),
        (None, false) => say!(nothing_asked_yet).to_owned(),
    }
}

pub(crate) fn opened_words(shown: &Transcript, called: Called) -> String {
    let agent = called.name(shown.thread.agent);
    let asks = match shown.reach() {
        Some(reached) => reached.name.to_owned(),
        None => say!(asks_no_model_until_its).to_owned(),
    };
    match shown.first {
        Some(time) => say!(
            agent_opened_day_at_block,
            agent,
            day = design::day(time),
            asks
        ),
        None => say!(
            agent_opened_at_block,
            agent,
            opened = shown.thread.opened,
            asks
        ),
    }
}

pub(crate) fn held_rest(shown: &Transcript) -> Option<String> {
    let rest = shown.thread.held.saturating_sub(shown.held.len() as u64);
    (rest > 0).then(|| say!(and_rest_more, rest))
}

pub(crate) fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_owned()
}

pub(crate) fn frame_meta(frame: &Frame) -> String {
    let mut meta = say!(
        seq_block_height_time,
        seq = frame.seq,
        height = frame.height,
        time = design::date(frame.time)
    );
    if let Body::Turn { config, .. } = &frame.body {
        meta.push_str(&format!(" · {}", snapshot_words(config)));
    }
    meta
}

pub(crate) fn moment_meta(moment: &harness_contract::Moment) -> String {
    format!("#{} · {}", moment.seq, design::date(moment.time))
}

pub(crate) fn flow_words(partial: &Partial) -> (String, Option<String>) {
    let events = say!(events, next_seq = partial.next_seq);
    match &partial.flow {
        Flow::Open => (
            say!(is_answering).to_owned(),
            Some(say!(events_so_far, events)),
        ),
        Flow::Ended => (say!(finished_answering).to_owned(), Some(events)),
        Flow::Overflowed => (say!(ran_out_of_context_as).to_owned(), None),
        Flow::Broken { reason } => (say!(reply_broke_reason, reason), None),
        Flow::Failed { text } | Flow::Pictures { text } => (text.clone(), None),
    }
}

pub(crate) fn flow_failed(partial: &Partial) -> bool {
    matches!(
        partial.flow,
        Flow::Broken { .. } | Flow::Failed { .. } | Flow::Pictures { .. } | Flow::Overflowed
    )
}

pub(crate) fn serving_words(serving: usize, theme: &Theme) -> (String, Hsla) {
    match serving {
        0 => (say!(no_account_is_ready).to_owned(), theme.danger),
        serving => (say!(accounts_ready, serving), theme.success),
    }
}

pub(crate) fn closes(shown: &Transcript) -> String {
    let current = shown
        .setup
        .as_ref()
        .is_some_and(|setup| setup.current == Some(shown.thread.id));
    let mut cost = match current {
        true => say!(close_this_conversation_it_is),
        false => say!(close_this_conversation_it_is_not),
    }
    .to_owned();
    if shown.thread.held > 0 {
        cost.push(' ');
        cost.push_str(&say!(
            messages_waiting_here_do_not,
            held = shown.thread.held
        ));
    }
    cost
}

fn unserved_in_short(unserved: Unserved) -> String {
    match unserved {
        Unserved::NoAccount(provider) => say!(no_node_holds_ready_provider, provider),
        Unserved::Held(why) => why,
    }
}

pub(crate) fn unserved_words(unserved: &Unserved) -> String {
    match unserved {
        Unserved::NoAccount(provider) => say!(no_node_holds_ready_provider_account, provider),
        Unserved::Held(why) => why.clone(),
    }
}

fn request_words(wait: &Wait) -> String {
    let place = match &wait.node {
        Some(node) => {
            let node: String = node.iter().map(|byte| format!("{byte:02x}")).collect();
            say!(at_node_node, node)
        }
        None => say!(in_queue_taken_by_no).to_owned(),
    };
    say!(
        model_call_id_since_block,
        id = wait.id,
        made = wait.made,
        place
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
        Some(wait) => (say!(waiting_on_wait, wait = request_words(wait)), false),
        None => (
            say!(no_model_call_is_open, last_height = row.last_height),
            true,
        ),
    })
}

pub(crate) fn compacts_words(threshold: Option<u64>) -> String {
    match threshold {
        Some(tokens) => say!(tokens_tokens, tokens),
        None => say!(when_window_fills).to_owned(),
    }
}

pub(crate) fn threshold_source(threshold: Option<u64>) -> Option<String> {
    threshold.map(|_| say!(agents_configuration).to_owned())
}

pub(crate) fn compacts_line(threshold: Option<u64>) -> String {
    match threshold_source(threshold) {
        Some(source) => format!("{} · {source}", compacts_words(threshold)),
        None => compacts_words(threshold),
    }
}

pub(crate) fn failing_words(failing: &harness_contract::FinalError) -> String {
    match failing.count {
        1 => say!(
            its_last_model_ask_got,
            height = failing.height,
            text = failing.text
        ),
        count => say!(
            its_last_count_model_asks,
            count,
            since = failing.since,
            height = failing.height,
            text = failing.text
        ),
    }
}

pub(crate) fn called_lately(calls: u64, days: u64) -> String {
    let calls = match calls {
        1 => say!(n1_call).to_owned(),
        calls => say!(count_of_calls, calls),
    };
    say!(calls_in_last_days_days, calls, days)
}
