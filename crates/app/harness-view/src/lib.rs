//! Agents: harness's agents and how each worked: what they work on (`work`), what each was asked
//! and answered (`record`), a transcript (`timeline`), an agent's setup, the first team (`team`),
//! who may act (`policies`); `read` reads, `ui` draws, `look` sets apart the views built on this.
mod context;
mod create;
mod day;
mod entries;
mod lately;
mod links;
mod look;
mod places;
mod policies;
mod prompts;
mod read;
mod record;
mod results;
mod setup;
mod stats;
mod team;
mod timeline;
mod tokens;
mod turns;
mod ui;
mod usage;
mod waits;
mod words;
mod work;

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Names};
use view::faces::{Faces, Wearer};
use view::methods::{Bulked, ClipboardWrite, HostShowing, Submitted};
use view::prelude::*;

use create::Draft;
use harness_contract::{Asking, ThreadRow};
use identity_contract::Contract as Identity;
pub use look::Look;
use read::{Detail, Drafted, Parts, Roster, Shown, Transcript};
use setup::SetupDraft;
use ui::model_pick::Picked;
use words::Called;

#[derive(Default, Serialize, Deserialize)]
pub struct Agents {
    screen: Screen,
    #[serde(skip)]
    look: Look,
    #[serde(default)]
    subject: Option<String>,
    #[serde(skip)]
    work: work::State,
    #[serde(skip)]
    waits: working_view::Waits,
    #[serde(skip)]
    record: record::State,
    #[serde(skip)]
    day: day::State,
    #[serde(skip)]
    went: design::Moves<(u64, u64), ui::steps::Went>,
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
    #[serde(skip)]
    menu: Option<AgentMenu>,
    open: BTreeSet<String>,
    sheet: Option<Sheet>,
    #[serde(skip)]
    payload: Option<ui::payload::Opened>,
    #[serde(skip)]
    me: Option<u64>,
    #[serde(skip)]
    signer: Vec<u8>,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    roster: Reread<Roster>,
    #[serde(skip)]
    detail: Reread<Detail>,
    #[serde(default)]
    usage: usage::State,
    #[serde(default)]
    tokens: tokens::State,
    #[serde(skip)]
    stats: stats::State,
    #[serde(skip)]
    lately: lately::State,
    #[serde(skip)]
    context: context::State,
    #[serde(skip)]
    turns: turns::State,
    #[serde(skip)]
    transcript: Loadable<Option<Transcript>>,
    #[serde(skip)]
    providers: Reread<Vec<read::Provided>>,
    #[serde(skip)]
    models: Reread<read::Offered>,
    #[serde(skip)]
    listing: Option<String>,
    #[serde(skip)]
    notice: Option<String>,
    #[serde(skip)]
    copied: Option<String>,
    #[serde(skip)]
    acting: Option<Task<()>>,
    #[serde(skip)]
    doing: Option<String>,
    #[serde(skip)]
    routing: Option<Task<()>>,
    #[serde(skip)]
    title: Option<String>,
    // the rooms named so far this session, and the newest head's time
    #[serde(skip)]
    rooms: read::Rooms,
    #[serde(skip)]
    now: u64,
    #[serde(skip)]
    following: Option<Task<()>>,
    #[serde(skip)]
    drafting: Option<Task<()>>,
    #[serde(skip)]
    reading_waits: Option<Task<()>>,
    #[serde(skip)]
    reading_frames: Option<Task<()>>,
    #[serde(skip)]
    shown: Shown,
    #[serde(skip)]
    wanted: RefCell<Wanted>,
    #[serde(skip)]
    drawn: Cell<Option<(u64, u64)>>,
    #[serde(skip)]
    rows: RefCell<Option<(u64, ListState)>>,
    #[serde(skip)]
    rem: f32,
    #[serde(skip)]
    conversations_policy: policy_view::Editing<Self>,
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    results: Option<Entity<results::Results>>,
    #[serde(skip)]
    showing: Option<String>,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
}

const THREAD_PLACE: &str = "thread/";

#[derive(Default)]
pub(crate) struct Wanted {
    earlier: Option<(u64, u64)>,
    later: Option<(u64, u64)>,
}

fn widened(span: Option<(u64, u64)>, seq: u64) -> Option<(u64, u64)> {
    let (first, last) = span.unwrap_or((seq, seq));
    Some((first.min(seq), last.max(seq)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Screen {
    #[default]
    #[serde(
        alias = "Budget",
        alias = "Accounts",
        alias = "Models",
        alias = "Routes",
        alias = "SetModel",
        alias = "SetRoute"
    )]
    List,
    Create,
    Team,
    Agent(u64),
    Thread(u64),
    Part(u64, Part),
    Usage(u64),
    Stats,
    Work,
    Subject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Part {
    Model,
    File,
    Prompt,
    Usage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Sheet {
    Agent,
    Thread,
    Frame(u64),
}

impl Screen {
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

pub(crate) const AGENT_MENU: &str = "agent-menu";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AgentMenu {
    pub agent: u64,
    pub at: Option<view::Point<Pixels>>,
    pub active: usize,
}

pub(crate) fn standing_toggle(
    agent: u64,
    standing: identity_contract::Standing,
) -> (&'static str, &'static str, Arm) {
    match standing {
        identity_contract::Standing::Suspended => ("resume", "Resume", Arm::Resume(agent)),
        identity_contract::Standing::Active | identity_contract::Standing::Revoked => {
            ("suspend", "Suspend", Arm::Suspend(agent))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Idle,
    Working,
    Stuck,
    NoNode,
    Unconfigured,
}

pub(crate) fn applied(answer: Result<Submitted, Error>) -> Result<Vec<u8>, String> {
    match answer {
        Ok(Submitted::Applied { output, .. }) => Ok(output),
        answer => Err(design::failure(&answer).expect("only a landed write has no failure")),
    }
}

pub(crate) fn landed(answer: Result<Bulked, Error>, doubted: &str) -> Result<Vec<Vec<u8>>, String> {
    match answer {
        Ok(Bulked::Applied { outputs, .. }) => Ok(outputs),
        answer => {
            let in_doubt = matches!(answer, Ok(Bulked::InDoubt { .. }));
            let mut problem = design::failure(&answer.map(Bulked::submitted))
                .expect("only a landed bulk has no failure");
            if in_doubt {
                problem.push_str(doubted);
            }
            Err(problem)
        }
    }
}

pub(crate) fn thread_state(thread: &ThreadRow) -> State {
    match !thread.closed && thread.asking != Asking::Idle {
        true => State::Working,
        false => State::Idle,
    }
}

pub(crate) fn agent_state(card: &read::Card) -> State {
    let asks_a_model = crate::words::runs_here(&card.setup.configured);
    match (asks_a_model, card.serving) {
        (true, None) => return State::Unconfigured,
        (true, Some(0)) => return State::NoNode,
        _ => {}
    }
    let working = card
        .asking
        .iter()
        .any(|said| thread_state(&said.thread) == State::Working);
    match (!card.failing.is_empty(), working) {
        (true, _) => State::Stuck,
        (false, true) => State::Working,
        (false, false) => State::Idle,
    }
}

impl Agents {
    pub(crate) fn at_work(
        &self,
        card: &read::Card,
        at: usize,
        cx: &App,
    ) -> (Option<design::Rim>, Option<design::Stirs>) {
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
            State::Idle if work::waits_for_a_person(card, self.accounts.names(), &self.chain) => {
                (Some(design::Rim::AsksAPerson), Some(design::Stirs::Asking))
            }
            State::Idle => match moved.filter(|moved| moved.from == State::Working) {
                Some(finished) => (
                    Some(design::Rim::Finished(finished.times)),
                    Some(design::Stirs::Finished),
                ),
                None => {
                    let nods_off = self.dozes_as_the_list_opens(card.setup.agent, at, cx);
                    (None, Some(design::Stirs::Asleep { nods_off }))
                }
            },
            State::Stuck | State::NoNode => (None, Some(design::Stirs::Stuck)),
            State::Unconfigured => (None, None),
        }
    }
}

impl Agents {
    fn dozes_as_the_list_opens(&self, agent: u64, at: usize, cx: &App) -> Option<u32> {
        let turn = design::nods_off_in_turn(at);
        let came_up_later = self.dozes.row(agent, turn.is_some(), cx).is_some();
        turn.filter(|_| !came_up_later)
    }
}

fn runs_a_tool(card: &read::Card) -> bool {
    (card.asking.iter()).any(|said| !said.thread.closed && said.thread.asking == Asking::Running)
}

fn shown_mut(slot: &mut Loadable<Option<Transcript>>) -> Option<&mut Transcript> {
    match slot {
        Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
        _ => None,
    }
}

impl View for Agents {
    const NAME: &'static str = "Agents";
    const ORDER: Option<u32> = Some(2);
    const DESCRIPTION: &'static str =
        "The agents harness runs, and how each one worked: threads, tool calls and usage.";
    const ICON: &'static str = "icons/bot.svg";
    const TINT: Tint = Tint::Violet;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Chain,
        Capability::Clipboard,
        Capability::Blob,
        Capability::Store,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        if self.results.is_none() {
            self.results = Some(cx.new(|_| results::Results::default()));
        }
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                view.signer = design::unhex(&session.signer).unwrap_or_default();
                if (view.me, &view.chain) != (session.account, &session.chain_id) {
                    let reader = view.me != session.account;
                    if view.chain != session.chain_id {
                        view.rooms.borrow_mut().clear();
                        let leaves_one = !view.chain.is_empty();
                        if leaves_one {
                            view.accounts = Accounts::follow(cx, |view| &mut view.accounts);
                        }
                    }
                    view.me = session.account;
                    view.chain = session.chain_id;
                    if reader {
                        // another reader's roster: the one being read is the last one's
                        *view.roster = Loadable::Idle;
                        view.work = work::State::default();
                        view.record = record::State::default();
                        view.read_roster(cx);
                        if let Some(agent) = view.screen.agent() {
                            view.read_detail(agent, cx);
                        }
                    }
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        view::unsent::Records::follow(cx);
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(place, cx),
        );
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.open_route(&route, cx);
            }
            Err(refusal) => {
                view.notice = Some(format!(
                    "Couldn’t follow the link: {}",
                    design::sentence(&refusal)
                ));
                cx.notify();
            }
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.ticked(head.height, head.time, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        self.refresh(cx);
    }
}

impl Render for Agents {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rem = window.rem_size().into();
        let previous = self.active_screen();
        self.desktop = !window.touch();
        if self.active_screen() != previous {
            self.read_screen(cx);
        }
        self.settle_title(cx);
        self.settle_prompts(cx);
        self.settle_showing(cx);
        self.settle_policies(cx);
        self.settle_rooms(cx);
        self.settle_work(cx);
        self.settle_record(cx);
        self.settle_waits(cx);
        match self.desktop {
            true => ui::render(self, cx),
            false => ui::phone::render(self, cx),
        }
    }
}

impl Agents {
    fn active_screen(&self) -> Screen {
        match self.screen {
            Screen::List if self.desktop => self.look.home(),
            screen => screen,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read_roster(cx);
        self.read_screen(cx);
    }

    // a new head: its time is now, which says how long ago each conversation moved
    fn ticked(&mut self, height: u64, time: u64, cx: &mut Context<Self>) {
        self.now = time;
        if self.waits.ticked(height, time) {
            cx.notify();
        }
        if self.usage.interval.is_none() {
            self.read_usage(cx);
        }
        self.tokens_ticked(cx);
        self.stats_ticked(cx);
        self.work_due(cx);
        self.lately_due(cx);
        self.age(cx);
    }

    fn age(&mut self, cx: &mut Context<Self>) {
        let now = self.now;
        let drawn = self.roster.ready().map(|roster| roster.now);
        let reads_otherwise = drawn.is_some_and(|drawn| self.ages_read_otherwise(drawn, now));
        if !reads_otherwise {
            return;
        }
        if let Some(roster) = self.roster.ready_mut() {
            roster.now = now;
            cx.notify();
        }
    }

    fn ages_read_otherwise(&self, drawn: u64, later: u64) -> bool {
        let cards = (self.roster.ready().into_iter())
            .flat_map(|roster| &roster.agents)
            .filter_map(words::last_moved);
        let threads = (self.detail.ready().into_iter())
            .flat_map(|detail| &detail.threads)
            .map(|(thread, _)| thread.last_time);
        let usage_rows = (self.usage.data.ready().into_iter())
            .filter(|_| self.draws_metrics())
            .flat_map(|data| &data.tables)
            .flat_map(|(_, ranked)| &ranked.rows)
            .map(|row| row.stat.last);
        cards
            .chain(threads)
            .chain(usage_rows)
            .any(|then| design::ago(drawn, then) != design::ago(later, then))
    }

    fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.roster,
            |view, reading| {
                let drawn = view.roster.ready().map_or(view.now, |roster| roster.now);
                read::roster(reading.host(), view.rooms.clone(), drawn)
            },
            Self::read_roster,
            Self::roster_landed,
        );
    }

    fn roster_landed(&mut self, cx: &mut Context<Self>) {
        self.work_due(cx);
        self.lately_due(cx);
        self.age(cx);
    }

    fn read_detail(&mut self, agent: u64, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.detail,
            move |view, reading| {
                let shown = view.shown_of(agent);
                read::detail(reading.host(), agent, view.me, view.rooms.clone(), shown)
            },
            move |view, cx| {
                if view.active_screen().agent() == Some(agent) {
                    view.read_detail(agent, cx);
                }
            },
        );
    }

    fn shown_of(&self, agent: u64) -> Shown {
        match self.shown.agent == agent {
            true => Shown {
                reader: self.me,
                ..self.shown
            },
            false => Shown {
                agent,
                reader: self.me,
                ..Shown::default()
            },
        }
    }

    fn show_sessions(&mut self, agent: u64, closed: bool, cx: &mut Context<Self>) {
        self.shown = Shown {
            agent,
            reader: self.me,
            closed,
            grown: 0,
        };
        self.read_detail(agent, cx);
    }

    fn read_more(&mut self, agent: u64, cx: &mut Context<Self>) {
        let shown = self.shown_of(agent);
        self.shown = Shown {
            grown: shown.grown + 1,
            ..shown
        };
        self.read_detail(agent, cx);
    }

    fn read_screen(&mut self, cx: &mut Context<Self>) {
        self.rest_unseen();
        self.read_work(cx);
        self.lately_due(cx);
        match self.active_screen() {
            Screen::List | Screen::Work | Screen::Subject => {}
            Screen::Stats => {
                self.read_stats(cx);
                self.read_tokens(cx);
            }
            Screen::Create | Screen::Team => self.read_pick(cx),
            Screen::Agent(agent) | Screen::Part(agent, _) => {
                if self.setup_draft.agent.is_some() {
                    self.read_pick(cx);
                }
                self.read_detail(agent, cx);
                self.read_usage(cx);
            }
            Screen::Thread(thread) | Screen::Usage(thread) => {
                self.open_transcript(thread, cx);
                self.follow_context(cx);
                self.follow_turns(cx);
            }
        }
    }

    fn rest_unseen(&mut self) {
        let screen = self.active_screen();
        if screen != Screen::Stats {
            self.stats.data.rest();
            self.tokens.data.rest();
        }
        if screen.agent().is_none() {
            self.usage.count.rest();
            self.usage.data.rest();
            self.usage.calls.rest();
        }
        if self.work_of().is_none() {
            self.work.rest();
        }
        self.rest_lately();
        if screen != Screen::Create {
            self.models.rest();
            self.providers.rest();
        }
    }

    fn open_transcript(&mut self, thread: u64, cx: &mut Context<Self>) {
        let followed = !self.transcript.is_idle() && self.transcript.failed().is_none();
        if followed {
            return;
        }
        let (once, rooms) = (cx.host(), self.rooms.clone());
        let following = cx.keep(
            move |_, reading| read::parts(reading.host(), once.clone(), thread, rooms.clone()),
            Self::parts_landed,
        );
        self.transcript = Loadable::Loading(following);
        cx.notify();
    }

    fn parts_landed(&mut self, parts: Result<Option<Parts>, Error>, cx: &mut Context<Self>) {
        self.read_results_again(cx);
        self.transcript = match self.transcript.take() {
            Loadable::Loading(following) => {
                self.following = Some(following);
                Loadable::Idle
            }
            held => held,
        };
        match (parts, shown_mut(&mut self.transcript)) {
            (Ok(Some(parts)), Some(shown)) => shown.moved(parts),
            (Ok(Some(parts)), None) => {
                self.transcript = Loadable::Ready(Some(Transcript::of(parts)));
                self.follow_draft(cx);
            }
            (Ok(None), _) => self.transcript = Loadable::Ready(None),
            (Err(refusal), Some(_)) => {
                return cx.log_refused("the conversation's changes", &refusal);
            }
            (Err(refusal), None) => self.transcript = Loadable::Failed(refusal),
        }
        self.read_waits(cx);
        self.follow_context(cx);
        self.follow_turns(cx);
        cx.notify();
    }

    fn read_waits(&mut self, cx: &mut Context<Self>) {
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let waits = read::waits(cx.host(), shown.thread.clone());
        self.reading_waits = Some(cx.land(waits, |view, waits, cx| {
            let Some(shown) = shown_mut(&mut view.transcript) else {
                return;
            };
            match waits {
                Ok(waits) if shown.waits.as_ref() == Some(&waits) => {}
                Ok(waits) => {
                    shown.waits = Some(waits);
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("the conversation's open model calls", &refusal),
            }
        }));
    }

    fn follow_draft(&mut self, cx: &mut Context<Self>) {
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let (thread, seen) = (shown.thread.id, shown.seen());
        let drafting = cx.keep(
            move |_, reading| read::partial_since(reading.host(), thread, seen.clone()),
            Self::drafted,
        );
        self.drafting = Some(drafting);
    }

    fn drafted(&mut self, drafted: Result<Option<Drafted>, Error>, cx: &mut Context<Self>) {
        let drafted = match drafted {
            Ok(drafted) => drafted,
            Err(refusal) => return cx.log_refused("the reply forming", &refusal),
        };
        let Some(shown) = shown_mut(&mut self.transcript) else {
            return;
        };
        let grew = drafted
            .as_ref()
            .is_some_and(|draft| !draft.pieces.is_empty());
        let is_written = drafted.as_ref().is_some_and(Drafted::is_written);
        shown.drafted(drafted);
        let was_followed = std::mem::replace(&mut shown.is_followed, true);
        let is_written_now = was_followed && is_written;
        if is_written_now {
            cx.haptic(Haptic::Murmur);
        }
        if grew {
            self.follow_draft(cx);
        }
        cx.notify();
    }

    pub(crate) fn drew(&self, seq: u64) {
        self.drawn.set(widened(self.drawn.get(), seq));
    }

    pub(crate) fn forget_drawn(&self) {
        self.drawn.set(None);
    }

    pub(crate) fn want_earlier(&self, seq: u64) {
        let mut wanted = self.wanted.borrow_mut();
        wanted.earlier = widened(wanted.earlier, seq);
    }

    pub(crate) fn want_later(&self, seq: u64) {
        let mut wanted = self.wanted.borrow_mut();
        wanted.later = widened(wanted.later, seq);
    }

    fn wanted_span(&self) -> Option<(u64, u64, u64)> {
        let shown = self.transcript.ready()?.as_ref()?;
        let (thread, from, next) = (shown.thread.id, shown.from, shown.next());
        let mut wanted = self.wanted.borrow_mut();
        let earlier = wanted.earlier.take().filter(|(first, _)| *first < from);
        if let Some((first, last)) = earlier {
            return Some((thread, first, last.min(from - 1)));
        }
        let (first, last) = wanted.later.take().filter(|(_, last)| *last >= next)?;
        Some((thread, first.max(next), last))
    }

    pub(crate) fn read_wanted(&mut self, cx: &mut Context<Self>) {
        if self.reading_frames.is_some() {
            return;
        }
        let reading = cx.spawn(async move |this, cx| {
            let asked = this.update(cx, |view, cx| {
                let span = view.wanted_span();
                if span.is_none() {
                    view.reading_frames = None;
                }
                span.map(|span| (cx.host(), span))
            });
            let Ok(Some((host, (thread, first, last)))) = asked else {
                return;
            };
            let read = read::frames(host, thread, first, last + 1 - first).await;
            let _ = this.update(cx, |view, cx| {
                view.reading_frames = None;
                match read {
                    Ok(frames) => {
                        if let Some(shown) = shown_mut(&mut view.transcript) {
                            shown.joined(frames);
                        }
                        cx.notify();
                    }
                    Err(refusal) => cx.log_refused("the conversation's frames", &refusal),
                }
                view.read_wanted(cx);
            });
        });
        self.reading_frames = Some(reading);
    }

    pub(crate) fn transcript_scrolled(
        &mut self,
        event: &view::ListScrollEvent,
        cx: &mut Context<Self>,
    ) {
        let visible = &event.visible_range;
        if visible.is_empty() {
            return;
        }
        let page = visible.len() as u64;
        let first_visible = visible.start as u64 + 1;
        let last_visible = visible.end as u64;
        let drawn = self.drawn.get();
        let (first_drawn, last_drawn) = drawn.unwrap_or((first_visible, last_visible));
        let first = first_visible.saturating_sub(page).max(1).min(first_drawn);
        let last = (last_visible + page).max(last_drawn);
        let Some(shown) = shown_mut(&mut self.transcript) else {
            return;
        };
        let dropped = shown.keep(first..=last);
        self.keep_results(cx);
        if dropped {
            cx.notify();
        }
    }

    fn keep_results(&self, cx: &mut Context<Self>) {
        let Some(results) = &self.results else {
            return;
        };
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let read = shown.frames.iter().filter_map(|frame| match &frame.body {
            harness_contract::Body::Read { blob, .. } => Some(*blob),
            _ => None,
        });
        let opened = self.payload.as_ref().and_then(|opened| opened.read);
        let kept: BTreeSet<harness_contract::BlobId> = read.chain(opened).collect();
        results.update(cx, |results, _| results.keep(&kept));
    }

    pub(crate) fn rows_for(&self, thread: &ThreadRow) -> ListState {
        let count = thread.frames as usize + 1;
        let mut rows = self.rows.borrow_mut();
        if let Some((id, state)) = rows.as_ref()
            && *id == thread.id
        {
            let held = state.item_count();
            match held.cmp(&count) {
                Ordering::Less => state.splice(held - 1..held - 1, count - held),
                Ordering::Greater => state.reset(count),
                Ordering::Equal => {}
            }
            return state.clone();
        }
        let state = ListState::new(count, ListAlignment::Bottom, px(0.));
        state.set_follow_mode(FollowMode::Tail);
        *rows = Some((thread.id, state.clone()));
        state
    }

    pub(crate) fn go(&mut self, screen: Screen, cx: &mut Context<Self>) {
        if screen.agent() != self.screen.agent() {
            *self.detail = Loadable::Idle;
            self.setup_draft = SetupDraft::default();
        }
        let another_agent = screen
            .agent()
            .is_some_and(|agent| self.usage.agent != Some(agent));
        if another_agent {
            self.usage = usage::State {
                tab: self.look.first_tab(),
                ..usage::State::default()
            };
        }
        if screen != self.screen {
            self.record.more = 0;
        }
        if screen.thread() != self.screen.thread() {
            self.copied = None;
            self.transcript = Loadable::Idle;
            self.following = None;
            self.drafting = None;
            self.reading_waits = None;
            self.reading_frames = None;
            *self.wanted.borrow_mut() = Wanted::default();
            self.drawn.set(None);
            *self.rows.borrow_mut() = None;
        }
        self.payload = None;
        self.listing = None;
        self.screen = screen;
        self.arming = None;
        self.menu = None;
        self.sheet = None;
        self.conversations_policy.sheet = None;
        self.notice = None;
        self.hand_let_go();
        self.read_screen(cx);
        cx.notify();
    }

    pub(crate) fn parent(&self) -> Screen {
        match self.screen {
            Screen::List | Screen::Agent(_) | Screen::Stats | Screen::Team | Screen::Work => {
                Screen::List
            }
            Screen::Subject => Screen::Work,
            Screen::Create => match (self.draft.again, self.draft.created) {
                (true, Some(agent)) => Screen::Agent(agent),
                _ => Screen::List,
            },
            Screen::Thread(_) => match self.transcript.ready() {
                Some(Some(shown)) => Screen::Agent(shown.thread.agent),
                _ => Screen::List,
            },
            Screen::Part(agent, _) => Screen::Agent(agent),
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
        self.visits.replaces();
        self.go(self.parent(), cx);
    }

    pub(crate) fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    pub(crate) fn depth(&self) -> usize {
        match self.screen {
            Screen::List | Screen::Stats | Screen::Work => 0,
            Screen::Agent(_) | Screen::Team | Screen::Subject => 1,
            Screen::Create => match self.draft.again {
                true => 2,
                false => 1,
            },
            Screen::Thread(_) | Screen::Part(..) => 2,
            Screen::Usage(_) => 3,
        }
    }

    fn place(&self) -> String {
        match self.screen {
            Screen::Thread(thread) | Screen::Usage(thread) => format!("{THREAD_PLACE}{thread}"),
            _ => self.route(),
        }
    }

    fn return_to(&mut self, place: Vec<u8>, cx: &mut Context<Self>) {
        self.visits.returned();
        let place = String::from_utf8(place).unwrap_or_default();
        let thread = place.strip_prefix(THREAD_PLACE);
        match (thread.and_then(|id| id.parse().ok()), place.as_str()) {
            (Some(thread), _) => self.go(Screen::Thread(thread), cx),
            (None, "") => self.go(Screen::List, cx),
            (None, route) => self.open_route(route, cx),
        }
    }

    pub(crate) fn show_sheet(&mut self, sheet: Option<Sheet>, cx: &mut Context<Self>) {
        self.payload = None;
        self.sheet = sheet;
        self.copied = None;
        self.arming = None;
        cx.notify();
    }

    pub(crate) fn copy(&mut self, text: String, cx: &mut Context<Self>) {
        let ask = cx.host().ask::<ClipboardWrite>(text.clone());
        cx.land(ask, |view, copied, cx| {
            match copied {
                Ok(()) => view.copied = Some(text),
                Err(refusal) => {
                    view.notice = Some(format!("Couldn’t copy: {}", design::sentence(&refusal)));
                }
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn just_copied(&self, text: &str) -> bool {
        self.copied.as_deref() == Some(text)
    }

    pub fn route(&self) -> String {
        match self.screen {
            Screen::Agent(agent) => {
                let tab = self.usage.tab.word();
                match self.usage.span.word() {
                    Some(span) => format!("{agent}/{tab}/{span}"),
                    None => format!("{agent}/{tab}"),
                }
            }
            Screen::Part(agent, _) => agent.to_string(),
            Screen::Stats => stats::ROUTE.to_owned(),
            Screen::Work => work::ROUTE.to_owned(),
            Screen::Subject => match &self.subject {
                Some(subject) => format!("{}/{subject}", work::ROUTE),
                None => work::ROUTE.to_owned(),
            },
            _ => String::new(),
        }
    }

    fn settle_showing(&mut self, cx: &mut Context<Self>) {
        let showing = self.route();
        if self.routing.is_none() {
            let (depth, place) = (self.depth(), self.place().into_bytes());
            self.visits.settle(depth, place, cx);
        }
        if self.showing.as_ref() != Some(&showing) {
            self.showing = Some(showing.clone());
            cx.host().notify::<HostShowing>(showing);
        }
    }

    fn open_route(&mut self, route: &str, cx: &mut Context<Self>) {
        if let Some(agent) = links::create_target(route) {
            return self.continue_create(agent, cx);
        }
        if let Some((agent, tab, span)) = links::usage_target(route) {
            self.routing = None;
            self.go(Screen::Agent(agent), cx);
            if let Some(span) = span {
                self.usage_span(span, cx);
            }
            return self.usage_tab(tab, cx);
        }
        if route == stats::ROUTE {
            self.routing = None;
            return self.go(Screen::Stats, cx);
        }
        if let Some(subject) = links::work_target(route) {
            self.routing = None;
            return self.open_work(subject.map(str::to_owned), cx);
        }
        let path: Vec<&str> = route.split('/').collect();
        if let Some((_, conversation)) = harness_contract::conversation_of(&path) {
            self.routing = None;
            return self.go(Screen::Thread(conversation), cx);
        }
        let Some((agent, place)) = links::route_target(route) else {
            self.notice = Some(format!(
                "This view opens no link like “{route}”: open a harness conversation link"
            ));
            cx.notify();
            return;
        };
        let Some(place) = place else {
            self.routing = None;
            return self.go(Screen::Agent(agent), cx);
        };
        let (host, rooms, at) = (cx.host(), self.rooms.clone(), place.clone());
        let finding = async move {
            let found = read::thread_at(host.clone(), agent, at.clone()).await?;
            let names = match found {
                Some(_) => Names::default(),
                None => read::called_at(host, rooms, agent, &at).await?,
            };
            Ok((found, names))
        };
        self.routing = Some(cx.land(finding, move |view, found, cx| {
            view.routing = None;
            match found {
                Ok((Some(thread), _)) => view.go(Screen::Thread(thread), cx),
                Ok((None, names)) => {
                    view.go(Screen::Agent(agent), cx);
                    let called = Called {
                        names: &names,
                        rooms: &view.rooms,
                    };
                    let name = called.name(agent);
                    let place = harness_contract::Place::of_key(&place).map_or_else(
                        || "that place".to_owned(),
                        |place| words::place_label(agent, &place, called),
                    );
                    view.notice = Some(format!("{name} has no conversation in {place} yet."));
                }
                Err(refusal) => {
                    view.notice = Some(format!(
                        "Couldn’t open the link: {}",
                        design::sentence(&refusal)
                    ));
                    cx.notify();
                }
            }
        }));
    }

    fn continue_create(&mut self, agent: u64, cx: &mut Context<Self>) {
        let host = cx.host();
        let named = async move {
            let profile = host
                .query(identity_contract::ask::Profile { number: agent })
                .await?;
            let calls = profile.as_ref().and_then(|profile| match &profile.kind {
                identity_contract::Kind::Program {
                    script: Some(script),
                    ..
                } => Some(script.calls.clone()),
                _ => None,
            });
            let harnessed = match calls {
                Some(calls) => {
                    let mut names = view::renamed::Names::default();
                    names.same(&host, &calls, harness_contract::PROGRAM).await?
                }
                None => false,
            };
            Ok::<_, view::host::Error>((profile, harnessed))
        };
        self.routing = Some(cx.land(named, move |view, read, cx| {
            view.routing = None;
            match read {
                Ok((Some(profile), harnessed)) => match &profile.kind {
                    identity_contract::Kind::Program {
                        script: Some(_), ..
                    } if harnessed => view.go(Screen::Agent(agent), cx),
                    identity_contract::Kind::Program {
                        manager,
                        category: identity_contract::Category::Agent,
                        script: None,
                        ..
                    } if Some(*manager) == view.me => view.resume(agent, &profile.name, cx),
                    _ => {
                        view.notice = Some(format!(
                            "{} isn't an agent of yours waiting for harness.",
                            profile.name
                        ));
                        cx.notify();
                    }
                },
                Ok((None, _)) => {
                    view.notice = Some(format!("No account {agent} to hand to harness."));
                    cx.notify();
                }
                Err(refusal) => {
                    view.notice = Some(format!(
                        "Couldn’t open the link: {}",
                        design::sentence(&refusal)
                    ));
                    cx.notify();
                }
            }
        }));
    }

    pub(crate) fn read_pick(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.providers,
            |_, reading| read::providers(reading.host()),
            Self::read_pick,
            Self::read_models,
        );
    }

    fn picked_provider(&self) -> Option<String> {
        match self.active_screen() {
            Screen::Create => self.draft.provider.clone(),
            Screen::Team => self.team_provider(),
            _ => self.setup_draft.provider.clone(),
        }
    }

    pub(crate) fn pick_provider(&mut self, cx: &mut Context<Self>) {
        self.listing = None;
        self.read_models(cx);
    }

    pub(crate) fn read_models(&mut self, cx: &mut Context<Self>) {
        let Some(provider) = self.picked_provider() else {
            return;
        };
        if self.listing.as_ref() != Some(&provider) {
            self.listing = Some(provider.clone());
            self.list_models(provider.clone(), cx);
        }
        cx.reread(
            self,
            |view| &mut view.models,
            move |_, reading| read::models(reading.host(), provider),
            Self::read_models,
        );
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

    fn list_models(&mut self, provider: String, cx: &mut Context<Self>) {
        self.read_models(cx);
        let host = cx.host();
        let list = harness_contract::Op::ListModels { provider };
        let asking = async move { host.ask::<Submit<harness_contract::Contract>>(list).await };
        cx.land(asking, |_, asked, cx| match asked {
            Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => {
                cx.log_refused("a provider's list of models", &refusal)
            }
            Ok(_) => {}
        })
        .detach();
    }

    pub(crate) fn begin_rename(&mut self, agent: u64, cx: &mut Context<Self>) {
        self.rename = TextField::new(self.agent_name(agent));
        self.arming = Some(Arm::Rename(agent));
        cx.notify();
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
            menu.at = Some(button.bottom_left());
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
        match arm {
            Arm::Suspend(_) | Arm::Resume(_) => self.act(arm, cx),
            Arm::Remove(_) | Arm::Revoke(_) | Arm::Rename(_) | Arm::Close(_) => {
                self.arming = Some(arm);
                cx.notify();
            }
        }
    }

    pub(crate) fn act(&mut self, arm: Arm, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        let name = self.rename.text().trim().to_owned();
        let unnamed = matches!(arm, Arm::Rename(_)) && name.is_empty();
        if unnamed {
            self.notice = Some("Name the agent.".to_owned());
            return cx.notify();
        }
        self.doing = Some(match arm {
            Arm::Remove(agent) => format!("Taking {} back", self.agent_name(agent)),
            Arm::Close(_) => "Closing the conversation".to_owned(),
            Arm::Rename(agent) => format!("Renaming {}", self.agent_name(agent)),
            Arm::Suspend(agent) => format!("Suspending {}", self.agent_name(agent)),
            Arm::Resume(agent) => format!("Resuming {}", self.agent_name(agent)),
            Arm::Revoke(agent) => format!("Revoking {}", self.agent_name(agent)),
        });
        let acted =
            move |view: &mut Self, answer, cx: &mut Context<Self>| view.acted(arm, answer, cx);
        let op = match arm {
            Arm::Close(thread) => {
                let op = harness_contract::Op::Close { thread };
                self.acting = Some(cx.land(
                    cx.host().ask::<Submit<harness_contract::Contract>>(op),
                    acted,
                ));
                return cx.notify();
            }
            Arm::Remove(account) => identity_contract::Op::SetScript {
                account,
                script: None,
            },
            Arm::Rename(account) => identity_contract::Op::SetName { account, name },
            Arm::Suspend(account) => identity_contract::Op::Suspend { account },
            Arm::Resume(account) => identity_contract::Op::Resume { account },
            Arm::Revoke(account) => identity_contract::Op::Revoke { account },
        };
        self.acting = Some(cx.land(cx.host().ask::<Submit<Identity>>(op), acted));
        cx.notify();
    }

    pub(crate) fn converse(&mut self, op: harness_contract::Op, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        self.doing = Some(
            match op {
                harness_contract::Op::ForkThread { .. } => "Forking the conversation",
                harness_contract::Op::ClaimConversations { .. } => {
                    "Claiming who starts its conversations"
                }
                _ => "Starting a new conversation",
            }
            .to_owned(),
        );
        self.sheet = None;
        let submit = cx.host().ask::<Submit<harness_contract::Contract>>(op);
        self.acting = Some(cx.land(submit, |view, answer, cx| {
            view.acting = None;
            view.doing = None;
            match applied(answer) {
                Ok(_) => view.read_screen(cx),
                Err(problem) => view.notice = Some(problem),
            }
            cx.notify();
        }));
        cx.notify();
    }

    fn acted(&mut self, arm: Arm, answer: Result<Submitted, Error>, cx: &mut Context<Self>) {
        self.acting = None;
        self.doing = None;
        self.arming = None;
        self.sheet = None;
        match (applied(answer), arm) {
            (Ok(_), Arm::Remove(_)) => self.go(Screen::List, cx),
            (
                Ok(_),
                Arm::Close(_) | Arm::Rename(_) | Arm::Suspend(_) | Arm::Resume(_) | Arm::Revoke(_),
            ) => self.read_screen(cx),
            (Err(problem), _) => self.notice = Some(problem),
        }
        cx.notify();
    }

    fn read_results_again(&self, cx: &mut Context<Self>) {
        if let Some(results) = &self.results {
            results.update(cx, |results, cx| results.read_again(cx));
        }
    }

    pub(crate) fn read_result(
        &self,
        blob: &harness_contract::BlobId,
        cx: &mut Context<Self>,
    ) -> results::Kept {
        let Some(kept) = self.results.as_ref() else {
            return results::Kept::Reading;
        };
        kept.update(cx, |kept, cx| kept.get(blob, cx))
    }

    pub(crate) fn author_face(
        &self,
        body: &harness_contract::Body,
        cx: &mut Context<Self>,
    ) -> Wearer {
        let author = match body {
            #[allow(deprecated)]
            harness_contract::Body::Post { author, .. }
            | harness_contract::Body::Light { author, .. } => Some(author),
            harness_contract::Body::Heard { items } => {
                items.first().map(|told| &told.envelope.author)
            }
            _ => None,
        };
        match author {
            Some(author) => self.faces().by(author, cx),
            None => Wearer::program("harness"),
        }
    }

    pub(crate) fn agent_name(&self, agent: u64) -> String {
        self.called().name(agent)
    }

    pub(crate) fn faces(&self) -> &Faces {
        self.accounts.faces()
    }

    pub(crate) fn called(&self) -> Called<'_> {
        Called {
            names: self.accounts.names(),
            rooms: &self.rooms,
        }
    }

    fn settle_title(&mut self, cx: &mut Context<Self>) {
        let title = match self.screen {
            Screen::List => String::new(),
            Screen::Create if self.draft.again => format!("Edit {}", self.draft.name.text()),
            Screen::Create => "Create an agent".to_owned(),
            Screen::Team => team::TITLE.to_owned(),
            Screen::Stats => "Stats".to_owned(),
            Screen::Work => "Work".to_owned(),
            Screen::Subject => self.subject_title(),
            Screen::Agent(agent) | Screen::Part(agent, _) => self.agent_name(agent),
            Screen::Thread(id) | Screen::Usage(id) => match self.transcript.ready() {
                Some(Some(shown)) => format!(
                    "{} · {}",
                    self.agent_name(shown.thread.agent),
                    words::conversation_label(&shown.thread, self.called())
                ),
                _ => format!("Conversation {id}"),
            },
        };
        if self.title.as_deref() != Some(title.as_str()) {
            cx.host().notify::<HostTitle>(title.clone());
            self.title = Some(title);
        }
    }
}

#[cfg(test)]
mod tests;
