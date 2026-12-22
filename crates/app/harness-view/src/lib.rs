//! Agents: harness's agents and how each worked: the list, an agent (its conversations, its setup,
//! its front matter edited by `setup`), a transcript (`timeline`),
//! the create and edit form (`create`), who may act (`policies`); `read` reads, `ui` draws both.
mod context;
mod create;
mod links;
mod policies;
mod read;
mod results;
mod setup;
mod stats;
mod timeline;
mod tokens;
mod turns;
mod ui;
mod usage;
mod words;

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::methods::{ClipboardWrite, HostShowing, Submitted};
use view::prelude::*;

use create::Draft;
use harness::{Asking, ThreadRow, Written};
use identity::Identity;
use read::{Detail, Roster, Shown, Touched, Transcript};
use setup::SetupDraft;

#[derive(Default, Serialize, Deserialize)]
pub struct Agents {
    screen: Screen,
    #[serde(skip)]
    desktop: bool,
    draft: Draft,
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
    chain: String,
    #[serde(skip)]
    roster: Reread<Roster>,
    #[serde(skip)]
    cards_moved: read::Moved,
    #[serde(skip)]
    reading_cards: Option<Task<()>>,
    #[serde(skip)]
    detail: Reread<Detail>,
    #[serde(default)]
    usage: usage::State,
    #[serde(default)]
    tokens: tokens::State,
    #[serde(skip)]
    stats: stats::State,
    #[serde(skip)]
    context: context::State,
    #[serde(skip)]
    turns: turns::State,
    #[serde(skip)]
    transcript: Loadable<Option<Transcript>>,
    #[serde(skip)]
    providers: Loadable<Vec<read::Provided>>,
    #[serde(skip)]
    models: Loadable<read::Offered>,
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
    now: Rc<Cell<u64>>,
    #[serde(skip)]
    touched: Touched,
    #[serde(skip)]
    following: Option<Task<()>>,
    #[serde(skip)]
    reading_frames: Option<Task<()>>,
    #[serde(skip)]
    shown: Shown,
    #[serde(skip)]
    more: Option<Task<()>>,
    #[serde(skip)]
    wanted: RefCell<Wanted>,
    #[serde(skip)]
    drawn: Cell<Option<(u64, u64)>>,
    #[serde(skip)]
    rows: RefCell<Option<(u64, ListState)>>,
    #[serde(skip)]
    width: f32,
    #[serde(skip)]
    rem: f32,
    #[serde(skip)]
    conversations_policy: policy_view::Editing<Self>,
    #[serde(skip)]
    pictures: Option<Entity<view::pictures::Pictures>>,
    #[serde(skip)]
    results: Option<Entity<results::Results>>,
    #[serde(skip)]
    showing: Option<String>,
    #[serde(skip)]
    pub(crate) visits: view::Visits,
}

const THREAD_PLACE: &str = "thread/";

pub(crate) type Picture = Option<std::sync::Arc<view::Image>>;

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
    Agent(u64),
    Thread(u64),
    Part(u64, Part),
    Usage(u64),
    Stats,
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
    standing: identity::Standing,
) -> (&'static str, &'static str, Arm) {
    match standing {
        identity::Standing::Suspended => ("resume", "Resume", Arm::Resume(agent)),
        identity::Standing::Active | identity::Standing::Revoked => {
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

fn shown_mut(slot: &mut Loadable<Option<Transcript>>) -> Option<&mut Transcript> {
    match slot {
        Loadable::Ready(Some(shown)) | Loadable::Reloading(Some(shown), _) => Some(shown),
        _ => None,
    }
}

fn moves_detail(detail: &Loadable<Detail>, agent: u64, wrote: &Written) -> bool {
    match wrote {
        Written::Agent(number) => *number == agent,
        Written::Route => true,
        Written::Thread(id) | Written::Tally(id) | Written::Topic(id) => match detail.ready() {
            Some(detail) => detail.threads.iter().any(|(thread, _)| thread.id == *id),
            None => true,
        },
        Written::Frame { .. }
        | Written::Call { .. }
        | Written::Held(_)
        | Written::Withheld(_)
        | Written::Partial(_)
        | Written::Armed(_) => false,
        Written::FinalError { agent: number, .. } => *number == agent,
    }
}

fn touched_of(thread: u64, agent: Option<u64>, written: &[Written]) -> Touched {
    let mut touched = Touched::default();
    for wrote in written {
        match wrote {
            Written::Thread(id) => touched.row |= *id == thread,
            Written::Frame { thread: id, .. } => touched.frames |= *id == thread,
            Written::Call { thread: id, call } => {
                if *id == thread {
                    touched.calls.insert(call.clone());
                }
            }
            Written::Held(id) => touched.held |= *id == thread,
            Written::Withheld(id) => touched.withheld |= *id == thread,
            Written::Partial(id) => touched.partial |= *id == thread,
            Written::Topic(id) => touched.topic |= *id == thread,
            Written::Tally(id) => touched.tally |= *id == thread,
            Written::Agent(number) => touched.setup |= agent == Some(*number),
            Written::Route => touched.setup = true,
            Written::Armed(id) => touched.armed |= *id == thread,
            Written::FinalError { thread: id, .. } => touched.failing |= *id == thread,
        }
    }
    touched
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
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.pictures.is_none() {
            self.pictures = Some(cx.new(|_| view::pictures::Pictures::default()));
        }
        if self.results.is_none() {
            self.results = Some(cx.new(|_| results::Results::default()));
        }
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                if (view.me, &view.chain) != (session.account, &session.chain_id) {
                    let reader = view.me != session.account;
                    if view.chain != session.chain_id {
                        view.rooms.borrow_mut().clear();
                    }
                    view.me = session.account;
                    view.chain = session.chain_id;
                    if reader {
                        // another reader's roster: the one being read is the last one's
                        *view.roster = Loadable::Idle;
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
            Ok(head) => view.ticked(head.time, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<harness::Harness>>((), |view, change, cx| match change {
            Ok(Some(change)) => view.heard(&change, cx),
            Ok(None) => view.refresh(cx),
            Err(refusal) => cx.log_refused("harness's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<Identity>>((), |view, change, cx| match change {
            Ok(Some(change)) => {
                view.accounts_moved(&change);
                view.reread_cards(cx);
                view.elsewhere(cx);
            }
            Ok(None) => {
                view.read_roster(cx);
                view.elsewhere(cx);
            }
            Err(refusal) => cx.log_refused("identity's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<model::Model>>((), |view, change, cx| match change {
            Ok(change) => {
                view.providers_moved(change.as_ref());
                view.reread_cards(cx);
                view.elsewhere(cx);
            }
            Err(refusal) => cx.log_refused("model's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<files::Files>>((), |view, change, cx| match change {
            Ok(_) => {
                view.cards_moved.files = true;
                view.reread_cards(cx);
                view.elsewhere(cx);
            }
            Err(refusal) => cx.log_refused("files's live heads", &refusal),
        })
        .detach();
        cx.follow::<Changes<ownership::Ownership>>((), |view, change, cx| match change {
            Ok(change) => view.ownership_moved(change, cx),
            Err(refusal) => cx.log_refused("ownership's live heads", &refusal),
        })
        .detach();
        self.refresh(cx);
    }
}

impl Render for Agents {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.width = window.viewport_size().width.into();
        self.rem = window.rem_size().into();
        let previous = self.active_screen();
        self.desktop = !window.touch();
        if self.active_screen() != previous {
            self.read_screen(cx);
        }
        self.settle_title(cx);
        self.settle_showing(cx);
        self.settle_policies(cx);
        match self.desktop {
            true => ui::render(self, cx),
            false => ui::phone::render(self, cx),
        }
    }
}

impl Agents {
    fn active_screen(&self) -> Screen {
        match self.screen {
            Screen::List if self.desktop => Screen::Stats,
            screen => screen,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        self.read_roster(cx);
        self.read_screen(cx);
    }

    fn heard(&mut self, change: &Change, cx: &mut Context<Self>) {
        let written: Vec<Written> = change
            .keys
            .iter()
            .filter_map(|key| harness::written(key.as_slice()))
            .collect();
        self.cards_written(&written);
        self.reread_cards(cx);
        let spent = written
            .iter()
            .any(|wrote| matches!(wrote, Written::Tally(_)));
        if spent {
            self.read_tokens(cx);
        }
        match self.active_screen() {
            Screen::Agent(agent) | Screen::Part(agent, _) => {
                let moved = written
                    .iter()
                    .any(|wrote| moves_detail(&self.detail, agent, wrote));
                if moved {
                    self.read_detail(agent, cx);
                }
            }
            Screen::Thread(thread) | Screen::Usage(thread) => {
                let agent = self
                    .transcript
                    .ready()
                    .and_then(Option::as_ref)
                    .map(|shown| shown.thread.agent);
                self.follow_transcript(touched_of(thread, agent, &written), cx);
            }
            Screen::Create => {
                if written.contains(&Written::Route) {
                    self.read_screen(cx);
                }
            }
            Screen::Stats => {
                let spent_or_failed = written
                    .iter()
                    .any(|wrote| matches!(wrote, Written::Tally(_) | Written::FinalError { .. }));
                if spent_or_failed {
                    self.read_stats(cx);
                }
            }
            Screen::List => {}
        }
    }

    fn elsewhere(&mut self, cx: &mut Context<Self>) {
        match self.screen {
            Screen::Thread(_) | Screen::Usage(_) => {
                let touched = Touched {
                    setup: true,
                    ..Touched::default()
                };
                self.follow_transcript(touched, cx);
            }
            _ => self.read_screen(cx),
        }
    }

    // a new head: its time is now, which says how long ago each conversation moved
    fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        self.now.set(time);
        if self.usage.interval.is_none() {
            self.read_usage(cx);
        }
        self.tokens_ticked(cx);
        self.stats_ticked(cx);
        let drawn = self.roster.ready().map(|roster| roster.now);
        let reads_otherwise = drawn.is_some_and(|drawn| self.ages_read_otherwise(drawn, time));
        if !reads_otherwise {
            return;
        }
        if let Some(roster) = self.roster.ready_mut() {
            roster.now = time;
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
            .flat_map(|data| &data.tables)
            .flat_map(|(_, ranked)| &ranked.rows)
            .map(|row| row.stat.last);
        cards
            .chain(threads)
            .chain(usage_rows)
            .any(|then| design::ago(drawn, then) != design::ago(later, then))
    }

    fn cards_written(&mut self, written: &[Written]) {
        let served = self.roster.ready().map(Roster::serving).unwrap_or_default();
        let moved = &mut self.cards_moved;
        for wrote in written {
            match wrote {
                Written::Agent(agent) | Written::FinalError { agent, .. } => {
                    moved.agents.insert(*agent);
                }
                Written::Thread(thread) | Written::Topic(thread) | Written::Armed(thread) => {
                    moved.threads.insert(*thread);
                }
                Written::Route => moved.agents.extend(served.iter().map(|(agent, ..)| *agent)),
                _ => {}
            }
        }
    }

    fn accounts_moved(&mut self, change: &Change) {
        if self.roster.ready().is_some() {
            let written = identity::written::accounts(&change.keys);
            self.cards_moved.accounts.extend(written);
        }
    }

    fn providers_moved(&mut self, change: Option<&Change>) {
        let Some(roster) = self.roster.ready() else {
            return;
        };
        for (_, provider, _) in roster.serving() {
            let ready = model::ask::Ready {
                provider: provider.clone(),
            };
            let touched = change.is_none_or(|change| change.touches::<model::Model, _>(&ready));
            if touched {
                self.cards_moved.providers.insert(provider);
            }
        }
    }

    fn reread_cards(&mut self, cx: &mut Context<Self>) {
        let nothing_to_read_now = self.reading_cards.is_some() || self.cards_moved.is_empty();
        if nothing_to_read_now {
            return;
        }
        let Some(roster) = self.roster.ready() else {
            self.cards_moved = read::Moved::default();
            return self.read_roster(cx);
        };
        let (configs, serving) = (roster.configs(), roster.serving());
        let moved = std::mem::take(&mut self.cards_moved);
        let read = read::cards_of(
            cx.host(),
            self.rooms.clone(),
            moved.clone(),
            configs,
            serving,
        );
        let task = cx.spawn(async move |this, cx| {
            let landed = read.await;
            let _ = this.update(cx, |view, cx| view.cards_landed(landed, moved, cx));
        });
        self.reading_cards = Some(task);
    }

    fn cards_landed(
        &mut self,
        landed: Result<read::Landed, Error>,
        taken: read::Moved,
        cx: &mut Context<Self>,
    ) {
        self.reading_cards = None;
        let landed = match landed {
            Ok(landed) => landed,
            Err(refusal) => {
                self.cards_moved.merge(taken);
                return cx.log_refused("an agent's card", &refusal);
            }
        };
        if let Some(roster) = self.roster.ready_mut() {
            let (moved, stale) = roster.put(landed);
            self.cards_moved.agents.extend(stale);
            if moved {
                cx.notify();
            }
        }
        self.reread_cards(cx);
    }

    // a change heard while the roster or the agent is read reads it once more when
    // that read lands
    fn read_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.roster,
            |view, cx| read::roster(cx.host(), view.rooms.clone(), view.now.clone()),
            Self::read_roster,
        );
    }

    fn read_detail(&mut self, agent: u64, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.detail,
            move |view, cx| {
                let shown = view.shown_of(agent);
                read::detail(cx.host(), agent, view.me, view.rooms.clone(), shown)
            },
            Self::read_screen,
        );
    }

    fn shown_of(&self, agent: u64) -> Shown {
        match self.shown.agent == agent {
            true => self.shown,
            false => Shown {
                agent,
                ..Shown::default()
            },
        }
    }

    fn show_sessions(&mut self, agent: u64, closed: bool, cx: &mut Context<Self>) {
        self.shown = Shown {
            agent,
            closed,
            asked: None,
        };
        self.more = None;
        self.read_detail(agent, cx);
    }

    fn read_more(&mut self, agent: u64, cx: &mut Context<Self>) {
        if self.more.is_some() {
            return;
        }
        let Some(detail) = self.detail.ready() else {
            return;
        };
        let Some(after) = detail.next.clone() else {
            return;
        };
        let closed = detail.closed;
        let read = read::more(cx.host(), agent, closed, after, self.rooms.clone());
        self.more = Some(cx.land(read, move |view, page, cx| {
            view.more = None;
            match page {
                Ok(page) => {
                    let landed = view
                        .detail
                        .ready_mut()
                        .filter(|detail| detail.agent == agent && detail.closed == closed);
                    if let Some(detail) = landed {
                        detail.took(page);
                        view.shown = Shown {
                            agent,
                            closed,
                            asked: Some(detail.threads.len() as u64),
                        };
                    }
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("the agent's next conversations", &refusal),
            }
        }));
    }

    fn read_screen(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        match self.active_screen() {
            Screen::List => {}
            Screen::Stats => self.read_stats(cx),
            Screen::Create => {
                if let Some(provider) = self.draft.provider.clone() {
                    let models = read::models(host.clone(), provider);
                    cx.load(self, models, |view| &mut view.models);
                }
                cx.load(self, read::providers(host), |view| &mut view.providers)
            }
            Screen::Agent(agent) | Screen::Part(agent, _) => {
                self.read_detail(agent, cx);
                self.read_usage(cx);
            }
            Screen::Thread(thread) | Screen::Usage(thread) => self.open_transcript(thread, cx),
        }
    }

    fn open_transcript(&mut self, thread: u64, cx: &mut Context<Self>) {
        self.read_results_again(cx);
        let open = read::transcript(cx.host(), thread, self.rooms.clone());
        let task = cx.land(open, |view, opened, cx| {
            let held = shown_mut(&mut view.transcript).map(Transcript::release_run);
            view.transcript = Loadable::from(opened);
            if let Some((shown, held)) = shown_mut(&mut view.transcript).zip(held) {
                shown.hold_run(held);
            }
            view.read_delta(cx);
            view.follow_context(cx);
            view.follow_turns(cx);
            cx.notify();
        });
        self.transcript = match self.transcript.take() {
            Loadable::Ready(shown) | Loadable::Reloading(shown, _) => {
                Loadable::Reloading(shown, task)
            }
            Loadable::Idle | Loadable::Loading(_) | Loadable::Failed(_) => {
                cx.notify();
                Loadable::Loading(task)
            }
        };
    }

    fn follow_transcript(&mut self, touched: Touched, cx: &mut Context<Self>) {
        self.read_results_again(cx);
        self.touched.add(touched);
        self.read_delta(cx);
    }

    fn read_delta(&mut self, cx: &mut Context<Self>) {
        if self.following.is_some() {
            return;
        }
        let Some(Some(shown)) = self.transcript.ready() else {
            return;
        };
        let thread = shown.thread.id;
        let touched = std::mem::take(&mut self.touched);
        if !touched.any() {
            return;
        }
        let read = read::delta(cx.host(), thread, touched, shown.seen());
        self.following = Some(cx.land(read, |view, delta, cx| {
            view.following = None;
            match delta {
                Ok(delta) => {
                    if let Some(shown) = shown_mut(&mut view.transcript) {
                        shown.moved(delta);
                    }
                    view.follow_context(cx);
                    view.follow_turns(cx);
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("the conversation's changes", &refusal),
            }
            view.read_delta(cx);
        }));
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
            harness::Body::Read { blob, .. } => Some(*blob),
            _ => None,
        });
        let opened = self.payload.as_ref().and_then(|opened| opened.read);
        let kept: BTreeSet<harness::BlobId> = read.chain(opened).collect();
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
            self.usage = usage::State::default();
        }
        if screen.thread() != self.screen.thread() {
            self.copied = None;
            self.transcript = Loadable::Idle;
            self.touched = Touched::default();
            self.following = None;
            self.reading_frames = None;
            *self.wanted.borrow_mut() = Wanted::default();
            self.drawn.set(None);
            *self.rows.borrow_mut() = None;
        }
        self.payload = None;
        self.screen = screen;
        self.arming = None;
        self.menu = None;
        self.sheet = None;
        self.conversations_policy.sheet = None;
        self.notice = None;
        self.read_screen(cx);
        cx.notify();
    }

    pub(crate) fn parent(&self) -> Screen {
        match self.screen {
            Screen::List => Screen::List,
            Screen::Agent(_) | Screen::Stats => Screen::List,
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
            Screen::List | Screen::Stats => 0,
            Screen::Agent(_) => 1,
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
        let path: Vec<&str> = route.split('/').collect();
        if let Some((_, conversation)) = harness::conversation_of(&path) {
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
        let finding = read::thread_at(cx.host(), agent, place.clone());
        self.routing = Some(cx.land(finding, move |view, found, cx| {
            view.routing = None;
            match found {
                Ok(Some(thread)) => view.go(Screen::Thread(thread), cx),
                Ok(None) => {
                    view.go(Screen::Agent(agent), cx);
                    let roster = view.roster.ready();
                    let name = roster.map_or_else(|| format!("Agent {agent}"), |r| r.name(agent));
                    let place = words::place_label(agent, &place, roster);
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
            let profile = host.query(identity::ask::Profile { number: agent }).await?;
            let calls = profile.as_ref().and_then(|profile| match &profile.kind {
                identity::Kind::Program {
                    script: Some(script),
                    ..
                } => Some(script.calls.clone()),
                _ => None,
            });
            let harnessed = match calls {
                Some(calls) => {
                    let mut names = view::renamed::Names::default();
                    names.same(&host, &calls, harness::PROGRAM).await?
                }
                None => false,
            };
            Ok::<_, view::host::Error>((profile, harnessed))
        };
        self.routing = Some(cx.land(named, move |view, read, cx| {
            view.routing = None;
            match read {
                Ok((Some(profile), harnessed)) => match &profile.kind {
                    identity::Kind::Program {
                        script: Some(_), ..
                    } if harnessed => view.go(Screen::Agent(agent), cx),
                    identity::Kind::Program {
                        manager,
                        category: identity::Category::Agent,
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

    pub(crate) fn pick_provider(&mut self, provider: String, cx: &mut Context<Self>) {
        self.draft.provider = Some(provider.clone());
        let listed = self
            .models
            .ready()
            .is_some_and(|offered| offered.provider == provider);
        if !listed {
            let host = cx.host();
            cx.load(self, read::listed(host, provider), |view| &mut view.models);
        }
        cx.notify();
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
                let op = harness::Op::Close { thread };
                self.acting = Some(cx.land(cx.host().ask::<Submit<harness::Harness>>(op), acted));
                return cx.notify();
            }
            Arm::Remove(account) => identity::Op::SetScript {
                account,
                script: None,
            },
            Arm::Rename(account) => identity::Op::SetName { account, name },
            Arm::Suspend(account) => identity::Op::Suspend { account },
            Arm::Resume(account) => identity::Op::Resume { account },
            Arm::Revoke(account) => identity::Op::Revoke { account },
        };
        self.acting = Some(cx.land(cx.host().ask::<Submit<Identity>>(op), acted));
        cx.notify();
    }

    pub(crate) fn converse(&mut self, op: harness::Op, cx: &mut Context<Self>) {
        if self.acting.is_some() {
            return;
        }
        self.doing = Some(
            match op {
                harness::Op::ForkThread { .. } => "Forking the conversation",
                harness::Op::ClaimConversations { .. } => "Claiming who starts its conversations",
                _ => "Starting a new conversation",
            }
            .to_owned(),
        );
        self.sheet = None;
        let submit = cx.host().ask::<Submit<harness::Harness>>(op);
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

    pub(crate) fn home(&self) -> Option<&str> {
        let me = self.me?;
        self.roster.ready()?.names.get(&me).map(String::as_str)
    }

    pub(crate) fn picture(&self, number: u64, cx: &mut Context<Self>) -> Picture {
        let blob = self.roster.ready()?.avatars.get(&number)?;
        let pictures = self.pictures.as_ref()?;
        pictures.update(cx, |pictures, cx| pictures.get(blob, cx))
    }

    fn read_results_again(&self, cx: &mut Context<Self>) {
        if let Some(results) = &self.results {
            results.update(cx, |results, cx| results.read_again(cx));
        }
    }

    pub(crate) fn read_result(
        &self,
        blob: &harness::BlobId,
        cx: &mut Context<Self>,
    ) -> results::Kept {
        let Some(kept) = self.results.as_ref() else {
            return results::Kept::Reading;
        };
        kept.update(cx, |kept, cx| kept.get(blob, cx))
    }

    pub(crate) fn author_picture(&self, body: &harness::Body, cx: &mut Context<Self>) -> Picture {
        match body {
            #[allow(deprecated)]
            harness::Body::Post {
                author: harness::Principal::Account(number),
                ..
            }
            | harness::Body::Light {
                author: harness::Principal::Account(number),
                ..
            } => self.picture(*number, cx),
            harness::Body::Heard { items } => match items.first().map(|told| &told.envelope.author)
            {
                Some(harness::Principal::Account(number)) => self.picture(*number, cx),
                Some(harness::Principal::Root) | None => None,
            },
            _ => None,
        }
    }

    pub(crate) fn agent_name(&self, agent: u64) -> String {
        self.roster
            .ready()
            .map_or_else(|| format!("account {agent}"), |roster| roster.name(agent))
    }

    fn settle_title(&mut self, cx: &mut Context<Self>) {
        let roster = self.roster.ready();
        let title = match self.screen {
            Screen::List => String::new(),
            Screen::Create if self.draft.again => format!("Edit {}", self.draft.name.text()),
            Screen::Create => "Create an agent".to_owned(),
            Screen::Stats => "Stats".to_owned(),
            Screen::Agent(agent) | Screen::Part(agent, _) => self.agent_name(agent),
            Screen::Thread(id) | Screen::Usage(id) => match self.transcript.ready() {
                Some(Some(shown)) => format!(
                    "{} · {}",
                    self.agent_name(shown.thread.agent),
                    words::conversation_label(&shown.thread, roster)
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

export_view!(Agents);

#[cfg(test)]
mod tests;
