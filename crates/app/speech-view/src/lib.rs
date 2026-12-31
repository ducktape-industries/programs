//! Speech: a person talks to an agent through the speech program's model, the app's own microphone
//! and speaker on a WebRTC call (`voice.*`). This is the screen: whom to call, the language, the
//! budget. The call itself is `call.rs`'s, one value from Talk to the next Talk.

#[macro_use(as_is, say)]
extern crate view as _;

use std::cell::Ref;
use std::fmt::Display;
use std::rc::Rc;

use agents_trait::Whom;
use identity_role::Sort;
use messaging_trait::{Address, PageRequest, Places, Principal};
use resource_trait::{Resource, To};
use rooms_trait::direct;
use serde::{Deserialize, Serialize};
use speech_contract::Contract as SpeechProgram;
use view::accounts::{Accounts, Names, Read};
use view::methods::{
    FrameLayout, HostRoute, HostSession, KeyState, Session as HostSessionInfo, WatchKey,
};
use view::nobody::Nobody;
use view::prelude::*;
use view::{Ended, Paged};
use voice_agents_trait::Lent;

pub mod call;
mod heard;
mod orb;
pub mod talk;
#[cfg(test)]
mod tests;
mod ui;

use call::{Call, Told, With};

export_view!(Voice);

pub const CENTS_PER_MINUTE: u64 = 5;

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
            Language::Auto => say!(auto),
            Language::Korean => as_is!("한국어"),
            Language::English => say!(english),
        }
    }

    fn told(self) -> &'static str {
        match self {
            Language::Auto => as_is!("From now on, answer in the language the person speaks."),
            Language::Korean => as_is!("From now on, speak Korean."),
            Language::English => as_is!("From now on, speak English."),
        }
    }
}

/// What the speech program has billed, as the view shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spent {
    pub manages: bool,
    pub budget_cents: Option<u64>,
    pub billed_seconds: u64,
}

/// An agent the person may call: the direct room a call with it takes place in.
#[derive(Clone, Debug, PartialEq)]
pub struct Callable {
    pub room: String,
    pub agent: u64,
    pub name: String,
}

/// What a huddle's room says of a call with the agent picked, and of any call.
#[derive(Clone, Debug, PartialEq)]
struct HuddlesRoom {
    with: Option<u64>,
    barred: Option<String>,
    is_encrypted: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Budget {
    pub(crate) field: TextField,
    /// What the field opened on: left so, Save sends nothing.
    was: String,
    pub(crate) problem: Option<String>,
    #[serde(skip)]
    saving: Option<Rc<()>>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub account: Option<u64>,
    pub chain: String,
    #[serde(skip)]
    key: Option<KeyState>,
    pub room: Option<String>,
    pub huddle: Option<Lent>,
    pub with: Option<u64>,
    pub answers: Option<String>,
    #[serde(skip)]
    huddles_room: Reread<HuddlesRoom>,
    #[serde(skip)]
    rooms: Option<Paged<Callable, Voice>>,
    #[serde(skip)]
    accounts: Accounts,
    pub language: Language,
    pub debug: bool,
    pub spent: Option<Spent>,
    #[serde(skip)]
    spent_followed: Option<Task<()>>,
    budget: Option<Budget>,
    calls: u64,
    talking: Option<Entity<Call>>,
    #[serde(skip)]
    framed: bool,
    /// The agent just picked in a call is called once it is known to be let in.
    #[serde(skip)]
    calls_the_picked: bool,
    #[serde(skip)]
    telling: heard::Telling,
    #[serde(skip)]
    copied: view::design::Answers,
    /// The route of a link that names no room to call in, until the reader goes on.
    #[serde(skip)]
    nowhere: Option<String>,
}

impl View for Voice {
    const NAME: &'static str = crate::sentences::speech.english();
    const GROUP: &'static str = crate::sentences::more.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/audio-lines.svg";
    const TINT: Tint = Tint::Violet;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Voice,
        Capability::Live,
        Capability::Lane,
        Capability::Microphone,
        Capability::Link,
        Capability::Chain,
        Capability::Clipboard,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(300.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.accounts =
            Accounts::follow_then(cx, |view| &mut view.accounts, Self::hand_the_names_on);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.signed_in(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("this device's key", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.routed(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => {
                view.framed = framing.layout == FrameLayout::Fit;
                view.list_rooms(cx);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("the frame", &refusal),
        })
        .detach();
        self.follow_spent(cx);
        self.read_the_huddles_room(cx);
        if let Some(call) = self.talking.clone() {
            cx.subscribe(&call, Self::told).detach();
            let names = self.accounts.names().clone();
            call.update(cx, |call, cx| {
                call.attach(names, cx);
                call.finish(say!(this_screen_was_closed_or).to_owned(), cx);
            });
        }
    }
}

async fn spent(host: Host, account: Option<u64>) -> Result<Spent, Error> {
    let spent = host.query(speech_contract::ask::Spent);
    let manages = match account {
        Some(account) => {
            host.query(speech_contract::ask::Manages { account })
                .await?
        }
        None => false,
    };
    let spent = spent.await?;
    Ok(Spent {
        manages,
        budget_cents: spent.budget_cents,
        billed_seconds: spent.billed_seconds,
    })
}

pub fn route_parts(route: &str) -> (Option<String>, Option<String>) {
    let mut parts = route.split('/').filter(|part| !part.is_empty());
    let room = parts.next().map(str::to_owned);
    let room = room.filter(|room| direct::peers(room).is_some());
    let ring = parts.next().map(str::to_owned);
    (room, ring)
}

type Callables = (Vec<Callable>, Option<Vec<u8>>);

async fn callable(host: Host, me: u64, mut after: Option<Vec<u8>>) -> Result<Callables, Error> {
    loop {
        let directs = rooms_trait::ask::Directs {
            account: me,
            page: PageRequest { after, limit: None },
        };
        let directs = host.query(directs).await?;
        let mut others: Vec<u64> = (directs.items.iter())
            .filter_map(|room| direct::peer_of(room, me))
            .collect();
        others.sort_unstable();
        let agents = match others.is_empty() {
            true => Vec::new(),
            false => {
                host.query_all(|page| agents_trait::ask::Askable {
                    account: me,
                    of: Whom::These(others.clone()),
                    page,
                })
                .await?
            }
        };
        let agents: Vec<Callable> = (agents.into_iter())
            .map(|asked| Callable {
                room: direct::between(me, asked.agent),
                agent: asked.agent,
                name: asked.name,
            })
            .collect();
        let found = !agents.is_empty() || directs.next.is_none();
        if found {
            return Ok((agents, directs.next));
        }
        after = directs.next;
    }
}

/// Why `agent` can't answer in `room`, or `None` where it can.
async fn barred(host: Host, room: Resource, agent: u64) -> Result<Option<String>, Error> {
    let access = resource_trait::ask::Access {
        kind: room.kind.clone(),
        id: room.id.clone(),
    };
    if host.query_of(&room.program, access).await?.is_none() {
        return Ok(Some(say!(huddles_room_is_gone).to_owned()));
    }
    let admits = resource_trait::ask::Admits {
        kind: room.kind,
        id: room.id,
        to: To::Post,
        who: vec![Principal::Account(agent)],
    };
    let admitted = host.query_of(&room.program, admits).await?;
    let is_kept_out = admitted.is_empty();
    Ok(is_kept_out.then(|| say!(only_this_rooms_members_post).to_owned()))
}

async fn huddles_room(
    host: Host,
    channel: String,
    with: Option<u64>,
) -> Result<HuddlesRoom, Error> {
    let keeper = host.seat(rooms_trait::NAME).await?;
    let room = rooms_trait::room(&keeper, &channel);
    let head = messaging_trait::ask::Heads {
        of: Places::one(Address::of(room.clone())),
        page: PageRequest::first(1),
    };
    let head = (host.query(head).await?.items.first()).and_then(|head| head.read());
    let is_encrypted = head.and_then(|head| head.sealed).unwrap_or(false);
    let barred = match with {
        Some(agent) => barred(host, room, agent).await?,
        None => None,
    };
    Ok(HuddlesRoom {
        with,
        barred,
        is_encrypted,
    })
}

fn called(names: &Names, account: u64) -> String {
    let name = names.name(&view::accounts::Principal::Account(account));
    name.map_or_else(|| say!(account_account, account), str::to_owned)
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
        let before = std::mem::replace(&mut self.account, session.account);
        if before != self.account {
            self.rooms = None;
            self.follow_spent(cx);
        }
        self.chain = session.chain_id;
        self.list_rooms(cx);
        cx.notify();
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        self.nowhere = None;
        if let Some(huddle) = Lent::read(route) {
            let is_another = self.huddle.as_ref() != Some(&huddle);
            self.room = Some(huddle.channel.clone());
            self.huddle = Some(huddle);
            self.answers = None;
            if is_another {
                self.with = None;
                self.huddles_room = Reread::default();
                self.read_the_huddles_room(cx);
            }
            self.list_rooms(cx);
            cx.notify();
            return;
        }
        let (room, ring) = route_parts(route);
        if room.is_some() {
            self.huddle = None;
            self.with = None;
            self.huddles_room = Reread::default();
            self.room = room;
            self.answers = ring;
            self.list_rooms(cx);
        } else if !route.is_empty() {
            self.nowhere = Some(route.to_owned());
        }
        cx.notify();
    }

    pub(crate) fn in_a_call(&self) -> bool {
        self.framed && self.huddle.is_some()
    }

    pub fn other(&self) -> Option<u64> {
        if self.huddle.is_some() {
            return self.with;
        }
        let me = self.account?;
        direct::peer_of(self.room.as_deref()?, me)
    }

    pub fn picked(&self) -> bool {
        match self.huddle {
            Some(_) => self.with.is_some(),
            None => self.room.is_some(),
        }
    }

    fn hand_the_names_on(&mut self, cx: &mut Context<Self>) {
        let names = self.accounts.names().clone();
        self.on_call(cx, |call, _| call.learn(names));
    }

    pub(crate) fn name(&self, account: u64) -> String {
        called(self.accounts.names(), account)
    }

    pub(crate) fn is_agent(&self, account: u64) -> Option<bool> {
        let names = self.accounts.names();
        match names.read(account) {
            Read::Coming => None,
            Read::Nobody => Some(false),
            Read::Is(_) => {
                let kind = names.kind(&Principal::Account(account));
                Some(kind.map(Sort::of) == Some(Sort::Agent))
            }
        }
    }

    pub fn agent_name(&self) -> String {
        let other = self.other();
        other.map_or_else(|| say!(agent).to_owned(), |other| self.name(other))
    }

    fn list_rooms(&mut self, cx: &mut Context<Self>) {
        let me = self.account.filter(|_| !self.picked() || self.in_a_call());
        let Some(me) = me else {
            self.rooms = None;
            return;
        };
        if self.rooms.is_none() {
            let read = move |reading: &Reading, after| {
                let host = reading.host();
                async move {
                    let read = callable(host.clone(), me, after).await;
                    if let Err(refusal) = &read {
                        log(&host, "the rooms to call", refusal);
                    }
                    read
                }
            };
            self.rooms = Some(Paged::new(read, |view| view.rooms.as_mut(), cx));
        }
    }

    pub(crate) fn nobody(&self) -> Option<Nobody> {
        Nobody::of(&self.chain, self.account, self.key.as_ref())
    }

    pub(crate) fn rooms(&self) -> Option<&Paged<Callable, Voice>> {
        self.rooms.as_ref()
    }

    pub(crate) fn more_rooms(&mut self, cx: &mut Context<Self>) {
        if let Some(rooms) = &mut self.rooms {
            rooms.more(cx);
        }
    }

    pub(crate) fn unread(&self) -> Option<&Error> {
        match &self.rooms {
            Some(rooms) => rooms.failed().or(rooms.refused()),
            None => self.accounts.refused(),
        }
    }

    pub(crate) fn unread_words(&self) -> Option<String> {
        let why = design::sentence(self.unread()?);
        Some(say!(couldnt_read_who_these_rooms, why))
    }

    pub(crate) fn mute(&mut self, cx: &mut Context<Self>) {
        self.on_call(cx, Call::mute);
        let is_muted = self.shown().is_some_and(|call| call.muted);
        self.telling.results.say(match is_muted {
            true => say!(muted),
            false => say!(unmuted),
        });
        cx.notify();
    }

    fn follow_spent(&mut self, cx: &mut Context<Self>) {
        let spent = cx.keep(
            |view, reading| spent(reading.host(), view.account),
            |view, spent, cx| match spent {
                Ok(spent) => {
                    view.spent = Some(spent);
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("speech's spending", &refusal),
            },
        );
        self.spent_followed = Some(spent);
    }

    pub fn owns_budget(&self) -> bool {
        self.spent.as_ref().is_some_and(|spent| spent.manages)
    }

    pub fn spent_cents(&self) -> Option<f64> {
        let spent = self.spent.as_ref()?;
        Some(spent.billed_seconds as f64 * CENTS_PER_MINUTE as f64 / 60.)
    }

    pub(crate) fn choose(&mut self, room: String, cx: &mut Context<Self>) {
        self.nowhere = None;
        if self.huddle.is_some() {
            self.with = self
                .account
                .and_then(|me| rooms_trait::direct::peer_of(&room, me));
            self.huddles_room = self.huddles_room.set_aside();
            self.calls_the_picked = self.in_a_call();
            self.list_rooms(cx);
            self.read_the_huddles_room(cx);
            cx.notify();
            return;
        }
        self.room = Some(room);
        self.answers = None;
        self.list_rooms(cx);
        cx.notify();
    }

    fn read_the_huddles_room(&mut self, cx: &mut Context<Self>) {
        let Some(huddle) = self.huddle.clone() else {
            return;
        };
        let with = self.with;
        cx.reread_then(
            self,
            |view| &mut view.huddles_room,
            move |_, reading| huddles_room(reading.host(), huddle.channel, with),
            Self::read_the_huddles_room,
            Self::huddles_room_landed,
        );
    }

    fn huddles_room_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.huddles_room.failed().or(self.huddles_room.refused()) {
            cx.log_refused("who may post in the huddle's room", refusal);
        }
        self.call_the_picked(cx);
    }

    fn read_for_the_picked(&self) -> Option<&HuddlesRoom> {
        let read = self.huddles_room.ready();
        read.filter(|room| room.with == self.with)
    }

    fn is_written_apart(&self) -> bool {
        let is_direct = (self.room.as_deref()).is_some_and(direct::is_direct);
        let is_encrypted = (self.huddles_room.ready()).is_some_and(|room| room.is_encrypted);
        is_direct || is_encrypted
    }

    fn call_the_picked(&mut self, cx: &mut Context<Self>) {
        let picked_to_call = std::mem::take(&mut self.calls_the_picked);
        let let_in = (self.read_for_the_picked()).is_some_and(|room| room.barred.is_none());
        if picked_to_call && let_in {
            self.start(cx);
        }
    }

    pub fn barred_words(&self) -> Option<String> {
        let unread = self.huddles_room.failed().or(self.huddles_room.refused());
        match (self.read_for_the_picked(), unread) {
            (Some(room), _) => {
                let why = room.barred.as_ref()?;
                Some(say!(
                    agent_name_cant_answer_here_why,
                    agent_name = self.agent_name(),
                    why
                ))
            }
            (None, Some(refusal)) => {
                let why = design::sentence(refusal);
                Some(say!(couldnt_read_who_may_post, why))
            }
            (None, None) => None,
        }
    }

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        match &mut self.rooms {
            Some(rooms) => rooms.reread(cx),
            None => self.accounts.ask_again(),
        }
        cx.notify();
    }

    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        let ongoing = (self.talking.as_ref()).is_some_and(|call| call.read(Call::ongoing));
        let picked = (self.account, self.other(), self.room.clone());
        let (false, (Some(me), Some(agent), Some(room))) = (ongoing, picked) else {
            return;
        };
        let is_room_unread = self.huddle.is_some() && self.read_for_the_picked().is_none();
        if is_room_unread {
            self.calls_the_picked = true;
            return;
        }
        let with = With {
            me,
            agent,
            room,
            huddle: self.huddle.clone(),
            ring: self.answers.clone(),
            framed: self.in_a_call(),
            is_written_apart: self.is_written_apart(),
        };
        self.calls += 1;
        let (number, language) = (self.calls, self.language);
        let names = self.accounts.names().clone();
        let call = cx.new(|cx| Call::open(number, with, language, names, cx));
        cx.subscribe(&call, Self::told).detach();
        self.talking = Some(call);
        cx.notify();
    }

    fn told(&mut self, call: Entity<Call>, told: &Told, cx: &mut Context<Self>) {
        let is_the_last = self.talking.as_ref() == Some(&call);
        match told {
            Told::Closed if is_the_last => cx.host().farewell::<SpeechProgram>(None),
            Told::Unposted(why) if !is_the_last => {
                let why = say!(last_calls_asks_may_not, why);
                self.on_call(cx, |call, cx| call.problem(say!(chat), why, cx));
            }
            Told::Closed | Told::Unposted(_) => {}
        }
    }

    pub(crate) fn on_call(
        &mut self,
        cx: &mut Context<Self>,
        act: impl FnOnce(&mut Call, &mut Context<Call>),
    ) {
        if let Some(call) = self.talking.clone() {
            call.update(cx, act);
        }
    }

    /// The call on screen: the one going on, whatever was picked since, else the last one while whom
    /// it was with is still who is picked.
    pub(crate) fn shown(&self) -> Option<Ref<'_, Call>> {
        let call = self.talking.as_ref()?.get();
        let is_with_the_picked = self.room.as_ref() == Some(&call.with.room)
            && self.other() == Some(call.with.agent)
            && self.huddle == call.with.huddle;
        (call.ongoing() || is_with_the_picked).then_some(call)
    }

    pub(crate) fn pick_language(&mut self, language: Language, cx: &mut Context<Self>) {
        if self.language == language {
            return;
        }
        self.language = language;
        self.on_call(cx, |call, cx| call.speak(language, cx));
        cx.notify();
    }

    pub(crate) fn thread_link(&self) -> Option<String> {
        let call = self.shown()?;
        let thread = call.thread.as_ref()?;
        if call.with.is_written_apart {
            return view::talk::link_to(&self.chain, call.posts_to(), thread, None);
        }
        let room = &thread.resource;
        let root = thread.thread()?.to_string();
        ducklink::mint(&self.chain, &room.program, &[&room.id, &root])
    }

    pub(crate) fn who_can_read_a_call(&self, call: Option<&Call>) -> Option<&'static str> {
        let is_written_apart = match call.filter(|call| call.ongoing()) {
            Some(call) => call.with.is_written_apart,
            None => self.is_written_apart(),
        };
        is_written_apart.then(|| say!(asks_and_answers_arent_encrypted))
    }

    pub(crate) fn open_thread(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.thread_link() {
            cx.host().open_link(&link);
        }
    }

    pub(crate) fn toggle_debug(&mut self, cx: &mut Context<Self>) {
        self.debug = !self.debug;
        self.on_call(cx, Call::relay);
        cx.notify();
    }

    pub(crate) fn open_budget(&mut self, cx: &mut Context<Self>) {
        let now = self
            .spent
            .as_ref()
            .and_then(|spent| spent.budget_cents)
            .map(|cents| format!("{:.2}", cents as f64 / 100.))
            .unwrap_or_default();
        self.budget = Some(Budget {
            field: TextField::new(now.clone()),
            was: now,
            ..Budget::default()
        });
        cx.notify();
    }

    pub(crate) fn close_budget(&mut self, cx: &mut Context<Self>) {
        self.budget = None;
        cx.notify();
    }

    pub(crate) fn save_budget(&mut self, cx: &mut Context<Self>) {
        let Some(budget) = &mut self.budget else {
            return;
        };
        let untouched = budget.field.text() == budget.was;
        if untouched {
            return self.close_budget(cx);
        }
        let cents = match budget_cents(&budget.field.text()) {
            Ok(cents) => cents,
            Err(problem) => {
                budget.problem = Some(problem);
                return cx.notify();
            }
        };
        let saving = Rc::new(());
        budget.saving = Some(saving.clone());
        let host = cx.host();
        let sent = host.ask::<Submit<SpeechProgram>>(speech_contract::Op::SetBudget { cents });
        cx.spawn(async move |view, cx| {
            let saved = host.ended(speech_contract::PROGRAM, sent.await).await;
            let _ = view.update(cx, |view, cx| view.budget_saved(&saving, &saved, cx));
        })
        .detach();
    }

    fn budget_saved(&mut self, saving: &Rc<()>, saved: &Ended, cx: &mut Context<Self>) {
        let why = why_not(&cx.host(), say!(the_budget), saved);
        let waits = |budget: &Budget| {
            let out = budget.saving.as_ref();
            out.is_some_and(|out| Rc::ptr_eq(out, saving))
        };
        if !self.budget.as_ref().is_some_and(waits) {
            return;
        }
        match (why, &mut self.budget) {
            (Some(why), Some(budget)) => budget.problem = Some(design::capital(&why)),
            (_, budget) => {
                *budget = None;
                self.telling.results.say(say!(budget_saved));
            }
        }
        cx.notify();
    }
}

pub fn budget_cents(typed: &str) -> Result<Option<u64>, String> {
    let typed = typed.trim().trim_start_matches('$').trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let dollars: f64 = typed
        .parse()
        .map_err(|_| say!(typed_is_not_amount_in, typed))?;
    let usable = dollars.is_finite() && dollars >= 0.;
    if !usable {
        return Err(say!(top_up_is_amount_of).to_owned());
    }
    Ok(Some((dollars * 100.).round() as u64))
}

fn log(host: &Host, what: &str, why: impl Display) {
    host.log(format!("{}: {what}: {why}", Voice::NAME));
}

fn failed(host: &Host, what: &str, why: &str) -> String {
    log(host, what, why);
    why.to_owned()
}

fn refused(host: &Host, what: &str, refusal: &Error) -> String {
    log(host, what, refusal);
    design::sentence(refusal)
}

fn why_not(host: &Host, what: &str, ended: &Ended) -> Option<String> {
    match ended {
        Ended::Applied(_) => None,
        Ended::Refused(refusal) | Ended::Unsent(refusal) => Some(refused(host, what, refusal)),
        Ended::Lost => Some(failed(host, what, say!(network_didnt_take_it_in))),
        Ended::Unknown => {
            let why = say!(no_answer_came_back_so);
            Some(failed(host, what, why))
        }
    }
}

view::sentences!();
