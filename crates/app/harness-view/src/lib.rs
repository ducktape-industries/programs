//! Agents: harness's agents and how each worked: what they work on (`work`), how far each
//! conversation has come (`record`) and every step of one (`talk`), an agent's setup, the first team
//! (`team`). `read` reads, `ui` draws, `look` sets apart the views built on this; `card` is a
//! conversation in a link's card.

#[macro_use(say)]
extern crate view as _;

mod card;
mod context;
mod create;
mod day;
mod detail;
mod entries;
mod external;
mod forming;
mod frames;
mod groups;
mod holds;
mod hours;
mod lately;
mod links;
mod look;
mod moments;
mod news;
mod offers;
mod page;
mod pieces;
mod places;
mod policies;
mod problem;
mod prompts;
mod read;
mod record;
mod results;
mod roll;
mod run;
mod said;
mod sends;
mod setup;
mod shelves;
mod slot;
mod spoken;
mod stats;
mod steps;
mod talk;
mod team;
mod tokens;
mod told;
mod turns;
mod ui;
mod unfolded;
mod unseen;
mod usage;
mod waits;
mod walked;
mod way;
mod words;
mod work;

use std::collections::BTreeSet;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Names};
use view::faces::Faces;
use view::labels::Standings;
use view::methods::ClipboardWrite;
use view::prelude::*;
use view::renamed::Renames;

use create::{Draft, EDIT_PLACE, NEW_PLACE};
use detail::Detailed;
use fence_view::Fences;
use harness_contract::{AI_ACCOUNTS as ACCOUNTS, Asking};
use identity_role::Change;
use identity_role::act::{Pause, RevokeMany, SetAccount, SetName};
pub use look::Look;
use offers::Offers;
use roll::Roll;
use sends::{Act, Sent, Undone};
use setup::SetupDraft;
use talk::{Beside, Talk};
use told::{Told, tell};
use ui::model_pick::Picked;
use words::{Called, name_alone};
use working_view::{Kinds, Waits};

#[derive(Default, Serialize, Deserialize)]
pub struct Agents {
    #[serde(skip)]
    external: external::Form,
    screen: Screen,
    /// The tab the pages over it were opened from, where Back from them leads.
    #[serde(default)]
    home: Screen,
    #[serde(skip)]
    look: Look,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    opened_from: Option<u64>,
    #[serde(skip)]
    on_page: page::OnPage,
    #[serde(skip)]
    roll: Told<Roll>,
    #[serde(skip)]
    work: Told<work::State>,
    #[serde(skip)]
    one_agents_work: Told<work::State>,
    #[serde(skip)]
    day: Told<day::State>,
    #[serde(skip)]
    waits: Told<Waits>,
    /// Whose move it is at the newest work each listed agent's calls started.
    #[serde(skip)]
    whose_move: Told<Standings>,
    #[serde(skip)]
    record: Told<record::State>,
    #[serde(skip)]
    fences: Fences,
    #[serde(skip)]
    states: design::Moves<u64, State>,
    #[serde(skip)]
    dozes: design::Moves<u64, bool>,
    #[serde(skip)]
    desktop: bool,
    draft: Draft,
    #[serde(default)]
    prompts: prompts::Prompts,
    #[serde(default)]
    team: team::State,
    #[serde(default)]
    setup_draft: SetupDraft,
    arming: Option<Arm>,
    #[serde(default)]
    rename: TextField,
    /// The name the rename opened with.
    #[serde(default)]
    named: String,
    /// Whether a rename was sent for with no name in its field.
    #[serde(skip)]
    is_unnamed: bool,
    #[serde(skip)]
    menu: Option<AgentMenu>,
    #[serde(skip)]
    walked: Told<walked::Walked>,
    #[serde(skip)]
    keys: design::KeysOwed<walked::Turned>,
    #[serde(skip)]
    done: unseen::Done,
    #[serde(skip)]
    told: design::Told,
    #[serde(skip)]
    told_of_an_answer: design::Told,
    open: BTreeSet<String>,
    sheet: Option<Sheet>,
    #[serde(skip)]
    payload: Option<ui::payload::Opened>,
    #[serde(skip)]
    me: Option<u64>,
    /// Whether the host said who reads, if anyone.
    #[serde(skip)]
    is_seated: bool,
    #[serde(skip)]
    now_when_seated: bool,
    #[serde(skip)]
    chain: String,
    /// The program that keeps the network's files, for the links to them.
    #[serde(default)]
    files: view::Seat,
    #[serde(skip)]
    account_editor: view::Seat,
    /// The program that keeps the network's rooms, for the links to them.
    #[serde(default)]
    keeps_rooms: view::Seat,
    /// The program that asks models for the network's agents, for the links to its accounts.
    #[serde(default)]
    models: view::Seat,
    #[serde(skip)]
    account_glance: view::labels::Glances,
    #[serde(skip)]
    account_path: Vec<String>,
    #[serde(skip)]
    account_visit: u64,
    /// What each program keeps, by the roles filled here.
    #[serde(skip)]
    kinds: Reread<Kinds>,
    /// Each id a program ran under before, for places that keep one.
    #[serde(skip)]
    renames: Reread<Rc<Renames>>,
    #[serde(skip)]
    detail: Told<Detailed>,
    #[serde(default)]
    usage: Told<usage::State>,
    #[serde(default)]
    stats: Told<stats::State>,
    #[serde(skip)]
    offers: Told<Offers>,
    #[serde(skip)]
    talk: Option<Entity<Talk>>,
    /// A frame of its context, on its way to being opened beside it.
    #[serde(skip)]
    opening: Option<Task<()>>,
    #[serde(skip)]
    notice: Option<String>,
    #[serde(skip)]
    answers: design::Answers,
    #[serde(skip)]
    acting: Option<Act>,
    #[serde(skip)]
    routing: Option<Task<()>>,
    #[serde(skip)]
    arriving: Option<Arriving>,
    /// Where the link opened last led, once it is looked up.
    #[serde(skip)]
    led: Option<Led>,
    // what chat calls each room the reads came upon this session, as `rooms` says it
    #[serde(skip)]
    called: read::RoomNames,
    #[serde(skip)]
    rooms: read::Rooms,
    #[serde(skip)]
    naming: Option<Task<()>>,
    // the newest head's time, which no screen draws: each subject keeps the time its words are of
    #[serde(skip)]
    now: u64,
    #[serde(skip)]
    settles: bool,
    #[serde(skip)]
    conversations_policy: policy_view::Held,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
    /// Whether the host said what frames it, and whether a link's card does.
    #[serde(skip)]
    framing_heard: bool,
    #[serde(skip)]
    in_a_card: bool,
    #[serde(skip)]
    card: view::CardOpens,
}

/// A link under a finger whose screen is still looked up, or why it leads nowhere.
pub(crate) struct Arriving {
    route: String,
    pub(crate) nowhere: Loadable<String>,
}

pub(crate) enum Led {
    To(Screen),
    Now(String),
    Nowhere(String),
}

const TEAM_PLACE: &str = "team";
const THREAD_PLACE: &str = "thread/";
const STEPS_PLACE: &str = "steps/";
const PART_PLACE: &str = "part/";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Screen {
    #[default]
    #[serde(alias = "Work")]
    List,
    Create,
    Team,
    Agent(u64),
    Thread(u64),
    Part(u64, Part),
    Usage(u64),
    Stats,
    Subject,
    Accounts,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Part {
    Model,
    File,
    Prompt,
}

impl Part {
    const ALL: [Part; 3] = [Part::Model, Part::File, Part::Prompt];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Part::Model => "model",
            Part::File => "file",
            Part::Prompt => "prompt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sheet {
    Agent,
    Thread,
    Record,
}

impl Screen {
    fn part_at(place: &str) -> Option<Screen> {
        let (agent, word) = place.strip_prefix(PART_PLACE)?.split_once('/')?;
        let part = Part::ALL.into_iter().find(|part| part.word() == word)?;
        Some(Screen::Part(agent.parse().ok()?, part))
    }

    fn agent(self) -> Option<u64> {
        match self {
            Screen::Agent(agent) | Screen::Part(agent, _) => Some(agent),
            _ => None,
        }
    }

    fn thread(self) -> Option<u64> {
        match self {
            Screen::Thread(thread) | Screen::Usage(thread) => Some(thread),
            _ => None,
        }
    }

    pub(crate) fn is_a_tab(self) -> bool {
        matches!(self, Screen::List | Screen::Stats | Screen::Accounts)
    }

    fn is_beside_the_agents(self) -> bool {
        matches!(
            self,
            Screen::Stats
                | Screen::Accounts
                | Screen::Subject
                | Screen::Thread(_)
                | Screen::Usage(_)
                | Screen::Agent(_)
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Arm {
    Remove(u64),
    Close(u64),
    Rename(u64),
    Suspend(u64),
    Resume(u64),
    Revoke(u64),
}

impl Arm {
    fn first_stop(self) -> Option<&'static str> {
        match self {
            Arm::Rename(_) => Some("agent-rename-name"),
            Arm::Close(_) => Some("thread-close-cancel"),
            Arm::Remove(_) | Arm::Suspend(_) | Arm::Resume(_) | Arm::Revoke(_) => None,
        }
    }

    fn armed_by(self) -> Option<&'static str> {
        match self {
            Arm::Rename(_) => Some("agent-rename"),
            Arm::Close(_) => Some("thread-close"),
            Arm::Remove(_) | Arm::Suspend(_) | Arm::Resume(_) | Arm::Revoke(_) => None,
        }
    }
}

pub(crate) const AGENT_MENU: &str = "agent-menu";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AgentMenu {
    pub agent: u64,
    pub at: Option<Bounds<Pixels>>,
    pub active: usize,
}

pub(crate) fn standing_toggle(
    agent: u64,
    standing: identity_role::Standing,
) -> (&'static str, &'static str, Arm) {
    match standing {
        identity_role::Standing::Suspended => ("resume", say!(resume), Arm::Resume(agent)),
        identity_role::Standing::Active | identity_role::Standing::Revoked => {
            ("suspend", say!(suspend), Arm::Suspend(agent))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Idle,
    External,
    Working,
    Stuck,
    Unserved,
    Unconfigured,
    Suspended,
    Revoked,
}

pub(crate) fn log_refused(host: &Host, what: &str, refusal: &Error) {
    host.log(format!("{}: {what} refused: {refusal}", Agents::NAME));
}

pub(crate) fn agent_state(card: &read::Card) -> State {
    match card.setup.standing {
        identity_role::Standing::Suspended => return State::Suspended,
        identity_role::Standing::Revoked => return State::Revoked,
        identity_role::Standing::Active => {}
    }
    if crate::words::names_no_provider(&card.setup.configured) {
        return State::Unconfigured;
    }
    if card.unserved().is_some() && !card.goes_on() {
        return State::Unserved;
    }
    let working = !card.at_work.is_empty();
    let (goes_on, stopped): (Vec<_>, Vec<_>) =
        card.failing.iter().partition(|failing| failing.goes_on);
    match (!stopped.is_empty(), working || !goes_on.is_empty()) {
        (true, _) => State::Stuck,
        (false, true) => State::Working,
        (false, false) if !words::runs_here(&card.setup.configured) => State::External,
        (false, false) => State::Idle,
    }
}

impl Agents {
    /// What an agent's face wears by now, the same on every page that shows it: `at` is its place in
    /// a list that dozes off as it opens.
    pub(crate) fn at_work(
        &self,
        card: &read::Card,
        at: Option<usize>,
        cx: &App,
    ) -> (Option<design::Rim>, Option<design::Stirs>) {
        if !lately::stands(card) {
            return (None, None);
        }
        let state = agent_state(card);
        let moved = self.states.row(card.setup.agent, state, cx);
        let from = moved.as_ref().map(|moved| moved.from);
        match state {
            State::Working => {
                let rim = match runs_a_tool(card) {
                    true => design::Rim::Runs,
                    false => design::Rim::Thinks,
                };
                let called = from == Some(State::Idle);
                (Some(rim), Some(design::Stirs::AtWork { called }))
            }
            State::Idle if self.asks_a_person(card) => {
                (Some(design::Rim::AsksAPerson), Some(design::Stirs::Asking))
            }
            State::Idle => match moved.filter(|moved| moved.from == State::Working) {
                Some(finished) => (
                    Some(design::Rim::Finished(finished.times)),
                    Some(design::Stirs::Finished),
                ),
                None => {
                    let agent = card.setup.agent;
                    let nods_off = at.and_then(|at| self.dozes_as_the_list_opens(agent, at, cx));
                    (None, Some(design::Stirs::Asleep { nods_off }))
                }
            },
            State::Stuck | State::Unserved => (None, Some(design::Stirs::Stuck)),
            State::Suspended => (None, Some(design::Stirs::Asleep { nods_off: None })),
            State::External | State::Unconfigured | State::Revoked => (None, None),
        }
    }
}

impl Agents {
    pub(crate) fn kinds(&self) -> &Kinds {
        Kinds::now(&self.kinds)
    }

    fn asks_a_person(&self, card: &read::Card) -> bool {
        let (names, whose_move) = (self.accounts.names(), self.whose_move.as_ref());
        whose_move.is_some_and(|whose_move| work::waits_for_a_person(card, names, whose_move))
    }

    fn dozes_as_the_list_opens(&self, agent: u64, at: usize, cx: &App) -> Option<u32> {
        let turn = design::nods_off_in_turn(at);
        let came_up_later = self.dozes.row(agent, turn.is_some(), cx).is_some();
        turn.filter(|_| !came_up_later)
    }
}

fn runs_a_tool(card: &read::Card) -> bool {
    let mut asking = card.asking.iter();
    let mut at_work = card.at_work.iter();
    asking.any(|said| said.thread.asking == Asking::Running)
        || at_work.any(|one| matches!(one.does, Some(working_view::Doing::Tool { .. })))
}

impl View for Agents {
    const NAME: &'static str = crate::sentences::agents.english();
    const ORDER: Option<u32> = Some(2);
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/bot.svg";
    const TINT: Tint = Tint::Violet;
    const PLACES: &'static [view::Place] = &[
        view::Place {
            route: stats::ROUTE,
            icon: "icons/chart-column.svg",
            name: crate::sentences::stats.english(),
        },
        view::Place {
            route: ACCOUNTS,
            icon: "icons/key-round.svg",
            name: crate::sentences::ai_accounts.english(),
        },
    ];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Chain,
        Capability::Clipboard,
        Capability::Blob,
        Capability::Store,
        Capability::Lane,
        // what was refused goes by itself once it was read
        Capability::Clock,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.desktop = !window.touch();
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.fences = Fences::new(cx);
        self.begin(cx);
        cx.observe_self(|view, window, cx| {
            view.settle(cx);
            view.follow_the_turn(window, cx);
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| {
            if !std::mem::replace(&mut view.is_seated, true) {
                cx.notify();
            }
            match session {
                Ok(session) => view.seated(session, cx),
                Err(refusal) => cx.log_refused("the session", &refusal),
            }
            if std::mem::take(&mut view.now_when_seated) {
                view.open_now(cx);
            }
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.hear(hosted, |_, _, _| {}).detach();
        cx.follow_seat(
            self,
            abi::role::PROGRAMS,
            |view| &mut view.account_editor,
            |_, _| {},
        );
        cx.follow_seat(self, files_trait::NAME, |view| &mut view.files, |_, _| {});
        cx.follow_seat(
            self,
            rooms_trait::NAME,
            |view| &mut view.keeps_rooms,
            |_, _| {},
        );
        cx.follow_seat(
            self,
            harness_provider_trait::NAME,
            |view| &mut view.models,
            |_, _| {},
        );
        Kinds::follow(self, |view| &mut view.kinds, cx, |_, _| {});
        self.read_renames(cx);
        view::unsent::Records::follow(cx);
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(place, cx),
        );
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.open_route(&route, cx);
            }
            Err(refusal) => {
                let why = design::sentence(&refusal);
                view.leads_nowhere(say!(couldnt_follow_link_why, why), cx);
            }
        })
        .detach();
        self.hear_what_frames_it(cx);
        cx.follow::<view::methods::WatchItemAsks>((), |_, ask, cx| match ask {
            Ok(ask) => {
                let item = links::item_of(&ask.route);
                let answer = view::methods::ItemIs { ask: ask.ask, item };
                cx.host().notify::<view::methods::AnswerItem>(answer);
            }
            Err(refused) if refused.code == view::methods::refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.ticked(head.time, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        self.read_screen(cx);
        self.settle(cx);
    }
}

impl Render for Agents {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ladder = &window.ladder();
        if let Some(card) = self.in_its_card(ladder, cx) {
            return card;
        }
        if let Some(Led::Now(link)) = &self.led {
            return view::embed("agents-now", link.clone())
                .size_full()
                .shares_layer()
                .into_any_element();
        }
        match self.desktop {
            true => ui::render(self, ladder, cx),
            false => ui::phone::render(self, ladder, cx),
        }
    }
}

impl Agents {
    /// Makes each subject the view reads by, once, and again only on another network.
    fn begin(&mut self, cx: &mut Context<Self>) {
        self.naming = Some(cx.heed(&self.rooms, Self::hear_rooms));
        let (rooms, tip, look) = (self.rooms.clone(), self.now, self.look);
        let usage = self.usage.take();
        let usage = usage.unwrap_or_else(|| cx.new(|_| usage::State::default()));
        let stats = self.stats.take();
        let stats = stats.unwrap_or_else(|| cx.new(|_| stats::State::default()));
        let offers = cx.new(|_| Offers::default());
        let waits = cx.new(|_| Waits::default());
        self.waits = Some(waits);
        self.whose_move = Some(cx.new(|_| Standings::default()));
        let roll = cx.new(|cx| Roll::of(rooms.clone(), tip, self.me, cx));
        usage.update(cx, |usage, _| usage.worn(look));
        let walked = cx.new(|_| walked::Walked::default());
        stats.update(cx, |stats, _| stats.begins(rooms.clone(), walked.clone()));
        cx.observe(&usage, |view, _, cx| view.settle_soon(cx))
            .detach();
        cx.observe(&offers, |view, _, cx| view.settle_soon(cx))
            .detach();
        cx.subscribe(&stats, |view, _, wants, cx| view.stats_want(wants, cx))
            .detach();
        cx.subscribe(&roll, |view, _, _: &roll::Moved, cx| view.settle_soon(cx))
            .detach();
        Self::pays_as_it_lands(&usage, cx);
        Self::pays_as_it_lands(&stats, cx);
        Self::pays_as_it_lands(&roll, cx);
        self.usage = Some(usage);
        self.stats = Some(stats);
        self.walked = Some(walked);
        self.offers = Some(offers);
        self.roll = Some(roll);
        let detail = cx.new(|_| Detailed::of(rooms));
        cx.observe(&detail, |view, _, cx| view.settle_soon(cx))
            .detach();
        Self::pays_as_it_lands(&detail, cx);
        self.detail = Some(detail);
        self.begin_the_work(cx);
    }

    pub(crate) fn pays_as_it_lands<T: 'static>(subject: &Entity<T>, cx: &mut Context<Self>) {
        cx.observe(subject, |view, _, cx| {
            if view.keys.to().is_some() {
                cx.notify();
            }
        })
        .detach();
    }

    /// The day's work and what was asked are named as this reader may see them.
    fn begin_the_work(&mut self, cx: &mut Context<Self>) {
        let (rooms, tip) = (self.rooms.clone(), self.now);
        self.day = Some(cx.new(|_| day::State::default()));
        self.work = Some(Self::hear_the_work(work::State::everyones(rooms), cx));
        self.one_agents_work = None;
        let record = cx.new(|_| record::State::at(tip));
        cx.observe(&record, |view, _, cx| {
            view.settle_people(cx);
            view.settle_given(cx);
            view.settle_waits(cx);
            view.settle_title(cx);
            view.settle_card(cx);
        })
        .detach();
        Self::pays_as_it_lands(&record, cx);
        self.record = Some(record);
    }

    fn seated(&mut self, session: view::methods::Session, cx: &mut Context<Self>) {
        let is_another_reader = self.me != session.account;
        let is_another_network = self.chain != session.chain_id;
        let stays = !is_another_reader && !is_another_network;
        if stays {
            return;
        }
        let leaves_one = is_another_network && !self.chain.is_empty();
        self.external = external::Form::default();
        self.menu = None;
        self.sheet = None;
        self.acting = None;
        self.arming = None;
        self.notice = None;
        self.me = session.account;
        self.chain = session.chain_id;
        match leaves_one {
            true => self.leave(cx),
            false if is_another_reader => {
                let reader = self.me;
                tell(&self.roll, cx, |roll, cx| roll.read_by(reader, cx));
                self.begin_the_work(cx);
            }
            false => {}
        }
        self.read_screen(cx);
        cx.notify();
    }

    /// Nothing one network answered is shown of the next.
    fn leave(&mut self, cx: &mut Context<Self>) {
        self.routing = None;
        self.led = None;
        self.rooms = read::Rooms::default();
        self.called = read::RoomNames::default();
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        self.usage = None;
        let picked = self.stats().as_picked();
        self.stats = Some(cx.new(|_| picked));
        self.talk = None;
        self.opening = None;
        self.payload = None;
        self.begin(cx);
    }

    /// What each subject follows is told in one place, by the page that stands and what is read by
    /// now. A subject told what it was told before does nothing and draws nothing.
    fn settle(&mut self, cx: &mut Context<Self>) {
        self.desktop = !cx.touch();
        self.read_screen(cx);
        self.settle_title(cx);
        self.note_prompt(cx);
        self.settle_showing(cx);
        self.settle_account_glance(cx);
        self.settle_policies(cx);
        self.settle_rooms(cx);
        self.settle_work(cx);
        self.settle_record(cx);
        self.settle_given(cx);
        self.settle_waits(cx);
        self.settle_stats(cx);
        self.settle_card(cx);
    }

    /// Many answers land together, and what follows from them is said once they all have.
    fn settle_soon(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.settles, true) {
            return;
        }
        cx.once_all_landed(|view, cx| {
            view.settles = false;
            view.settle(cx);
        })
        .detach();
    }

    fn hear_rooms(&mut self, names: read::RoomNames, cx: &mut Context<Self>) {
        let mut said = names.iter();
        if said.any(|(room, name)| self.called.get(room) != Some(name)) {
            self.called.extend(names);
            cx.notify();
        }
    }

    fn active_screen(&self) -> Screen {
        self.drawn_for(self.screen)
    }

    fn drawn_for(&self, screen: Screen) -> Screen {
        match screen {
            Screen::List if self.desktop => Screen::Stats,
            screen => screen,
        }
    }

    fn shows_the_root(&self) -> bool {
        self.active_screen() == self.drawn_for(Screen::List)
    }

    /// The reader asked for what was refused, or something was written that it rests on.
    fn read_again(&mut self, cx: &mut Context<Self>) {
        if let Some(arriving) = &self.arriving {
            let route = arriving.route.clone();
            self.open_route(&route, cx);
        }
        tell(&self.roll, cx, Roll::read);
        tell(self.work_shown(), cx, work::State::read);
        tell(&self.record, cx, record::State::read_refused);
        tell(&self.detail, cx, Detailed::read);
        tell(&self.usage, cx, usage::State::read);
        tell(&self.stats, cx, stats::State::read);
        tell(&self.offers, cx, Offers::read);
        if let Some(talk) = &self.talk {
            talk.update(cx, Talk::read_refused);
        }
        self.read_screen(cx);
    }

    fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        self.now = time;
        cx.time_is(time);
        self.follow_stats(cx);
        tell(&self.roll, cx, |roll, cx| roll.ticked(time, cx));
        tell(&self.usage, cx, |usage, cx| usage.ticked(time, cx));
        self.work_ticked(cx);
        self.record_ticked(cx);
    }

    fn listed_here(&self, agent: u64) -> bool {
        self.roll()
            .roster
            .ready()
            .is_some_and(|roster| roster.card(agent).is_some())
    }

    fn has_record(&self, agent: u64) -> bool {
        let read = self.detail();
        match read.data.ready().filter(|detail| detail.agent == agent) {
            Some(detail) => detail.setup.is_some(),
            None => self.listed_here(agent),
        }
    }

    /// The subjects the page that stands is drawn from read, and the others rest.
    fn read_screen(&mut self, cx: &mut Context<Self>) {
        let (agent, reader) = (self.screen.agent(), self.me);
        let listed = agent.is_some_and(|agent| self.listed_here(agent));
        tell(&self.detail, cx, |detail, cx| {
            detail.follow(agent, reader, listed, cx)
        });
        self.follow_usage(cx);
        self.follow_stats(cx);
        let (drawn, rests_on) = (self.draws_of_the_roll(), self.rests_on());
        tell(&self.roll, cx, |roll, cx| {
            roll.rest_on(rests_on, cx);
            roll.draw(drawn, cx);
        });
        let picked = self.picks();
        tell(&self.offers, cx, |offers, cx| offers.follow(picked, cx));
        self.follow_team(cx);
        self.settle_talk(cx);
    }

    fn settle_talk(&mut self, cx: &mut Context<Self>) {
        let opened = self.conversation_drawn();
        let held = self.talk().map(|talk| talk.id);
        if held != opened {
            self.talk = opened.map(|thread| self.begin_talk(thread, cx));
        }
        let shows_usage = matches!(self.screen, Screen::Usage(_));
        let payload = self.payload.as_ref().and_then(|opened| opened.read);
        let shows_the_record = self.on_page.tab == page::Tab::Record && !shows_usage;
        let beside = Beside {
            pick: shows_the_record.then_some(self.on_page.pick),
            context: shows_usage,
            turns: shows_usage,
            payload,
        };
        if let Some(talk) = &self.talk {
            talk.update(cx, |talk, cx| talk.follow(beside, cx));
        }
    }

    fn read_renames(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.renames,
            |_, reading| {
                let read = Renames::read(reading.host());
                async move { read.await.map(Rc::new) }
            },
            Self::read_renames,
            Self::tell_renames,
        );
    }

    fn renames(&self) -> Rc<Renames> {
        self.renames.ready().cloned().unwrap_or_default()
    }

    fn tell_renames(&mut self, cx: &mut Context<Self>) {
        let renames = self.renames();
        if let Some(talk) = &self.talk {
            talk.update(cx, |talk, cx| talk.renamed(renames, cx));
        }
    }

    fn begin_talk(&self, thread: u64, cx: &mut Context<Self>) -> Entity<Talk> {
        let (rooms, chain) = (self.rooms.clone(), self.chain.clone());
        let renames = self.renames();
        let talk = cx.new(|cx| Talk::of(thread, rooms, chain, renames, cx));
        cx.observe(&talk, |view, _, cx| view.settle_soon(cx))
            .detach();
        talk.update(cx, Talk::read);
        talk
    }

    /// The provider picked in the form that stands, where one stands.
    pub(crate) fn picks(&self) -> Option<Option<String>> {
        match self.active_screen() {
            Screen::Create => Some(self.draft.provider.clone()),
            Screen::Team => Some(self.team_provider()),
            Screen::Agent(_) | Screen::Part(..) => {
                let draft = &self.setup_draft;
                draft.agent.map(|_| draft.provider.clone())
            }
            _ => None,
        }
    }

    fn show_sessions(&mut self, closed: bool, cx: &mut Context<Self>) {
        tell(&self.detail, cx, |detail, cx| detail.list(closed, cx));
    }

    fn read_more(&mut self, cx: &mut Context<Self>) {
        tell(&self.detail, cx, Detailed::more);
    }

    pub(crate) fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if self.screen != screen {
            self.external = external::Form::default();
        }
        if screen.agent() != self.screen.agent() {
            self.setup_draft = SetupDraft::default();
        }
        if screen != Screen::Accounts {
            self.account_path.clear();
        }
        self.opens_the_page(screen);
        if screen.thread() != self.screen.thread() {
            self.answers.rest();
            self.opening = None;
        }
        self.routing = None;
        self.now_when_seated = false;
        if self.arriving.take().is_some() {
            self.visits.replaces();
        }
        self.payload = None;
        self.keys.end();
        if screen.is_a_tab() {
            self.home = screen;
        }
        self.screen = screen;
        self.arming = None;
        self.menu = None;
        self.sheet = None;
        self.conversations_policy.close_sheet(cx);
        self.notice = None;
        if matches!(self.led, Some(Led::Now(_) | Led::Nowhere(_))) {
            self.led = None;
        }
        self.read_screen(cx);
        cx.notify();
    }

    pub(crate) fn parent(&self) -> Screen {
        match self.screen {
            Screen::List | Screen::Agent(_) | Screen::Stats | Screen::Team | Screen::Accounts => {
                self.home
            }
            Screen::Subject => {
                let agent = self.opened_from.map(Screen::Agent);
                agent.unwrap_or(Screen::List)
            }
            Screen::Create => match (self.draft.again, self.draft.created) {
                (true, Some(agent)) => Screen::Agent(agent),
                _ => self.home,
            },
            Screen::Thread(_) => {
                let record = self.record();
                let agent = record.lead().map(|(_, bearing)| bearing.row.agent);
                agent.map_or(self.home, Screen::Agent)
            }
            Screen::Part(agent, _) => Screen::Agent(agent),
            Screen::Usage(_) if self.subject.is_some() => Screen::Subject,
            Screen::Usage(thread) => Screen::Thread(thread),
        }
    }

    pub(crate) fn back(&mut self, cx: &mut Context<Self>) {
        if self.policy_sheet_open() {
            return self.close_policy_sheet(cx);
        }
        if self.payload.take().is_some() {
            return cx.notify();
        }
        if self.sheet.take().is_some() {
            self.arming = None;
            return cx.notify();
        }
        let turned = match self.screen {
            Screen::Create => walked::Turned::OutOfTheForm,
            _ => self.turns_back(),
        };
        self.visits.replaces();
        self.go_up(cx);
        self.keys.owe(turned);
    }

    fn go_up(&mut self, cx: &mut Context<Self>) {
        match self.reads_a_stretch() {
            true => self.show_tab(page::Tab::Progress, cx),
            false => self.go(self.parent(), cx),
        }
    }

    pub(crate) fn enter(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.go(screen, cx);
        self.keys.owe(walked::Turned::Into);
    }

    pub(crate) fn show_parent(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.go_up(cx);
    }

    pub(crate) fn parent_name(&self) -> String {
        match self.parent() {
            _ if self.reads_a_stretch() => say!(progress).to_owned(),
            Screen::Agent(agent) => match self.agent_name(agent) {
                unread if unread.is_empty() => say!(agent).to_owned(),
                name => name,
            },
            Screen::Stats => say!(stats).to_owned(),
            Screen::Accounts => say!(ai_accounts).to_owned(),
            Screen::Subject | Screen::Thread(_) => say!(conversation).to_owned(),
            _ => say!(agents).to_owned(),
        }
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn depth(&self) -> usize {
        let of_a_stretch = usize::from(self.on_page.is_of_a_stretch());
        let of_an_agent = usize::from(self.opened_from.is_some());
        match self.screen {
            _ if self.arriving.is_some() => 1,
            Screen::List | Screen::Stats | Screen::Accounts => 0,
            Screen::Agent(_) | Screen::Team => 1,
            Screen::Subject => 1 + of_an_agent + of_a_stretch,
            Screen::Create => match self.draft.again {
                true => 2,
                false => 1,
            },
            Screen::Part(..) => 2,
            Screen::Thread(_) => 2 + of_a_stretch,
            Screen::Usage(_) if self.subject.is_some() => 2 + of_an_agent + of_a_stretch,
            Screen::Usage(_) => 3 + of_a_stretch,
        }
    }

    fn place(&self) -> String {
        if self.shows_now() {
            return self.route();
        }
        if let Some(arriving) = &self.arriving {
            return arriving.route.clone();
        }
        let page = match (self.screen, &self.subject) {
            _ if self.shows_the_root() => String::new(),
            (Screen::List, _) => harness_contract::AGENTS.to_owned(),
            (Screen::Create, _) => self.draft.place(),
            (Screen::Team, _) => TEAM_PLACE.to_owned(),
            (Screen::Usage(_), Some(subject)) => work::route(subject),
            (Screen::Thread(thread) | Screen::Usage(thread), _) => {
                format!("{THREAD_PLACE}{thread}")
            }
            (Screen::Part(agent, part), _) => format!("{PART_PLACE}{agent}/{}", part.word()),
            _ => self.route(),
        };
        match self.on_page.is_of_a_stretch() {
            true => format!("{STEPS_PLACE}{page}"),
            false => page,
        }
    }

    fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        let place = String::from_utf8(place).unwrap_or_default();
        let place = place.strip_prefix(STEPS_PLACE).unwrap_or(&place);
        let numbered = |of: &str| place.strip_prefix(of)?.parse().ok();
        let part = Screen::part_at(place);
        match (numbered(THREAD_PLACE), part, numbered(EDIT_PLACE), place) {
            (Some(thread), ..) => self.go(Screen::Thread(thread), cx),
            (_, Some(part), ..) => self.go(part, cx),
            (.., "") => self.go(Screen::List, cx),
            (.., harness_contract::AGENTS) => self.go(Screen::List, cx),
            (.., TEAM_PLACE) => self.go(Screen::Team, cx),
            (.., form) if self.draft.stands_at(form) => self.go(Screen::Create, cx),
            (.., Some(agent), _) => self.go(Screen::Agent(agent), cx),
            (.., NEW_PLACE) => self.start_create(cx),
            (.., route) => self.open_route(route, cx),
        }
        self.keys.owe(walked::Turned::Back);
    }

    pub(crate) fn show_sheet(&mut self, sheet: Option<Sheet>, cx: &mut Context<Self>) {
        self.payload = None;
        self.sheet = sheet;
        self.answers.rest();
        self.arming = None;
        cx.notify();
    }

    pub(crate) fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
        let ask = cx.host().ask::<ClipboardWrite>(text.clone());
        cx.land(ask, |view, copied, cx| {
            match copied {
                Ok(()) => view.answers.give(text, cx),
                Err(refusal) => {
                    view.notice = Some(say!(
                        couldnt_copy_refusal,
                        refusal = design::sentence(&refusal)
                    ));
                }
            }
            cx.notify();
        })
        .detach();
    }

    fn shows_now(&self) -> bool {
        matches!(self.led, Some(Led::Now(_)))
    }

    pub fn route(&self) -> String {
        match self.screen {
            _ if self.shows_now() => work::ROUTE.to_owned(),
            Screen::Agent(agent) => {
                let usage = self.usage();
                let tab = usage.tab.word();
                match usage.span.word() {
                    Some(span) => format!("{agent}/{tab}/{span}"),
                    None => format!("{agent}/{tab}"),
                }
            }
            Screen::Part(agent, _) => agent.to_string(),
            Screen::Stats => stats::ROUTE.to_owned(),
            Screen::Accounts => ACCOUNTS.to_owned(),
            Screen::Subject => match &self.subject {
                Some(subject) => work::route(subject),
                None => work::ROUTE.to_owned(),
            },
            _ => String::new(),
        }
    }

    fn settle_account_glance(&mut self, cx: &mut Context<Self>) {
        let shows_tabs = (self.depth() == 0) & !self.shows_now() & !self.in_a_card;
        let provider = self.models.mint(&self.chain, &[]).filter(|_| shows_tabs);
        self.account_glance
            .show(&self.chain, provider, 1, cx, |view| {
                &mut view.account_glance
            });
    }

    fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.route();
        let stays_where_it_was = self.routing.is_some() && self.arriving.is_none();
        if !stays_where_it_was {
            self.visits.settle(self.where_it_stands(), cx);
        }
        cx.set_showing(showing);
    }

    fn where_it_stands(&self) -> view::Stands {
        let place = self.place();
        match self.depth() {
            0 => view::Stands::root().on(place),
            depth => view::Stands::page(depth, self.page_at(&place)).on(place),
        }
    }

    /// An agent's page is one on any of its tabs and over any range. What no tab of this look opens is
    /// a page of its own.
    fn page_at(&self, place: &str) -> String {
        match links::usage_target(place) {
            Some((agent, tab, _)) if self.look.tabs().contains(&tab) => agent.to_string(),
            Some((agent, tab, _)) => format!("{agent}/{}", tab.word()),
            None => place.to_owned(),
        }
    }

    fn open_route(&mut self, route: &str, cx: &mut Context<Self>) {
        self.now_when_seated = false;
        self.routing = None;
        self.home = Screen::default();
        self.led = None;
        cx.notify();
        if let Some(agent) = links::create_target(route) {
            self.arrive(route);
            return self.continue_create(agent, cx);
        }
        if let Some((agent, tab, span)) = links::usage_target(route) {
            self.go(Screen::Agent(agent), cx);
            if let Some(span) = span {
                self.usage_span(span, cx);
            }
            return self.usage_tab(tab, cx);
        }
        if route == harness_contract::AGENTS {
            return self.go(Screen::List, cx);
        }
        if route == stats::ROUTE {
            return self.go(Screen::Stats, cx);
        }
        if let Some(tail) = links::account_target(route) {
            self.account_path = tail;
            self.account_visit = self.account_visit.wrapping_add(1);
            return self.go(Screen::Accounts, cx);
        }
        if route == work::ROUTE {
            self.go(Screen::List, cx);
            return self.open_now(cx);
        }
        if let Some(subject) = links::work_target(route) {
            self.open_work(subject.to_owned(), cx);
            self.led = Some(Led::To(self.screen));
            return;
        }
        let path: Vec<&str> = route.split('/').collect();
        if let Some((_, conversation)) = harness_contract::conversation_of(&path) {
            return self.leads_to(Screen::Thread(conversation), cx);
        }
        let Some((agent, place)) = links::route_target(route) else {
            self.arrive(route);
            return self.leads_nowhere(design::nothing_opened(route), cx);
        };
        let Some(place) = place else {
            return self.go(Screen::Agent(agent), cx);
        };
        let (host, rooms, at) = (cx.host(), self.rooms.clone(), place.clone());
        let finding = async move {
            let found = read::thread_at(host.clone(), agent, at.clone()).await?;
            let called = match found {
                Some(_) => (Names::default(), read::RoomNames::default()),
                None => read::called_at(host, rooms, agent, &at).await?,
            };
            Ok((found, called))
        };
        self.arrive(route);
        self.routing = Some(cx.land(finding, move |view, found, cx| {
            view.routing = None;
            match found {
                Ok((Some(thread), _)) => view.leads_to(Screen::Thread(thread), cx),
                Ok((None, (names, rooms))) => {
                    view.go(Screen::Agent(agent), cx);
                    let called = Called {
                        names: &names,
                        rooms: &rooms,
                    };
                    let name = called.name(agent);
                    let place = harness_contract::Place::of_key(&place).map_or_else(
                        || say!(that_place).to_owned(),
                        |place| words::place_label(agent, &place, called),
                    );
                    view.leads_nowhere(say!(name_has_no_conversation_in, name, place), cx);
                }
                Err(refusal) => view.does_not_open(refusal, cx),
            }
        }));
    }

    fn open_now(&mut self, cx: &mut Context<Self>) {
        if !self.is_seated {
            self.now_when_seated = true;
            return;
        }
        let seat = cx.host().seated(subscriptions_trait::NAME);
        self.routing = Some(cx.land(seat, |view, seat, cx| {
            view.routing = None;
            let program = match seat {
                Ok(program) => program,
                Err(refused) => return view.does_not_open(refused, cx),
            };
            match program
                .and_then(|id| ducklink::mint(&view.chain, &id, &[subscriptions_trait::NOW]))
            {
                Some(link) => {
                    view.led = Some(Led::Now(link));
                    cx.notify();
                }
                None => view.leads_nowhere(design::nothing_opened(work::ROUTE), cx),
            }
        }));
    }

    fn arrive(&mut self, route: &str) {
        let is_unread = self.screen.is_a_tab() && self.roll().roster.ready().is_none();
        let nothing_read_stands = self.arriving.is_some() || is_unread;
        let has_a_page = !self.desktop && nothing_read_stands;
        if !has_a_page {
            return;
        }
        self.arriving = Some(Arriving {
            route: route.to_owned(),
            nowhere: Loadable::Idle,
        });
    }

    fn leads_to(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.go(screen, cx);
        self.led = Some(Led::To(screen));
    }

    fn does_not_open(&mut self, refusal: view::host::Error, cx: &mut Context<Self>) {
        let why = design::sentence(&refusal);
        self.leads_nowhere(say!(couldnt_open_link_why, why), cx);
        if let Some(arriving) = &mut self.arriving {
            arriving.nowhere = Loadable::Failed(refusal);
        }
    }

    fn leads_nowhere(&mut self, why: String, cx: &mut Context<Self>) {
        if let Some(arriving) = &mut self.arriving {
            arriving.nowhere = Loadable::Ready(why.clone());
        }
        self.led = Some(Led::Nowhere(why));
        cx.notify();
    }

    /// Why the link opened last leads nowhere, where it has no page of its own to say it.
    pub(crate) fn led_nowhere(&self) -> Option<&str> {
        match &self.led {
            Some(Led::Nowhere(why)) if self.arriving.is_none() => Some(why),
            _ => None,
        }
    }

    fn continue_create(&mut self, agent: u64, cx: &mut Context<Self>) {
        let host = cx.host();
        let named = async move {
            let names = view::accounts::named(&host, [agent]).await?;
            let face = names.faces().next().cloned();
            let calls = face.as_ref().and_then(|face| match face.kind.read()? {
                identity_role::Kind::Program {
                    script: Some(script),
                    ..
                } => Some(script.calls),
                _ => None,
            });
            let harnessed = match calls {
                Some(calls) => {
                    let mut names = view::renamed::Names::default();
                    names.same(&host, &calls, harness_contract::PROGRAM).await?
                }
                None => false,
            };
            Ok::<_, view::host::Error>((face, harnessed))
        };
        self.routing = Some(cx.land(named, move |view, read, cx| {
            view.routing = None;
            match read {
                Ok((Some(face), harnessed)) => match face.kind.read() {
                    Some(identity_role::Kind::Program {
                        script: Some(_), ..
                    }) if harnessed => view.go(Screen::Agent(agent), cx),
                    Some(identity_role::Kind::Program {
                        manager,
                        category: identity_role::Category::Agent,
                        script: None,
                        ..
                    }) if Some(manager) == view.me => view.resume(agent, &face.name, cx),
                    _ => {
                        let why = say!(name_isnt_agent_of_yours, name = face.called());
                        view.leads_nowhere(why, cx);
                    }
                },
                Ok((None, _)) => {
                    view.leads_nowhere(say!(no_account_agent_to_run, agent), cx);
                }
                Err(refusal) => view.does_not_open(refusal, cx),
            }
        }));
    }

    pub(crate) fn pick_provider(&mut self, cx: &mut Context<Self>) {
        tell(&self.offers, cx, |offers, _| offers.pressed());
        self.read_screen(cx);
    }

    pub(crate) fn pick_for_draft(&mut self, picked: Picked, cx: &mut Context<Self>) {
        match picked {
            Picked::Provider(provider) => {
                self.draft.provider = Some(provider);
                self.pick_provider(cx);
            }
            Picked::Model(model) => self.draft.vendor = TextField::new(model),
            Picked::Thinking(thinking) => self.draft.thinking = thinking,
        }
        cx.notify();
    }

    pub(crate) fn arm(&mut self, arm: Arm, window: &mut Window, cx: &mut Context<Self>) {
        if let Arm::Rename(agent) = arm {
            self.named = self.agent_name(agent);
            self.rename = TextField::new(self.named.clone());
            self.is_unnamed = false;
        }
        self.arming = Some(arm);
        if let Some(first) = arm.first_stop().filter(|_| self.desktop) {
            window.focus(first);
        }
        cx.notify();
    }

    pub(crate) fn disarm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let armed = self.arming.take();
        if let Some(from) = armed.and_then(Arm::armed_by).filter(|_| self.desktop) {
            window.focus(from);
        }
        cx.notify();
    }

    fn photo_editor(&self, agent: u64) -> Option<view::methods::Visit> {
        let [page, account] = programs_contract::link::photo(agent);
        let link = self.account_editor.mint(&self.chain, &[&page, &account])?;
        Some(view::methods::Visit::to(
            link,
            view::methods::LinkPlace::Card,
        ))
    }

    pub(crate) fn open_menu(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.menu = Some(AgentMenu {
            agent,
            at: None,
            active: 0,
        });
        cx.notify();
    }

    pub(crate) fn place_menu(
        &mut self,
        button: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        if menu.at.is_none() {
            menu.at = Some(button);
            window.focus(AGENT_MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = &mut self.menu {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            window.focus("agent-more");
            cx.notify();
        }
    }

    pub(crate) fn run_menu(&mut self, arm: Arm, window: &mut Window, cx: &mut Context<Self>) {
        self.close_menu(window, cx);
        self.act(arm, cx);
    }

    pub(crate) fn act(&mut self, arm: Arm, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            self.sheet = None;
            return cx.notify();
        }
        let name = self.rename.text().trim().to_owned();
        self.is_unnamed = matches!(arm, Arm::Rename(_)) && name.is_empty();
        if self.is_unnamed {
            return cx.notify();
        }
        let same_name = matches!(arm, Arm::Rename(_)) && name == self.named;
        if same_name {
            self.arming = None;
            return cx.notify();
        }
        let doing = match arm {
            Arm::Remove(agent) => say!(taking_agent_back, agent = self.agent_name(agent)),
            Arm::Close(_) => say!(closing_conversation).to_owned(),
            Arm::Rename(agent) => say!(renaming_agent, agent = self.agent_name(agent)),
            Arm::Suspend(agent) => say!(suspending_agent, agent = self.agent_name(agent)),
            Arm::Resume(agent) => say!(resuming_agent, agent = self.agent_name(agent)),
            Arm::Revoke(agent) => say!(revoking_agent, agent = self.agent_name(agent)),
        };
        let (sent, host) = self.acts(doing, None, cx);
        if self.arming != Some(arm) {
            self.sheet = None;
        }
        let work = async move {
            let paused = matches!(arm, Arm::Suspend(_));
            match arm {
                Arm::Close(thread) => {
                    let close = harness_contract::Op::Close { thread };
                    sends::op::<harness_contract::Contract>(&host, close).await
                }
                Arm::Remove(account) => {
                    let changes = vec![Change::Script(None)];
                    sends::by_trait(&host, SetAccount { account, changes }).await
                }
                Arm::Rename(account) => sends::by_trait(&host, SetName { account, name }).await,
                Arm::Suspend(account) | Arm::Resume(account) => {
                    sends::by_trait(&host, Pause { account, paused }).await
                }
                Arm::Revoke(account) => {
                    let accounts = vec![account];
                    sends::by_trait(&host, RevokeMany { accounts }).await
                }
            }
        };
        cx.hear(work, move |view, ended, cx| {
            view.acted(arm, &sent, ended.err(), cx);
        })
        .detach();
        cx.notify();
    }

    /// What is asked by a press here, and the host to ask it on.
    fn acts(
        &mut self,
        doing: String,
        asks: Option<harness_contract::Op>,
        cx: &mut Context<Self>,
    ) -> (Rc<Sent>, Host) {
        let from = self.screen;
        let sent = Rc::new(Sent { doing, from, asks });
        self.notice = None;
        self.acting = Some(Act {
            sent: sent.clone(),
            is_under_way: false,
        });
        let (host, is_out) = cx.host().under_way();
        let asked = sent.clone();
        cx.hear(is_out, move |view, is_out, cx| {
            let acting = view.acting.as_mut();
            if let Some(act) = acting.filter(|act| Rc::ptr_eq(&act.sent, &asked)) {
                act.is_under_way = is_out;
                cx.notify();
            }
        })
        .detach();
        (sent, host)
    }

    /// What the page says is being done, once the reader has been asked all there was to ask.
    pub(crate) fn under_way(&self) -> Option<&str> {
        let act = self.acting.as_ref().filter(|act| act.is_under_way)?;
        Some(&act.sent.doing)
    }

    pub(crate) fn converse(&mut self, op: harness_contract::Op, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            self.sheet = None;
            return cx.notify();
        }
        let doing = match op {
            harness_contract::Op::ForkThread { .. } => say!(forking_conversation),
            harness_contract::Op::ClaimConversations { .. } => {
                say!(claiming_who_starts_its_conversations)
            }
            harness_contract::Op::Retry { .. } => say!(asking_its_model_again),
            _ => say!(starting_new_conversation),
        };
        let (sent, host) = self.acts(doing.to_owned(), Some(op.clone()), cx);
        self.sheet = None;
        let work = async move { sends::op::<harness_contract::Contract>(&host, op).await };
        cx.hear(work, move |view, ended, cx| {
            view.act_ended(&sent, ended.err(), cx);
        })
        .detach();
        cx.notify();
    }

    /// Has the program that does an agent's turns, `by`, hide what its steps hold, or show it.
    pub(crate) fn hide_steps(
        &mut self,
        agent: u64,
        by: &str,
        hidden: bool,
        cx: &mut Context<Self>,
    ) {
        let name = self.agent_name(agent);
        let doing = match hidden {
            true => say!(hiding_what_agent_reads, agent = name),
            false => say!(showing_what_agent_reads, agent = name),
        };
        let (sent, host) = self.acts(doing, None, cx);
        let by = by.to_owned();
        let work = async move {
            let hide = harness_provider_trait::act::HideSteps { agent, hidden };
            sends::to(&host, &by, hide).await
        };
        cx.hear(work, move |view, ended, cx| {
            view.act_ended(&sent, ended.err(), cx);
        })
        .detach();
        cx.notify();
    }

    fn awaits(&self, sent: &Sent) -> bool {
        self.acting
            .as_ref()
            .is_some_and(|act| std::ptr::eq(act.sent.as_ref(), sent))
    }

    fn act_ended(&mut self, sent: &Sent, undone: Option<Undone>, cx: &mut Context<Self>) {
        if !self.awaits(sent) {
            return;
        }
        self.acting = None;
        match undone {
            None => {
                self.is_done(sent);
                self.read_again(cx);
            }
            Some(Undone::Declined) => {}
            Some(Undone::Because(why)) => {
                self.notice = Some(match self.screen == sent.from {
                    true => why,
                    false => sent.notice(&why),
                });
            }
        }
        cx.notify();
    }

    /// Closes what the act was confirmed on, and leaves what was opened since. One the reader declined
    /// leaves that open too, with the name they typed.
    fn acted(&mut self, arm: Arm, sent: &Sent, undone: Option<Undone>, cx: &mut Context<Self>) {
        if !self.awaits(sent) {
            return;
        }
        let keep_rename = matches!(arm, Arm::Rename(_)) && undone.is_some();
        let stays = keep_rename || undone == Some(Undone::Declined);
        if stays {
            return self.act_ended(sent, undone, cx);
        }
        let (is_on_its_page, sheet) = match arm {
            Arm::Close(thread) => (
                self.conversation_read() == Some(thread),
                Some(Sheet::Thread),
            ),
            Arm::Rename(agent) => (self.screen.agent() == Some(agent), Some(Sheet::Agent)),
            Arm::Remove(agent) | Arm::Suspend(agent) | Arm::Resume(agent) | Arm::Revoke(agent) => {
                (self.screen.agent() == Some(agent), None)
            }
        };
        if self.arming == Some(arm) {
            self.arming = None;
        }
        if is_on_its_page && self.sheet == sheet {
            self.sheet = None;
        }
        let is_gone = matches!(arm, Arm::Remove(_)) && undone.is_none();
        self.act_ended(sent, undone, cx);
        if is_gone && is_on_its_page {
            self.go(Screen::List, cx);
        }
    }

    pub(crate) fn agent_name(&self, agent: u64) -> String {
        if self.screen.agent() == Some(agent) {
            let read = self.detail();
            let known = read.data.ready().and_then(|detail| detail.account.as_ref());
            let named = known.filter(|one| one.number == agent && !one.name.is_empty());
            if let Some(account) = named {
                return account.name.clone();
            }
        }
        name_alone(self.accounts.names(), agent)
    }

    pub(crate) fn faces(&self) -> &Faces {
        self.accounts.faces()
    }

    pub(crate) fn called(&self) -> Called<'_> {
        Called {
            names: self.accounts.names(),
            rooms: &self.called,
        }
    }

    fn settle_title(&mut self, cx: &mut Context<Self>) {
        let title = match self.screen {
            _ if self.shows_now() => say!(now).to_owned(),
            Screen::List => String::new(),
            Screen::Create => self.draft.title(),
            Screen::Team => say!(set_up_team).to_owned(),
            Screen::Stats => say!(stats).to_owned(),
            Screen::Accounts => say!(ai_accounts).to_owned(),
            Screen::Subject => self.page_title(),
            Screen::Agent(agent) | Screen::Part(agent, _) => self.agent_name(agent),
            Screen::Thread(_) | Screen::Usage(_) => self.page_title(),
        };
        cx.set_title(title);
    }
}

#[cfg(test)]
mod tests;

view::sentences!();
