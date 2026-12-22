//! Speech: a person talks to an agent through the speech program's model, the app's own microphone
//! and speaker on a WebRTC call (`voice.*`), its offer and answer sealed by the host. Work the model
//! hands over goes to the agent in the call's chat thread, shown live with what it costs.
use std::collections::{BTreeMap, BTreeSet};

use chat_contract::{PageRequest, Principal};
use conversations_contract::MsgRow;
use serde::{Deserialize, Serialize};
use speech_contract::words::Fragment;
use speech_contract::{Contract as SpeechProgram, Standing};
use view::live::{DEFAULT_PRIORITY, Track};
use view::methods::ChainHeads;
use view::methods::{
    AudioDevice, AudioKind, HostRandom, HostRoute, HostSession, LiveMode, LivePublish, LiveTrack,
    MicrophoneDevices, OpAllow, Publishing, Session as HostSessionInfo, Submitted, VoiceAccept,
    VoiceAcceptAnswer, VoiceConnect, VoiceFarewell, VoiceFarewellEvent, VoiceItem, VoiceJoin,
    VoiceJoinRoom, VoiceMute, VoiceMuting, VoiceOpen, VoiceOutput, VoiceOutputRoute, VoiceSeal,
    VoiceSealOffer, VoiceSealed, VoiceSend, VoiceSendEvent,
};
use view::prelude::*;

mod notifier;
pub mod talk;
#[cfg(test)]
mod tests;
mod ui;

pub use notifier::VoiceNotices;
view::export_notifier!(VoiceNotices);

use talk::{Heard, Talk};

export_view!(Voice);

pub const CHANNEL: &str = "oai-events";
pub const REPLIES_PAGE: u64 = 50;
pub const ROOMS_PAGE: u64 = 100;
pub const WORK_PAGE: u64 = 4;
pub const CENTS_PER_MINUTE: u64 = 5;
pub const HUDDLE: &str = "huddle";

/// Where the call stands, as the person sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Idle,
    Offering,
    Connecting,
    Live,
    Ending,
    Ended(String),
}

/// The language the voice model answers in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    Auto,
    Korean,
    English,
}

impl Language {
    pub const ALL: [Language; 3] = [Language::Auto, Language::Korean, Language::English];

    pub fn label(self) -> &'static str {
        match self {
            Language::Auto => "Auto",
            Language::Korean => "한국어",
            Language::English => "English",
        }
    }

    fn told(self) -> &'static str {
        match self {
            Language::Auto => "From now on, answer in the language the person speaks.",
            Language::Korean => "From now on, speak Korean.",
            Language::English => "From now on, speak English.",
        }
    }
}

/// What the speech program has billed, as the view shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spent {
    pub owner: u64,
    pub budget_cents: Option<u64>,
    pub billed_seconds: u64,
}

/// What an ended call still owes its thread when its root had not landed yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Left {
    pub room: String,
    pub session: String,
    pub asks: Vec<talk::Delegation>,
    pub end: Option<String>,
}

/// A phone's loudspeaker and earpiece by their `microphone.devices` ids, and which the host plays on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outputs {
    pub speaker: String,
    pub earpiece: String,
    pub plays_on: Option<AudioKind>,
}

/// The huddle a call joins, as its route `huddle/<call>/<channel>[/<thread>]` names it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Huddle {
    pub call: String,
    pub channel: String,
    pub thread: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Voice {
    pub account: Option<u64>,
    pub chain: String,
    pub room: Option<String>,
    pub rooms: Vec<String>,
    pub names: BTreeMap<u64, String>,
    #[serde(default)]
    pub agents: BTreeMap<u64, bool>,
    #[serde(skip)]
    pub unread: Option<String>,
    pub answers: Option<String>,
    pub stage: Stage,
    pub talk: Talk,
    pub muted: bool,
    pub language: Language,
    pub debug: bool,
    pub session: Option<String>,
    pub live: Option<String>,
    pub spent: Option<Spent>,
    pub unfolded: BTreeSet<usize>,
    pub budgeting: bool,
    pub budget_problem: Option<String>,
    pub scrolled_up: bool,
    #[serde(default)]
    pub huddle: Option<Huddle>,
    #[serde(default)]
    pub with: Option<u64>,
    #[serde(skip)]
    pub barred: Option<String>,
    #[serde(skip)]
    pub here: Vec<u64>,
    #[serde(skip)]
    pub speaking: Vec<u64>,
    #[serde(skip)]
    last_speaking: Vec<u64>,
    #[serde(skip)]
    touch: bool,
    call: u64,
    answered: bool,
    root: Option<u64>,
    seen: u64,
    unposted: Vec<talk::Delegation>,
    unposted_end: Option<String>,
    #[serde(skip)]
    rooting: bool,
    #[serde(skip)]
    left: BTreeMap<u64, Left>,
    #[serde(skip)]
    connection: Option<Task<()>>,
    #[serde(skip)]
    work: Option<harness_contract::PageResponse<harness_contract::PostedWork>>,
    #[serde(skip)]
    work_standing: Option<view::Standing>,
    #[serde(skip)]
    work_reading: bool,
    #[serde(skip)]
    work_again: bool,
    #[serde(skip)]
    words: Option<Track<Fragment>>,
    #[serde(skip)]
    words_listening: u32,
    #[serde(skip)]
    budget_field: Option<view::TextField>,
    #[serde(skip)]
    timeline: Option<(usize, view::ListState)>,
    #[serde(skip)]
    speech_feed: Option<Task<()>>,
    #[serde(skip)]
    speech_again: Option<Task<()>>,
    #[serde(skip)]
    chat_feed: Option<Task<()>>,
    #[serde(skip)]
    reconnecting: bool,
    /// What is wrong with the speaker now, as the host says it.
    #[serde(skip)]
    speaker_problem: String,
    #[serde(skip)]
    outputs: Option<Outputs>,
}

impl View for Voice {
    const NAME: &'static str = "Speech";
    const GROUP: &'static str = "More";
    const DESCRIPTION: &'static str = "Talk to an agent by voice: the voice model answers what it can and hands the rest to the agent, whose reply it speaks. Every step shows live, with what the call costs.";
    const ICON: &'static str = "icons/audio-lines.svg";
    const TINT: Tint = Tint::Violet;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Voice,
        Capability::Live,
        Capability::Microphone,
        Capability::Link,
        Capability::Chain,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(300.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.signed_in(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.routed(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        self.hear_speech(cx);
        self.read_spent(cx);
    }
}

pub fn route_parts(route: &str) -> (Option<String>, Option<String>) {
    let mut parts = route.split('/').filter(|part| !part.is_empty());
    let room = parts.next().map(str::to_owned);
    let ring = parts.next().map(str::to_owned);
    (room, ring)
}

pub fn huddle_route(route: &str) -> Option<Huddle> {
    let mut parts = route.split('/').filter(|part| !part.is_empty());
    if parts.next() != Some(HUDDLE) {
        return None;
    }
    let call = parts.next()?.to_owned();
    let channel = parts.next()?.to_owned();
    let thread = match parts.next() {
        Some(thread) => Some(thread.parse().ok()?),
        None => None,
    };
    Some(Huddle {
        call,
        channel,
        thread,
    })
}

pub fn other_of(room: &str, me: u64) -> Option<u64> {
    let rest = room.strip_prefix("dm-")?;
    let (low, high) = rest.split_once('-')?;
    let (low, high): (u64, u64) = (low.parse().ok()?, high.parse().ok()?);
    let other = if low == me { high } else { low };
    let mine = [low, high].contains(&me);
    mine.then_some(other)
}

pub fn is_agent(profile: &identity_contract::Profile) -> bool {
    matches!(
        profile.kind,
        identity_contract::Kind::Program {
            category: identity_contract::Category::Agent,
            ..
        }
    )
}

pub fn cents(billed_ms: u64) -> f64 {
    billed_ms as f64 * CENTS_PER_MINUTE as f64 / 60_000.
}

pub fn dollars(cents: f64) -> String {
    format!("${:.2}", cents / 100.)
}

pub fn clock(billed_ms: u64) -> String {
    let seconds = billed_ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Voice {
    fn signed_in(&mut self, session: HostSessionInfo, cx: &mut Context<Self>) {
        self.account = session.account;
        self.chain = session.chain_id;
        self.read_rooms(cx);
        self.read_name(cx);
        cx.notify();
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        if let Some(huddle) = huddle_route(route) {
            if self.huddle.as_ref() != Some(&huddle) {
                self.with = None;
                self.barred = None;
            }
            self.room = Some(huddle.channel.clone());
            self.huddle = Some(huddle);
            self.answers = None;
            self.read_rooms(cx);
            cx.notify();
            return;
        }
        let (room, ring) = route_parts(route);
        if room.is_some() {
            self.huddle = None;
            self.with = None;
            self.barred = None;
            self.room = room;
            self.answers = ring;
            self.read_name(cx);
        }
        cx.notify();
    }

    pub fn other(&self) -> Option<u64> {
        if self.huddle.is_some() {
            return self.with;
        }
        let me = self.account?;
        other_of(self.room.as_deref()?, me)
    }

    pub fn picked(&self) -> bool {
        match self.huddle {
            Some(_) => self.with.is_some(),
            None => self.room.is_some(),
        }
    }

    fn named(&self, account: u64) -> String {
        let name = self.names.get(&account).cloned();
        let name = name.unwrap_or_else(|| format!("Account {account}"));
        format!("{name} ({account})")
    }

    pub fn agent(&self) -> Option<u64> {
        self.other()
            .filter(|other| self.agents.get(other) == Some(&true))
    }

    pub fn who_said(&self, who: &[u64]) -> String {
        if who.is_empty() {
            return "Someone".to_owned();
        }
        let name = |account: &u64| {
            let mine = Some(*account) == self.account;
            let the_agents = Some(*account) == self.agent();
            match (mine, the_agents) {
                (true, _) => "You".to_owned(),
                (false, true) => self.agent_name(),
                (false, false) => match self.names.get(account) {
                    Some(name) => name.clone(),
                    None => format!("Account {account}"),
                },
            }
        };
        who.iter().map(name).collect::<Vec<_>>().join(", ")
    }

    fn voices(&self) -> talk::Voices {
        talk::Voices {
            person: self.account.into_iter().collect(),
            model: self.agent().into_iter().collect(),
            in_room: self.huddle.is_some(),
        }
    }

    pub fn agent_name(&self) -> String {
        let other = self.other();
        let named = other.and_then(|other| self.names.get(&other).cloned());
        named.unwrap_or_else(|| match other {
            Some(other) => format!("Account {other}"),
            None => "Agent".to_owned(),
        })
    }

    fn read_name(&mut self, cx: &mut Context<Self>) {
        let Some(other) = self.other() else {
            return;
        };
        self.read_names(vec![other], cx);
    }

    fn read_names(&mut self, accounts: Vec<u64>, cx: &mut Context<Self>) {
        let wanted: Vec<u64> = accounts
            .into_iter()
            .filter(|account| !self.agents.contains_key(account))
            .collect();
        if wanted.is_empty() {
            return;
        }
        let host = cx.host();
        let reading = async move {
            let mut read = Vec::new();
            for number in wanted {
                let profile = host.query(identity_contract::ask::Profile { number }).await;
                read.push((number, profile));
            }
            Ok::<_, Error>(read)
        };
        type Read = Vec<(u64, Result<Option<identity_contract::Profile>, Error>)>;
        cx.land(reading, |view, read: Result<Read, Error>, cx| {
            for (number, profile) in read.into_iter().flatten() {
                match profile {
                    Ok(profile) => {
                        view.agents
                            .insert(number, profile.as_ref().is_some_and(is_agent));
                        view.names
                            .extend(profile.map(|profile| (number, profile.name)));
                    }
                    Err(refusal) => {
                        cx.log_refused("names", &refusal);
                        view.unread = Some(sentence(&refusal));
                    }
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn read_rooms(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account else {
            return;
        };
        let host = cx.host();
        let reading = async move {
            let mut rooms = Vec::new();
            let mut after = None;
            loop {
                let asked = conversations_contract::ask::PostedIn {
                    account: me,
                    page: PageRequest {
                        after,
                        limit: Some(ROOMS_PAGE),
                    },
                };
                let read = host.query(asked).await?;
                rooms.extend(
                    read.items
                        .iter()
                        .filter_map(|resource| chat_contract::room_of(&resource.key())),
                );
                let Some(next) = read.next else {
                    return Ok(rooms);
                };
                after = Some(next);
            }
        };
        cx.land(
            reading,
            move |view, rooms: Result<Vec<String>, Error>, cx| match rooms {
                Ok(rooms) => {
                    view.rooms = rooms
                        .into_iter()
                        .filter(|room| other_of(room, me).is_some())
                        .collect();
                    let others = view
                        .rooms
                        .iter()
                        .filter_map(|room| other_of(room, me))
                        .collect();
                    view.read_names(others, cx);
                    cx.notify();
                }
                Err(refusal) => {
                    cx.log_refused("the rooms you write in", &refusal);
                    view.unread = Some(sentence(&refusal));
                    cx.notify();
                }
            },
        )
        .detach();
    }

    fn read_spent(&mut self, cx: &mut Context<Self>) {
        let reading = cx.host().query(speech_contract::ask::Spending);
        cx.land(reading, |view, spent, cx| match spent {
            Ok(spent) => {
                view.spent = Some(Spent {
                    owner: spent.owner,
                    budget_cents: spent.budget_cents,
                    billed_seconds: spent.billed_seconds,
                });
                cx.notify();
            }
            Err(refusal) => cx.log_refused("speech's spending", &refusal),
        })
        .detach();
    }

    pub fn owns_budget(&self) -> bool {
        let owner = self.spent.as_ref().map(|spent| spent.owner);
        owner.is_some_and(|owner| self.account == Some(owner))
    }

    pub fn call_cents(&self) -> f64 {
        cents(self.talk.billed_ms)
    }

    pub fn spent_cents(&self) -> Option<f64> {
        let spent = self.spent.as_ref()?;
        Some(spent.billed_seconds as f64 * CENTS_PER_MINUTE as f64 / 60.)
    }

    pub(crate) fn choose(&mut self, room: String, cx: &mut Context<Self>) {
        if self.huddle.is_some() {
            self.with = self.account.and_then(|me| other_of(&room, me));
            self.barred = None;
            self.read_name(cx);
            self.read_bar(cx);
            cx.notify();
            return;
        }
        self.room = Some(room);
        self.answers = None;
        self.read_name(cx);
        cx.notify();
    }

    fn read_bar(&mut self, cx: &mut Context<Self>) {
        let (Some(huddle), Some(agent)) = (self.huddle.clone(), self.with) else {
            return;
        };
        let host = cx.host();
        let reading = async move {
            let asked = chat_contract::ask::Channel {
                channel_id: huddle.channel.clone(),
            };
            let Some(room) = host.query(asked).await? else {
                return Ok(Some("the huddle's room is gone".to_owned()));
            };
            let principal = Principal::Account(agent);
            let seats = chat_contract::ask::Seated {
                principal: principal.clone(),
                channel_ids: vec![huddle.channel],
            };
            let seated = !host.query(seats).await?.is_empty();
            let admitted = room.channel.admits(&principal, seated);
            Ok((!admitted).then(|| {
                "only this room's members post here, and its owner hasn't seated the agent"
                    .to_owned()
            }))
        };
        cx.land(
            reading,
            move |view, barred: Result<Option<String>, Error>, cx| {
                if view.with != Some(agent) {
                    return;
                }
                view.barred = match barred {
                    Ok(None) => None,
                    Ok(Some(why)) => {
                        Some(format!("{} can't answer here: {why}.", view.agent_name()))
                    }
                    Err(refusal) => Some(format!(
                        "Couldn't read who may post in this room: {}",
                        sentence(&refusal)
                    )),
                };
                cx.notify();
            },
        )
        .detach();
    }

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        self.unread = None;
        match self.picked() {
            true => self.read_name(cx),
            false => self.read_rooms(cx),
        }
        cx.notify();
    }

    fn hear_speech(&mut self, cx: &mut Context<Self>) {
        let feed = cx.follow_then::<Changes<SpeechProgram>>(
            (),
            |view, change, cx| match change {
                Ok(_) => {
                    view.speech_again = None;
                    view.read_session(cx);
                    view.read_spent(cx);
                }
                Err(refusal) => cx.log_refused("speech's changes", &refusal),
            },
            |view, ended_on, cx| {
                view.speech_feed = None;
                let ended = because(ended_on);
                match view.stage {
                    Stage::Offering | Stage::Connecting => view.finish(
                        format!("the app stopped hearing the speech program, so the call's answer can't reach it{ended}"),
                        cx,
                    ),
                    Stage::Live | Stage::Ending if view.speech_again.is_none() => {
                        let why = format!("the app stopped hearing the speech program{ended}; it follows it again at the next block");
                        view.problem(view.call, "Session", why, cx);
                        view.hear_speech_at_next_head(cx);
                    }
                    Stage::Live | Stage::Ending | Stage::Idle | Stage::Ended(_) => {}
                }
            },
        );
        self.speech_feed = Some(feed);
    }

    fn hear_speech_at_next_head(&mut self, cx: &mut Context<Self>) {
        let call = self.call;
        let heads = cx.follow_then::<ChainHeads>(
            (),
            move |view, head, cx| match head {
                Ok(_) if view.on(call) && view.speech_feed.is_none() => {
                    view.hear_speech(cx);
                    view.read_session(cx);
                }
                Ok(_) => {}
                Err(refusal) => cx.log_refused("the chain's heads", &refusal),
            },
            move |view, ended_on, cx| {
                view.speech_again = None;
                let why = format!(
                    "the app stopped hearing the chain's blocks{}",
                    because(ended_on)
                );
                view.problem(call, "Session", why, cx);
            },
        );
        self.speech_again = Some(heads);
    }

    fn hear_chat(&mut self, cx: &mut Context<Self>) {
        let thread = conversations_contract::ask::Thread {
            resource: chat_contract::room(""),
            root_seq: 0,
            viewer: Vec::new(),
            page: PageRequest::every(),
        };
        let replies = (cx.host()).changes(conversations_contract::PROGRAM, &[&thread]);
        let feed = cx.follow_items(
            replies,
            |view, change, cx| match change {
                Ok(change) => {
                    let touched = view.thread_ask().is_some_and(|ask| {
                        change.is_none_or(|change| {
                            change.touches::<conversations_contract::Contract, _>(&ask)
                        })
                    });
                    if touched {
                        view.read_replies(cx);
                    }
                }
                Err(refusal) => cx.log_refused("chat's changes", &refusal),
            },
            |view, ended_on, cx| {
                view.chat_feed = None;
                let why = format!(
                    "the app stopped hearing chat, so the agent's replies won't arrive{}",
                    because(ended_on)
                );
                let ongoing = !matches!(view.stage, Stage::Idle | Stage::Ended(_));
                if ongoing {
                    view.problem(view.call, "Chat", why, cx);
                }
            },
        );
        self.chat_feed = Some(feed);
    }

    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        let ready = matches!(self.stage, Stage::Idle | Stage::Ended(_));
        if !ready {
            return;
        }
        self.speech_again = None;
        if self.speech_feed.is_none() {
            self.hear_speech(cx);
        }
        if self.chat_feed.is_none() {
            self.hear_chat(cx);
        }
        let owed = self.rooting && self.root.is_none();
        if let (true, Some(room), Some(session)) = (owed, self.room.clone(), self.session.clone()) {
            let left = Left {
                room,
                session,
                asks: std::mem::take(&mut self.unposted),
                end: self.unposted_end.take(),
            };
            self.left.insert(self.call, left);
        }
        self.call += 1;
        self.talk = Talk::for_call(self.voices());
        self.words = None;
        self.words_listening = 0;
        self.work = None;
        self.work_standing = None;
        self.session = None;
        self.live = None;
        self.answered = false;
        self.root = None;
        self.rooting = false;
        self.seen = 0;
        self.unposted.clear();
        self.unposted_end = None;
        self.unfolded.clear();
        self.muted = false;
        self.outputs = None;
        self.reconnecting = false;
        self.speaker_problem.clear();
        self.scrolled_up = false;
        self.timeline = None;
        self.stage = Stage::Offering;
        let call = self.call;
        let allowing = cx.host().ask::<OpAllow>(chat_contract::PROGRAM.to_owned());
        cx.land(allowing, move |view, allowed, cx| {
            if !view.on(call) {
                return;
            }
            match allowed {
                Ok(()) => view.open_call(cx),
                Err(refusal) => view.finish(sentence(&refusal), cx),
            }
        })
        .detach();
        cx.notify();
    }

    fn open_call(&mut self, cx: &mut Context<Self>) {
        let call = self.call;
        let Some(huddle) = self.huddle.clone() else {
            let open = VoiceOpen {
                call,
                input: None,
                output: None,
                channel: CHANNEL.to_owned(),
            };
            let connection = cx.follow::<VoiceConnect>(open, heard_on(call));
            return self.connected(connection, cx);
        };
        let asked = cx
            .host()
            .query(programs_contract::ask::Program(HUDDLE.to_owned()));
        cx.land(asked, move |view, answered, cx| {
            if !view.on(call) {
                return;
            }
            let program = match answered {
                Ok((_, Some(entry))) => entry.program,
                Ok((_, None)) => {
                    return view.finish("This network runs no huddle".to_owned(), cx);
                }
                Err(refusal) => return view.finish(sentence(&refusal), cx),
            };
            let join = VoiceJoin {
                call,
                channel: CHANNEL.to_owned(),
                program,
                room: huddle.call,
            };
            let connection = cx.follow::<VoiceJoinRoom>(join, heard_on(call));
            view.connected(connection, cx);
        })
        .detach();
    }

    fn connected(&mut self, connection: Task<()>, cx: &mut Context<Self>) {
        self.connection = Some(connection);
        self.list_outputs(cx);
        cx.notify();
    }

    fn list_outputs(&mut self, cx: &mut Context<Self>) {
        let call = self.call;
        let listing = cx.host().ask::<MicrophoneDevices>(());
        cx.land(listing, move |view, listed, cx| match listed {
            Ok(listed) => {
                if view.on(call) {
                    view.outputs = phone_outputs(&listed.outputs);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the speakers", &refusal),
        })
        .detach();
    }

    fn heard(&mut self, item: Result<VoiceItem, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(VoiceItem::Offer { .. }) => {
                self.hand_farewell(cx);
                self.offered(cx);
            }
            Ok(VoiceItem::Connected) if self.reconnecting => self.reconnecting = false,
            Ok(VoiceItem::Reconnecting) => self.reconnecting = true,
            Ok(VoiceItem::Connected) => {
                self.stage = Stage::Live;
                self.list_outputs(cx);
                self.post_root(cx);
                self.tell_huddle(cx);
                self.open_words(cx);
                if self.language != Language::Auto {
                    self.tell_language(cx);
                }
            }
            Ok(VoiceItem::Room {
                here,
                speaking,
                at_ms,
            }) => self.room_heard(here, speaking, at_ms, cx),
            Ok(VoiceItem::Event(event)) => self.event(&event, cx),
            Ok(VoiceItem::Microphone { problem }) => self.talk.problem("Microphone", problem),
            Ok(VoiceItem::Speaker { problem }) => {
                if !problem.is_empty() {
                    self.talk.problem("Speaker", problem.as_str());
                }
                self.speaker_problem = problem;
            }
            Ok(VoiceItem::Closed { reason }) => self.finish(reason, cx),
            Err(refusal) => self.finish(sentence(&refusal), cx),
        }
        cx.notify();
    }

    fn offered(&mut self, cx: &mut Context<Self>) {
        let (Some(me), Some(room), Some(with)) = (self.account, self.room.clone(), self.agent())
        else {
            return self.finish("there is no agent to call in this room".to_owned(), cx);
        };
        let answers = self.answers.clone();
        let host = cx.host();
        let call = self.call;
        let opening = async move {
            let serving = speech_contract::ask::Serving {
                page: PageRequest::first(1),
            };
            let Some(served) = host.query(serving).await?.items.into_iter().next() else {
                return Ok(None);
            };
            let sealing = VoiceSeal {
                call,
                node: served.node.clone(),
                program: speech_contract::PROGRAM.to_owned(),
            };
            let VoiceSealed { offer, to } = host.ask::<VoiceSealOffer>(sealing).await?;
            let random = host.ask::<HostRandom>(8).await?;
            let session = format!("{me}.{}", hex(&random));
            let open = speech_contract::Op::Open {
                session: session.clone(),
                room,
                with,
                node: served.node,
                offer,
                to,
                answers,
            };
            applied(host.ask::<Submit<SpeechProgram>>(open).await)?;
            Ok(Some(session))
        };
        cx.land(opening, move |view, opened, cx| match opened {
            Ok(None) => {
                if view.on(call) {
                    view.finish("no node opens speech sessions yet".to_owned(), cx);
                }
            }
            Ok(Some(session)) if !view.on(call) => {
                let close = cx
                    .host()
                    .ask::<Submit<SpeechProgram>>(speech_contract::Op::Close { session });
                cx.land(close, |_, _, _| {}).detach();
            }
            Ok(Some(session)) => {
                view.session = Some(session);
                view.stage = Stage::Connecting;
                view.read_session(cx);
                cx.notify();
            }
            Err(refusal) => {
                if view.on(call) {
                    view.finish(sentence(&refusal), cx);
                }
            }
        })
        .detach();
    }

    fn on(&self, call: u64) -> bool {
        let ongoing = !matches!(self.stage, Stage::Idle | Stage::Ended(_));
        ongoing && self.call == call
    }

    fn hand_farewell(&mut self, cx: &mut Context<Self>) {
        let farewell = VoiceFarewell {
            call: self.call,
            event: serde_json::json!({ "type": "session.close" }).to_string(),
        };
        let handing = cx.host().ask::<VoiceFarewellEvent>(farewell);
        let call = self.call;
        cx.land(handing, move |view, handed, cx| {
            if let (Err(refusal), true) = (handed, view.on(call)) {
                let why = format!(
                    "closing this window won't end the call: {}",
                    sentence(&refusal)
                );
                view.problem(call, "Hanging up", why, cx);
            }
        })
        .detach();
    }

    fn problem(&mut self, call: u64, what: &str, sentence: String, cx: &mut Context<Self>) {
        if self.call == call {
            self.talk.problem(what, sentence);
            cx.notify();
        }
    }

    fn bill(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let seconds = self.talk.billed_ms.div_ceil(1000);
        let billing = cx
            .host()
            .ask::<Submit<SpeechProgram>>(speech_contract::Op::Bill { session, seconds });
        let call = self.call;
        cx.land(billing, move |view, billed, cx| {
            if let Err(refusal) = applied(billed) {
                view.problem(call, "Billing", sentence(&refusal), cx);
            }
        })
        .detach();
    }

    fn read_session(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.session.clone() else {
            return;
        };
        let reading = cx.host().query(speech_contract::ask::Session { id });
        let call = self.call;
        cx.land(reading, move |view, row, cx| match row {
            Ok(Some(row)) => {
                if view.on(call) {
                    view.session_stands(row.standing, cx);
                }
            }
            Ok(None) => {}
            Err(refusal) => {
                cx.log_refused("the voice session", &refusal);
                if view.on(call) {
                    let why = format!("the call's session wasn't read: {}", sentence(&refusal));
                    view.problem(call, "Session", why, cx);
                }
            }
        })
        .detach();
    }

    fn session_stands(&mut self, standing: Standing, cx: &mut Context<Self>) {
        match standing {
            Standing::Connecting => {}
            Standing::Open { .. } => self.finish(
                "the call was opened before answers were sealed".to_owned(),
                cx,
            ),
            Standing::Answered { live, sealed } => {
                self.live = Some(live);
                self.accept(sealed, cx);
            }
            Standing::Refused { reason } => self.finish(reason, cx),
            Standing::Closed { .. } => self.finish("the call was closed".to_owned(), cx),
        }
    }

    fn accept(&mut self, sealed: Vec<u8>, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        cx.notify();
        let accepting = cx.host().ask::<VoiceAcceptAnswer>(VoiceAccept {
            call: self.call,
            sealed,
        });
        let call = self.call;
        cx.land(accepting, move |view, accepted, cx| {
            let refused_on_this_call = accepted.is_err() && view.on(call);
            if let (Err(refusal), true) = (accepted, refused_on_this_call) {
                view.finish(sentence(&refusal), cx);
            }
        })
        .detach();
    }

    fn event(&mut self, event: &str, cx: &mut Context<Self>) {
        let fragments_before = self.talk.fragments.len();
        let heard = self.talk.heard(event);
        self.share_words(fragments_before, cx);
        match heard {
            Heard::Nothing => {}
            Heard::Billed => self.bill(cx),
            Heard::Delegated(mut delegation) => {
                delegation.huddle = self.asked_in_huddle();
                for event in talk::taken(&delegation) {
                    self.send(event, cx);
                }
                self.unposted.push(delegation);
                self.post_delegations(cx);
            }
            Heard::Reply(events) => {
                for event in events {
                    self.send(event, cx);
                }
            }
            Heard::HangUp => self.hang_up(cx),
            Heard::Closed(code) => {
                let reason = talk::closed_because(&code, &self.agent_name());
                self.finish(reason, cx);
            }
        }
    }

    fn asked_in_huddle(&self) -> Option<talk::Asked> {
        self.huddle.as_ref()?;
        Some(talk::Asked {
            by: self
                .last_speaking
                .iter()
                .map(|account| self.named(*account))
                .collect(),
            here: self
                .here
                .iter()
                .map(|account| self.named(*account))
                .collect(),
        })
    }

    fn tell_huddle(&mut self, cx: &mut Context<Self>) {
        if self.huddle.is_none() {
            return;
        }
        let here: Vec<String> = self
            .here
            .iter()
            .map(|account| self.named(*account))
            .collect();
        self.send(talk::huddle_cue(&here), cx);
    }

    fn room_heard(
        &mut self,
        here: Vec<u64>,
        speaking: Vec<u64>,
        at_ms: u64,
        cx: &mut Context<Self>,
    ) {
        self.talk.cue(at_ms, speaking.clone());
        let unnamed: Vec<u64> = here
            .iter()
            .copied()
            .filter(|account| !self.names.contains_key(account))
            .collect();
        if !unnamed.is_empty() {
            self.read_names(unnamed, cx);
        }
        self.here = here;
        let someone_speaks = !speaking.is_empty();
        let cue_due = someone_speaks && speaking != self.speaking && self.stage == Stage::Live;
        self.speaking = speaking;
        if someone_speaks {
            self.last_speaking = self.speaking.clone();
        }
        if cue_due {
            let speaking: Vec<String> = self
                .speaking
                .iter()
                .map(|account| self.named(*account))
                .collect();
            self.send(talk::speakers_cue(&speaking), cx);
        }
        cx.notify();
    }

    fn open_words(&mut self, cx: &mut Context<Self>) {
        let (Some(huddle), Some(me)) = (self.huddle.as_ref(), self.account) else {
            return;
        };
        if self.words.is_some() {
            return;
        }
        let request = LivePublish {
            track: LiveTrack {
                room: huddle.call.clone(),
                name: huddle_contract::words_track(me),
            },
            mode: LiveMode::Stream,
            priority: DEFAULT_PRIORITY,
        };
        let call = self.call;
        let words = Track::publish(cx, request, move |view: &mut Voice, item, cx| {
            if view.on(call) {
                view.words_heard(item, cx);
            }
        });
        self.words = Some(words);
        self.words_listening = 0;
    }

    fn words_heard(&mut self, item: Result<Publishing, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(Publishing::Waiting) => {}
            Ok(Publishing::Subscribers(listening)) => {
                let someone_new_listens = listening > self.words_listening;
                self.words_listening = listening;
                if someone_new_listens {
                    self.resend_words(cx);
                }
            }
            Ok(Publishing::Cut { .. }) => self.resend_words(cx),
            Err(refusal) => {
                self.words = None;
                let why = format!("the room no longer reads this call: {}", sentence(&refusal));
                self.talk.problem("Transcript", why);
                cx.notify();
            }
        }
    }

    fn resend_words(&mut self, cx: &mut Context<Self>) {
        let Some(words) = self.words.as_mut() else {
            return;
        };
        let host = cx.host();
        words.next_group(&host);
        for fragment in &self.talk.fragments {
            words.send(&host, fragment);
        }
    }

    fn share_words(&mut self, from: usize, cx: &mut Context<Self>) {
        let Some(words) = self.words.as_mut() else {
            return;
        };
        let host = cx.host();
        for fragment in self.talk.fragments.iter().skip(from) {
            words.send(&host, fragment);
        }
    }

    fn send(&mut self, event: String, cx: &mut Context<Self>) {
        self.talk.sent(&event);
        let sending = cx.host().ask::<VoiceSendEvent>(VoiceSend {
            call: self.call,
            event,
        });
        cx.land(sending, |view, sent, cx| {
            if let Err(refusal) = sent {
                view.talk.problem("Sending", sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
    }

    fn post_root(&mut self, cx: &mut Context<Self>) {
        let (Some(room), Some(session)) = (self.room.clone(), self.session.clone()) else {
            return;
        };
        self.rooting = true;
        let message_id = format!("voice-{session}");
        let thread = self.huddle.as_ref().and_then(|huddle| huddle.thread);
        let post = conversations_contract::Op::PostText {
            at: conversations_contract::Address::in_thread(chat_contract::room(&room), thread),
            message_id: message_id.clone(),
            text: talk::root_post(&session),
        };
        let host = cx.host();
        let posting = async move {
            applied(
                host.ask::<Submit<conversations_contract::Contract>>(post)
                    .await,
            )?;
            let row = host
                .query(conversations_contract::ask::MessageById { message_id })
                .await?;
            Ok(row.map(|row| (thread.unwrap_or(row.seq), row.seq)))
        };
        let call = self.call;
        cx.land(posting, move |view, root, cx| match root {
            Ok(Some((root, _))) if view.call != call => {
                view.post_left(call, root, cx);
                cx.notify();
            }
            Ok(Some((root, header))) => {
                view.root = Some(root);
                view.seen = header;
                if view.on(call) {
                    view.stand_work(cx);
                }
                view.post_delegations(cx);
                if let Some(text) = view.unposted_end.take() {
                    view.post_text(text, "end", cx);
                }
                cx.notify();
            }
            Ok(None) => {
                let why = "the call's thread was posted but chat has no such message".to_owned();
                view.problem(call, "Chat", why, cx);
                view.unrooted(call);
            }
            Err(refusal) => {
                cx.log_refused("the call's thread", &refusal);
                let why = format!(
                    "the call's thread wasn't posted, so no ask reaches the agent: {}",
                    sentence(&refusal)
                );
                view.problem(call, "Chat", why, cx);
                view.unrooted(call);
            }
        })
        .detach();
    }

    fn unrooted(&mut self, call: u64) {
        match self.call == call {
            true => self.rooting = false,
            false => {
                self.left.remove(&call);
            }
        }
    }

    fn post_delegations(&mut self, cx: &mut Context<Self>) {
        let (Some(room), Some(root), Some(session)) =
            (self.room.clone(), self.root, self.session.clone())
        else {
            return;
        };
        for delegation in std::mem::take(&mut self.unposted) {
            let post = conversations_contract::Op::PostText {
                at: conversations_contract::Address::in_thread(
                    chat_contract::room(&room),
                    Some(root),
                ),
                message_id: format!("voice-{session}-{}", delegation.id),
                text: talk::post(&delegation, &session),
            };
            let posting = cx
                .host()
                .ask::<Submit<conversations_contract::Contract>>(post);
            let call = self.call;
            cx.land(posting, move |view, posted, cx| {
                if let Err(refusal) = applied(posted) {
                    cx.log_refused("posting the ask", &refusal);
                    let why = format!("an ask wasn't posted to the agent: {}", sentence(&refusal));
                    view.problem(call, "Chat", why, cx);
                }
            })
            .detach();
        }
    }

    pub fn work_ask(&self) -> Option<harness_contract::ask::PostedWork> {
        Some(harness_contract::ask::PostedWork {
            channel: self.room.clone()?,
            thread: Some(self.root?),
            page: harness_contract::PageRequest::first(WORK_PAGE),
        })
    }

    fn stand_work(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.work_ask() else {
            return;
        };
        let call = self.call;
        let standing = cx.watch(question, move |view: &mut Voice, pushed, cx| {
            if view.on(call) {
                view.work_pushed(pushed, cx);
            }
        });
        self.work_standing = Some(standing);
    }

    fn work_pushed(
        &mut self,
        pushed: Pushed<harness_contract::PageResponse<harness_contract::PostedWork>>,
        cx: &mut Context<Self>,
    ) {
        match pushed {
            Pushed::Answer(work) => self.work_landed(work, cx),
            Pushed::Moved | Pushed::Ended(_) => self.read_work(cx),
            Pushed::Refused(refusal) => cx.log_refused("the agent's work", &refusal),
        }
    }

    fn read_work(&mut self, cx: &mut Context<Self>) {
        let Some(question) = self.work_ask() else {
            return;
        };
        if self.work_reading {
            self.work_again = true;
            return;
        }
        self.work_reading = true;
        let reading = cx.host().query(question);
        let call = self.call;
        cx.land(reading, move |view, read, cx| {
            view.work_reading = false;
            if !view.on(call) {
                return;
            }
            match read {
                Ok(work) => view.work_landed(work, cx),
                Err(refusal) => cx.log_refused("the agent's work", &refusal),
            }
            if std::mem::take(&mut view.work_again) {
                view.read_work(cx);
            }
        })
        .detach();
    }

    fn work_landed(
        &mut self,
        work: harness_contract::PageResponse<harness_contract::PostedWork>,
        cx: &mut Context<Self>,
    ) {
        let moved = self.work.as_ref() != Some(&work);
        self.work = Some(work);
        self.follow_draft(cx);
        if moved {
            cx.notify();
        }
    }

    fn follow_draft(&mut self, cx: &mut Context<Self>) {
        let drafted = self.posted_work().and_then(|posted| {
            let post = (posted.activity.conversation, posted.posting.clone()?);
            Some((post, posted.activity.text.clone()))
        });
        let (events, left) = match drafted {
            Some((post, draft)) => self.talk.drafted(post, &draft),
            None => (Vec::new(), self.talk.draft_left()),
        };
        for event in events {
            self.send(event, cx);
        }
        if let Some(left) = left {
            self.draft_left(left, cx);
        }
    }

    fn draft_left(&mut self, left: crate::talk::Left, cx: &mut Context<Self>) {
        let (thread, call) = left.post.clone();
        let reading = cx
            .host()
            .query(harness_contract::ask::Call { thread, call });
        let on_call = self.call;
        cx.land(reading, move |view, read, cx| {
            if !view.on(on_call) {
                return;
            }
            let dropped = match read {
                Ok(Some(post)) => match post.state {
                    harness_contract::CallState::Done { failed: true, .. } => {
                        Some("the agent's answer failed to post")
                    }
                    harness_contract::CallState::Voided { .. } => {
                        Some("the agent's answer was withdrawn")
                    }
                    _ => None,
                },
                Ok(None) => Some("the agent's answer broke off before it was posted"),
                Err(refusal) => {
                    cx.log_refused("the agent's post", &refusal);
                    None
                }
            };
            if let Some(why) = dropped {
                view.talk.draft_dropped(&left, why);
                cx.notify();
            }
        })
        .detach();
    }

    pub fn working(&self) -> Option<&harness_contract::Activity> {
        self.posted_work().map(|posted| &posted.activity)
    }

    fn posted_work(&self) -> Option<&harness_contract::PostedWork> {
        let agent = self.agent()?;
        let live = matches!(self.stage, Stage::Live | Stage::Ending);
        let work = self.work.as_ref().filter(|_| live)?;
        work.items.iter().find(|posted| {
            let busy = !matches!(
                posted.activity.state,
                harness_contract::ActivityState::Stopped
            );
            busy && posted.activity.agent == agent
        })
    }

    fn thread_ask(&self) -> Option<conversations_contract::ask::Thread> {
        let live = matches!(self.stage, Stage::Live | Stage::Ending);
        let (Some(room), Some(root), Some(me), true) =
            (self.room.clone(), self.root, self.account, live)
        else {
            return None;
        };
        Some(conversations_contract::ask::Thread {
            resource: chat_contract::room(&room),
            root_seq: root,
            viewer: vec![Principal::Account(me)],
            page: PageRequest {
                after: None,
                limit: Some(REPLIES_PAGE),
            },
        })
    }

    fn read_replies(&mut self, cx: &mut Context<Self>) {
        let (Some(first), Some(agent)) = (self.thread_ask(), self.agent()) else {
            return;
        };
        let host = cx.host();
        let reading = async move {
            let mut replies = Vec::new();
            let mut page = first.page.clone();
            loop {
                let ask = conversations_contract::ask::Thread {
                    resource: first.resource.clone(),
                    root_seq: first.root_seq,
                    viewer: first.viewer.clone(),
                    page: page.clone(),
                };
                let (_, read) = host.query(ask).await?;
                replies.extend(read.items);
                let Some(next) = read.next else {
                    return Ok(replies);
                };
                page.after = Some(next);
            }
        };
        let call = self.call;
        cx.land(
            reading,
            move |view, replies: Result<Vec<MsgRow>, Error>, cx| match replies {
                Ok(_) if !view.on(call) => {}
                Ok(replies) => view.replied(replies, agent, cx),
                Err(refusal) => {
                    cx.log_refused("the call's thread", &refusal);
                    let why = format!("the agent's replies weren't read: {}", sentence(&refusal));
                    view.problem(call, "Chat", why, cx);
                }
            },
        )
        .detach();
    }

    fn replied(&mut self, replies: Vec<MsgRow>, agent: u64, cx: &mut Context<Self>) {
        let seen = self.seen;
        let from_the_agent: Vec<MsgRow> = replies
            .into_iter()
            .filter(|row| row.seq > seen)
            .filter(|row| row.author == Principal::Account(agent))
            .filter(|row| !row.deleted)
            .collect();
        for row in from_the_agent {
            self.seen = row.seq;
            let (first, rest) = paragraphs(&row);
            for event in self.talk.replied(&first, &rest) {
                self.send(event, cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn pick_language(&mut self, language: Language, cx: &mut Context<Self>) {
        if self.language == language {
            return;
        }
        self.language = language;
        if self.stage == Stage::Live {
            self.tell_language(cx);
        }
        cx.notify();
    }

    fn tell_language(&mut self, cx: &mut Context<Self>) {
        let told = serde_json::json!({
            "type": "session.thinking.append",
            "delegation_id": null,
            "content": self.language.told(),
        });
        self.send(told.to_string(), cx);
    }

    pub(crate) fn mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        cx.host().notify::<VoiceMuting>(VoiceMute {
            call: self.call,
            muted: self.muted,
        });
        cx.notify();
    }

    pub(crate) fn pick_output(&mut self, earpiece: bool, cx: &mut Context<Self>) {
        let Some(outputs) = &self.outputs else {
            return;
        };
        let (kind, output) = match earpiece {
            true => (AudioKind::Earpiece, outputs.earpiece.clone()),
            false => (AudioKind::Speaker, outputs.speaker.clone()),
        };
        if outputs.plays_on == Some(kind) {
            return;
        }
        let call = self.call;
        let routing = cx.host().ask::<VoiceOutputRoute>(VoiceOutput {
            call,
            output: Some(output),
        });
        cx.land(routing, move |view, routed, cx| {
            if !view.on(call) {
                return;
            }
            if let Err(refusal) = routed {
                view.problem(call, "Speaker", sentence(&refusal), cx);
            }
            view.list_outputs(cx);
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn hang_up(&mut self, cx: &mut Context<Self>) {
        match self.stage {
            Stage::Live => {
                self.stage = Stage::Ending;
                let close = serde_json::json!({ "type": "session.close" });
                self.talk.sent(&close.to_string());
                let sending = cx.host().ask::<VoiceSendEvent>(VoiceSend {
                    call: self.call,
                    event: close.to_string(),
                });
                let call = self.call;
                cx.land(sending, move |view, sent, cx| {
                    let refused_on_this_call = sent.is_err() && view.on(call);
                    if refused_on_this_call {
                        view.finish("You hung up".to_owned(), cx);
                    }
                })
                .detach();
                cx.notify();
            }
            Stage::Offering | Stage::Connecting => self.finish("You hung up".to_owned(), cx),
            Stage::Idle | Stage::Ending | Stage::Ended(_) => {}
        }
    }

    fn finish(&mut self, reason: String, cx: &mut Context<Self>) {
        let ending = !matches!(self.stage, Stage::Idle | Stage::Ended(_));
        if !ending {
            return;
        }
        self.stage = Stage::Ended(reason.clone());
        self.talk.ended(&reason);
        self.connection = None;
        self.words = None;
        self.work_standing = None;
        self.speech_again = None;
        self.chat_feed = None;
        match (self.root, self.session.clone()) {
            (Some(_), _) => self.post_ending(&reason, cx),
            (None, Some(session)) => {
                self.unposted_end = Some(talk::ending_post(&session, &reason));
            }
            (None, None) => {}
        }
        if let Some(session) = self.session.clone() {
            let billed_seconds = self.talk.billed_ms.div_ceil(1000);
            let host = cx.host();
            let closing = async move {
                if billed_seconds > 0 {
                    let bill = speech_contract::Op::Bill {
                        session: session.clone(),
                        seconds: billed_seconds,
                    };
                    applied(host.ask::<Submit<SpeechProgram>>(bill).await)?;
                }
                applied(
                    host.ask::<Submit<SpeechProgram>>(speech_contract::Op::Close { session })
                        .await,
                )
            };
            let call = self.call;
            cx.land(closing, move |view, closed, cx| {
                if let Err(refusal) = closed {
                    cx.log_refused("closing the session", &refusal);
                    let why = format!(
                        "the session wasn't billed and closed: {}",
                        sentence(&refusal)
                    );
                    view.problem(call, "Closing", why, cx);
                }
                view.read_spent(cx);
            })
            .detach();
        }
        cx.notify();
    }

    fn post_ending(&mut self, reason: &str, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        self.post_text(talk::ending_post(&session, reason), "end", cx);
    }

    fn post_left(&mut self, call: u64, root: u64, cx: &mut Context<Self>) {
        let Some(left) = self.left.remove(&call) else {
            return;
        };
        let mut posts: Vec<(String, String)> = left
            .asks
            .iter()
            .map(|ask| (ask.id.clone(), talk::post(ask, &left.session)))
            .collect();
        posts.extend(left.end.map(|end| ("end".to_owned(), end)));
        for (suffix, text) in posts {
            let post = conversations_contract::Op::PostText {
                at: conversations_contract::Address::in_thread(
                    chat_contract::room(&left.room),
                    Some(root),
                ),
                message_id: format!("voice-{}-{suffix}", left.session),
                text,
            };
            let posting = cx
                .host()
                .ask::<Submit<conversations_contract::Contract>>(post);
            let current = self.call;
            cx.land(posting, move |view, posted, cx| {
                if let Err(refusal) = applied(posted) {
                    cx.log_refused("posting what an ended call left", &refusal);
                    let why = format!(
                        "the last call's asks weren't posted: {}",
                        sentence(&refusal)
                    );
                    view.problem(current, "Chat", why, cx);
                }
            })
            .detach();
        }
    }

    fn post_text(&mut self, text: String, suffix: &str, cx: &mut Context<Self>) {
        let (Some(room), Some(root), Some(session)) =
            (self.room.clone(), self.root, self.session.clone())
        else {
            return;
        };
        let post = conversations_contract::Op::PostText {
            at: conversations_contract::Address::in_thread(chat_contract::room(&room), Some(root)),
            message_id: format!("voice-{session}-{suffix}"),
            text,
        };
        let posting = cx
            .host()
            .ask::<Submit<conversations_contract::Contract>>(post);
        let call = self.call;
        cx.land(posting, move |view, posted, cx| {
            if let Err(refusal) = applied(posted) {
                cx.log_refused("posting the end of the call", &refusal);
                let why = format!("the call's ending wasn't posted: {}", sentence(&refusal));
                view.problem(call, "Chat", why, cx);
            }
        })
        .detach();
    }

    pub(crate) fn open_thread(&mut self, cx: &mut Context<Self>) {
        let (Some(room), Some(root)) = (self.room.clone(), self.root) else {
            return;
        };
        let root = root.to_string();
        if let Some(link) = ducklink::mint(&self.chain, chat_contract::PROGRAM, &[&room, &root]) {
            cx.host().open_link(&link);
        }
    }

    pub(crate) fn unfold(&mut self, at: usize, cx: &mut Context<Self>) {
        if !self.unfolded.remove(&at) {
            self.unfolded.insert(at);
        }
        cx.notify();
    }

    pub(crate) fn toggle_debug(&mut self, cx: &mut Context<Self>) {
        self.debug = !self.debug;
        self.timeline = None;
        cx.notify();
    }

    pub(crate) fn open_budget(&mut self, cx: &mut Context<Self>) {
        let now = self
            .spent
            .as_ref()
            .and_then(|spent| spent.budget_cents)
            .map(|cents| format!("{:.2}", cents as f64 / 100.))
            .unwrap_or_default();
        self.budget_field = Some(view::TextField::new(now));
        self.budget_problem = None;
        self.budgeting = true;
        cx.notify();
    }

    pub(crate) fn close_budget(&mut self, cx: &mut Context<Self>) {
        self.budgeting = false;
        self.budget_problem = None;
        cx.notify();
    }

    pub(crate) fn budget_field(&mut self) -> &view::TextField {
        self.budget_field
            .get_or_insert_with(|| view::TextField::new(""))
    }

    pub(crate) fn save_budget(&mut self, cx: &mut Context<Self>) {
        let typed = self
            .budget_field
            .as_ref()
            .map(|field| field.text())
            .unwrap_or_default();
        let cents = match budget_cents(&typed) {
            Ok(cents) => cents,
            Err(problem) => {
                self.budget_problem = Some(problem);
                return cx.notify();
            }
        };
        let saving = cx
            .host()
            .ask::<Submit<SpeechProgram>>(speech_contract::Op::SetBudget { cents });
        cx.land(saving, |view, saved, cx| match applied(saved) {
            Ok(()) => {
                view.budgeting = false;
                view.read_spent(cx);
                cx.notify();
            }
            Err(refusal) => {
                view.budget_problem = Some(sentence(&refusal));
                cx.notify();
            }
        })
        .detach();
    }

    pub(crate) fn jump_to_live(&mut self, cx: &mut Context<Self>) {
        if let Some((_, state)) = &self.timeline {
            state.set_follow_mode(FollowMode::Tail);
            state.scroll_to_end();
        }
        self.scrolled_up = false;
        cx.notify();
    }

    pub(crate) fn timeline_scrolled(&mut self, at_live: bool, cx: &mut Context<Self>) {
        let scrolled_up = !at_live;
        if self.scrolled_up != scrolled_up {
            self.scrolled_up = scrolled_up;
            cx.notify();
        }
    }

    pub(crate) fn timeline_state(&mut self, count: usize) -> view::ListState {
        match &mut self.timeline {
            Some((held, state)) => {
                let before = *held;
                match count.cmp(&before) {
                    std::cmp::Ordering::Greater => state.splice(before..before, count - before),
                    std::cmp::Ordering::Less => state.splice(count..before, 0),
                    std::cmp::Ordering::Equal => {}
                }
                *held = count;
                let last = count.saturating_sub(2)..count;
                state.remeasure_items(last);
                state.clone()
            }
            None => {
                let state = view::ListState::new(count, ListAlignment::Top, px(400.));
                state.set_follow_mode(FollowMode::Tail);
                state.scroll_to_end();
                self.timeline = Some((count, state.clone()));
                state
            }
        }
    }
}

pub fn budget_cents(typed: &str) -> Result<Option<u64>, String> {
    let typed = typed.trim().trim_start_matches('$').trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let dollars: f64 = typed
        .parse()
        .map_err(|_| format!("“{typed}” is not an amount in dollars, like 10 or 12.50"))?;
    let usable = dollars.is_finite() && dollars >= 0.;
    if !usable {
        return Err("The top-up is an amount of zero dollars or more.".to_owned());
    }
    Ok(Some((dollars * 100.).round() as u64))
}

pub fn phone_outputs(listed: &[AudioDevice]) -> Option<Outputs> {
    let of_kind = |kind: AudioKind| listed.iter().find(|device| device.kind == kind);
    let (speaker, earpiece) = (of_kind(AudioKind::Speaker)?, of_kind(AudioKind::Earpiece)?);
    let plays_on = [speaker, earpiece]
        .into_iter()
        .find(|device| device.default)
        .map(|device| device.kind);
    Some(Outputs {
        speaker: speaker.id.clone(),
        earpiece: earpiece.id.clone(),
        plays_on,
    })
}

fn paragraphs(row: &MsgRow) -> (String, String) {
    let blocks: Vec<String> = row
        .blocks
        .iter()
        .filter_map(|block| match block {
            conversations_contract::Block::Paragraph(spans) => {
                let text: String = spans.iter().map(|span| span.text.as_str()).collect();
                let said = !text.trim().is_empty();
                said.then(|| text.trim().to_owned())
            }
            _ => None,
        })
        .collect();
    match blocks.split_first() {
        Some((first, rest)) => (first.clone(), rest.join("\n\n")),
        None => (talk::first_paragraph(&row.text), String::new()),
    }
}

fn applied(submitted: Result<Submitted, Error>) -> Result<(), Error> {
    match submitted? {
        Submitted::Applied { .. } | Submitted::InDoubt { .. } => Ok(()),
        Submitted::Refused { refusal, .. } => Err(refusal),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn because(ended_on: Option<Error>) -> String {
    ended_on.map_or_else(String::new, |refusal| format!(": {}", sentence(&refusal)))
}

fn heard_on(
    call: u64,
) -> impl FnMut(&mut Voice, Result<VoiceItem, Error>, &mut Context<Voice>) + 'static {
    move |view, item, cx| {
        if view.call == call {
            view.heard(item, cx);
        }
    }
}

fn sentence(refusal: &Error) -> String {
    refusal.to_string()
}
