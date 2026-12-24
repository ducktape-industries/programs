//! Members: every account the `identity` program holds, grouped people,
//! then agents, then programs, and one account read in full: its bio, its
//! devices, the agents it manages and what its keys signed lately.
//!
//! Two trees draw it over this one model, and the root picks one per frame
//! by the device's pointer (`window.touch()`, in `Render::render`), never
//! by width:
//!
//! - under a pointer, the desk (`ui`): the list, and the chosen account
//!   docked beside it or floating over it when the window is narrow;
//! - under a finger, the phone (`ui::phone`): the Expo app's two screens,
//!   the roster and one member, a page at a time with Back.
//!
//! The model holds what both trees read (the roster's state, the page
//! stack, the links and the badges), and `words` every
//! sentence they show; neither tree imports from the other.
//!
//! An account's own things are changed in Settings. What the reader does here
//! is about someone else: report the account, block it and, for whoever runs
//! the network, suspend it (`trust`, over `trust_view`'s dialogs); and set a
//! status (`status`). The list pages through `identity`'s people, agents and
//! programs apart, a typed name asks identity which accounts go by it, and
//! only the account shown is read whole, with its keys' seats from `valset`
//! and what it did lately from the `activity` program (`activity`).
//!
//! Only what the reader chose, and the account shown (`Row`), are kept
//! across a snapshot; the lists are read anew.
mod activity;
mod owned;
mod status;
mod trust;
mod ui;
mod words;

use identity_contract::{Account, Face, Sort};
use programs_contract::PageRequest;
use serde::{Deserialize, Serialize};
use view::accounts::{Accounts, Counts, Found, Names, Principal, Read};
use view::design::{self, Ladder, Pages};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Paged, Reading, Stateful};

pub use activity::Recent;

#[derive(Serialize, Deserialize)]
pub struct Members {
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    lists: Vec<Paged<Face, Members>>,
    #[serde(skip)]
    counts: Counts,
    #[serde(skip)]
    found: Found,
    account: Reread<Option<Row>>,
    #[serde(skip)]
    managed: Option<Paged<Face, Members>>,
    #[serde(skip)]
    status: status::State,
    filter: TextField,
    /// the kind chip that is on; `None` is All. It and the filter narrow the
    /// list together and never touch the page shown.
    only: Option<Group>,
    /// where the reader is: the roster, or one member over it. The member
    /// is the detail the desktop docks or floats beside the list, kept while
    /// the filter hides its row; on a phone it is the page shown, and Back
    /// pops it.
    pages: Pages<Page>,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    chat: view::Running,
    /// the phone's filter field is open in the title row, in the title's
    /// place
    filtering: bool,
    /// the row the arrows rest on in the phone's roster, where moving them
    /// opens nothing; `None` until they move
    #[serde(skip)]
    cursor: Option<usize>,
    /// the reader's own account, from the session
    #[serde(skip)]
    me: Option<u64>,
    /// the key this device signs with (hex), from the session: its device
    /// row says it is this phone
    #[serde(skip)]
    signer: String,
    /// the chain links are minted on, from the session
    #[serde(skip)]
    chain: String,
    /// what the selected account signed lately; read again on restore
    #[serde(skip)]
    activity: Loadable<Recent>,
    /// each account's activity as last read: an account chosen again shows
    /// it at once (the arrows run down the list and back) while `rereading`
    /// reads it anew
    #[serde(skip)]
    seen: std::collections::HashMap<u64, Recent>,
    #[serde(skip)]
    rereading: Option<Task<()>>,
    #[serde(skip)]
    signs: Option<Vec<Vec<u8>>>,
    /// the device's pointer is a finger, read from the window each render:
    /// a phone's activity rows are titled by what each transaction did
    #[serde(skip)]
    touch: bool,
    /// the list's dragged width; `None` until the first drag
    #[serde(skip)]
    list: Option<f32>,
    #[serde(skip)]
    owned: owned::Owned,
    #[serde(skip)]
    moderation: trust::Moderation,
}

impl Default for Members {
    fn default() -> Self {
        Self {
            accounts: Accounts::default(),
            lists: Vec::new(),
            counts: Counts::default(),
            found: Found::default(),
            account: Reread::default(),
            managed: None,
            status: status::State::default(),
            filter: TextField::default(),
            only: None,
            pages: Pages::root(Page::Roster),
            visits: Default::default(),
            chat: Default::default(),
            filtering: false,
            cursor: None,
            me: None,
            signer: String::new(),
            chain: String::new(),
            activity: Loadable::default(),
            seen: Default::default(),
            rereading: None,
            signs: None,
            touch: false,
            list: None,
            owned: owned::Owned::default(),
            moderation: trust::Moderation::default(),
        }
    }
}

/// A page of the view's stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    /// every account
    Roster,
    /// one account, by its number
    Member(u64),
    // one ownership group, by its id
    Group(u64),
    // one ownership policy, by its id
    Policy(u64),
}

/// What the roster has to show.
pub(crate) enum Roster<'a> {
    /// the groups the filter and the chip let through, in order, none empty
    Rows(Vec<Listed<'a>>),
    /// the first read is on its way
    Reading,
    Refused(&'a Error),
    /// nobody to show
    Empty {
        /// the empty state's element id
        id: &'static str,
        /// what is missing
        title: &'static str,
        /// and why
        detail: String,
    },
}

/// One group's accounts, as far as they are read.
pub(crate) struct Listed<'a> {
    pub(crate) group: Group,
    pub(crate) faces: Vec<&'a Face>,
    pub(crate) count: String,
    pub(crate) goes_on: bool,
}

/// The list's three groups, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Group {
    People,
    Agents,
    Programs,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::People, Group::Agents, Group::Programs];

    pub fn label(self) -> &'static str {
        match self {
            Group::People => "People",
            Group::Agents => "Agents",
            Group::Programs => "Programs",
        }
    }

    fn of(kind: &identity_contract::Kind) -> Group {
        match Sort::of(kind) {
            Sort::Person | Sort::Linked => Group::People,
            Sort::Agent => Group::Agents,
            Sort::Program => Group::Programs,
        }
    }

    fn sort(self) -> Sort {
        match self {
            Group::People => Sort::Person,
            Group::Agents => Sort::Agent,
            Group::Programs => Sort::Program,
        }
    }

    pub(crate) fn list(self) -> fn(&mut Members) -> Option<&mut Paged<Face, Members>> {
        match self {
            Group::People => |view| view.lists.first_mut(),
            Group::Agents => |view| view.lists.get_mut(1),
            Group::Programs => |view| view.lists.get_mut(2),
        }
    }

    /// The roster's one word for an account of this group, its row's tail
    /// (`index.tsx:69`).
    pub fn word(self) -> &'static str {
        match self {
            Group::People => words::USER,
            Group::Agents => words::AGENT,
            Group::Programs => words::PROGRAM,
        }
    }
}

/// One account in full, for its page.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Row {
    #[serde(with = "view::borsh_bytes")]
    face: Face,
    bio: Option<String>,
    devices: Vec<Device>,
    /// the valset seat of a key this account holds, where it holds one
    #[serde(with = "view::borsh_bytes")]
    seat: Option<valset_contract::Role>,
    harnessed: bool,
}

impl std::ops::Deref for Row {
    type Target = Face;

    fn deref(&self) -> &Face {
        &self.face
    }
}

/// What this screen says of any account.
pub(crate) trait Told {
    fn group(&self) -> Group;
    fn manager(&self) -> Option<u64>;
    fn standing(&self) -> Option<identity_contract::Standing>;
    fn kind_word(&self) -> String;
    fn life(&self) -> &'static str;
}

impl Told for Face {
    fn group(&self) -> Group {
        Group::of(&self.kind)
    }

    fn manager(&self) -> Option<u64> {
        match self.kind {
            identity_contract::Kind::Program { manager, .. } => Some(manager),
            _ => None,
        }
    }

    /// An agent's standing: active, suspended or revoked. `None` for a
    /// person or a program, which have none.
    fn standing(&self) -> Option<identity_contract::Standing> {
        match self.kind {
            identity_contract::Kind::Program { standing, .. } => Some(standing),
            identity_contract::Kind::User
            | identity_contract::Kind::System(_)
            | identity_contract::Kind::Foreign { .. } => None,
        }
    }

    /// What the account is, in words: `User` for a person, `Agent` for an
    /// agent, `Program` for a program named after its program (it says so
    /// once), else `Program · chat`.
    fn kind_word(&self) -> String {
        match &self.kind {
            identity_contract::Kind::User | identity_contract::Kind::Foreign { .. } => {
                words::USER.into()
            }
            kind @ identity_contract::Kind::Program { .. } => match design::runs(kind) {
                Some(runs) => format!("{} · {runs}", words::AGENT),
                None => self.group().word().into(),
            },
            identity_contract::Kind::System(program) if *program == self.name => {
                words::PROGRAM.into()
            }
            identity_contract::Kind::System(program) => format!("{} · {program}", words::PROGRAM),
        }
    }

    /// An agent's standing word: `active`, else why it no longer acts.
    fn life(&self) -> &'static str {
        design::note(&self.kind).unwrap_or(words::ACTIVE)
    }
}

/// One key an account acts with.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Device {
    label: Option<String>,
    key: Vec<u8>,
    /// when it joined, in milliseconds
    added_at: u64,
}

impl Device {
    /// Its label, else `Device N` by its place in the account's keys.
    fn title(&self, index: usize) -> String {
        self.label.clone().unwrap_or_else(|| words::device(index))
    }

    /// The key in hex, as the session names the key this device signs with.
    fn hex(&self) -> String {
        self.key.iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// An agent's standing as a badge: its word, active in the success
/// colours, suspended in the warning ones, revoked in danger
/// (`[number].tsx:141`). `None` for a person or a program.
fn standing_badge(
    id: &'static str,
    row: &Face,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    let (foreground, background) = match row.standing()? {
        identity_contract::Standing::Active => (theme.success, theme.success_soft),
        identity_contract::Standing::Suspended => (theme.warning, theme.warning_soft),
        identity_contract::Standing::Revoked => (theme.danger, theme.danger_soft),
    };
    Some(design::badge(
        id,
        row.life(),
        ladder,
        foreground,
        background,
    ))
}

/// A key's valset seat as a badge: a validator in the success colours, a
/// resident quiet (Nodes' memberships drew them so).
fn valset_badge(seat: valset_contract::Role, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let (word, foreground, background) = match seat {
        valset_contract::Role::Validator => (words::VALIDATOR, theme.success, theme.success_soft),
        valset_contract::Role::Resident => (words::RESIDENT, theme.muted, theme.surface_raised),
    };
    design::badge("members-validator", word, ladder, foreground, background)
}

/// A refused roster read: its sentence, and Retry, which reads it again.
/// Each tree sets it in its own padding.
fn refused(
    refusal: &Error,
    cx: &mut Context<Members>,
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let retry = cx.listener(|view, _: &ClickEvent, _, cx| view.read(cx));
    design::refused("members", design::sentence(refusal), ladder, theme, retry)
}

fn place_of(page: Page) -> String {
    match page {
        Page::Roster => String::new(),
        Page::Member(number) => number.to_string(),
        Page::Group(id) => format!("group/{id}"),
        Page::Policy(id) => format!("policy/{id}"),
    }
}

fn routed(route: &str) -> Option<Page> {
    let parts: Vec<&str> = route.split('/').collect();
    match parts.as_slice() {
        [number] => number.parse().ok().map(Page::Member),
        ["group", id] => id.parse().ok().map(Page::Group),
        ["policy", id] => id.parse().ok().map(Page::Policy),
        _ => None,
    }
}

/// A press that opens `link` through the host.
fn opens(link: String) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.host().open_link(&link)
}

/// Account `number`'s page in Explorer.
fn explorer_account(number: u64) -> String {
    format!("duck://explorer/account/{number}")
}

/// The block at `height` in Explorer.
fn explorer_block(height: u64) -> String {
    format!("duck://explorer/block/{height}")
}

/// The frame at `position` in the block at `height`, in Explorer.
fn explorer_tx(height: u64, position: u32) -> String {
    format!("duck://explorer/tx/{height}/{position}")
}

fn name_or_number(names: &Names, number: u64) -> String {
    match names.read(number) {
        Read::Coming => String::new(),
        Read::Nobody => format!("#{number}"),
        Read::Is(face) => face.name.clone(),
    }
}

fn spoken(names: &Names, number: u64) -> String {
    names.spoken(&Principal::Account(number))
}

impl View for Members {
    const NAME: &'static str = "Members";
    const DESCRIPTION: &'static str =
        "Every account of this network: who it is, what it runs and what it signed lately.";
    const ICON: &'static str = "icons/users.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = "More";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        // each card's picture (`blob.get`)
        Capability::Blob,
    ];
    // the list and the detail fit at 320, the desk's smallest window
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => {
                let now = (session.account, &session.chain_id, &session.signer);
                if (view.me, &view.chain, &view.signer) != now {
                    view.me = session.account;
                    view.chain = session.chain_id;
                    view.signer = session.signer;
                    view.read_moderation(cx);
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                if let Some(page) = routed(&route) {
                    view.visits.routed();
                    view.go(page, cx);
                    view.name_place(cx);
                }
            }
            Err(refusal) => cx.log_refused("the link", &refusal),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow_running(
            self,
            chat_contract::PROGRAM,
            |view| &mut view.chat,
            |_, _| {},
        );
        cx.follow_running(
            self,
            conversations_contract::PROGRAM,
            |view| &mut view.moderation.conversations,
            |_, _| {},
        );
        self.read(cx);
        self.read_activity(cx);
        self.read_status(cx);
        self.show_owned(cx);
    }
}

impl Render for Members {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // the pointer is in hand from the first tick, after `attach` read a
        // restored member's activity: a finger reads it again, titled
        // SDK gap: attach's window carries no pointer yet; the SDK builds it later
        if self.touch != window.touch() {
            self.touch = window.touch();
            self.seen.clear();
            self.read_activity(cx);
        }
        self.look(cx);
        // a finger draws the phone's screens (the Expo app's), a pointer
        // the desk's: two trees over the one model, picked here once
        if self.touch {
            ui::phone::render(self, cx).into_any_element()
        } else {
            ui::render(self, cx).into_any_element()
        }
    }
}

impl Members {
    fn names(&self) -> &Names {
        self.accounts.names()
    }

    fn wearer(&self, face: &Face, cx: &mut Context<Self>) -> Wearer {
        self.accounts.faces().wearing(face, cx)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.read_lists(cx);
        self.read_account(cx);
        self.read_managed(cx);
    }

    fn read_lists(&mut self, cx: &mut Context<Self>) {
        let list = |group: Group| {
            let ask = move |reading: &Reading, after| {
                let page = reading.host().query(identity_contract::ask::Among {
                    sort: group.sort(),
                    page: PageRequest { after, limit: None },
                });
                async move {
                    let page = page.await?;
                    let faces = page.items.iter().filter_map(|face| face.read());
                    Ok((faces.collect(), page.next))
                }
            };
            Paged::new(ask, group.list(), cx)
        };
        self.lists = Group::ALL.map(list).into();
        self.counts = Counts::follow(cx, |view| &mut view.counts);
    }

    pub(crate) fn count(&self) -> Option<u64> {
        let counts = Group::ALL.map(|group| self.counts.of(group.sort()));
        counts.into_iter().sum()
    }

    fn look(&mut self, cx: &mut Context<Self>) {
        let text = self.filter.text().trim().to_owned();
        match text.is_empty() {
            true => self.found.close(),
            false => Found::look(
                self,
                &text,
                cx,
                |view| &mut view.found,
                |view| &mut view.accounts,
            ),
        }
    }

    pub(crate) fn find_more(&mut self, cx: &mut Context<Self>) {
        Found::show_more(self, cx, |view| &mut view.found, |view| &mut view.accounts);
    }

    fn read_account(&mut self, cx: &mut Context<Self>) {
        let Some(number) = self.selected() else {
            self.account = Reread::default();
            return;
        };
        let another = |shown: &Option<Row>| shown.as_ref().is_some_and(|row| row.number != number);
        if self.account.ready().is_some_and(another) {
            self.account = Reread::default();
        }
        cx.reread_then(
            self,
            |view| &mut view.account,
            move |_, reading| account(reading.host(), number),
            Self::read_account,
            |view, cx| {
                let unread = view.activity.is_idle() || view.signs != view.selected_keys();
                if unread {
                    view.read_activity(cx);
                }
            },
        );
    }

    fn read_managed(&mut self, cx: &mut Context<Self>) {
        self.managed = self.selected().map(|by| {
            let ask = move |reading: &Reading, after| {
                let page = reading.host().query(identity_contract::ask::Managed {
                    by,
                    page: PageRequest { after, limit: None },
                });
                async move {
                    let page = page.await?;
                    let listed = |account: &&Account| !account.revoked();
                    let managed = page.items.iter().filter(listed);
                    Ok((managed.map(Account::face).collect(), page.next))
                }
            };
            Paged::new(ask, managed_slot, cx)
        });
    }

    fn selected_keys(&self) -> Option<Vec<Vec<u8>>> {
        let row = self.selected_row()?;
        Some(
            row.devices
                .iter()
                .map(|device| device.key.to_vec())
                .collect(),
        )
    }

    /// Shows `number` in the detail, in place of the one shown: the list's
    /// choice (a press, the arrows), which never stacks deeper than one
    /// member over the roster.
    pub fn select(&mut self, number: u64, cx: &mut Context<Self>) {
        if self.selected() == Some(number) {
            return;
        }
        match self.pages.depth() {
            0 => self.pages.push(Page::Member(number)),
            _ => self.pages.replace(Page::Member(number)),
        }
        self.moved(cx);
    }

    /// Opens `number` over the page shown (the phone's roster rows, its
    /// manager link and its Manages rows): Back comes back here.
    fn open(&mut self, number: u64, cx: &mut Context<Self>) {
        if self.selected() == Some(number) {
            return;
        }
        self.pages.push(Page::Member(number));
        self.moved(cx);
    }

    /// Back: the member under the one shown, else the roster.
    fn back(&mut self, cx: &mut Context<Self>) {
        if self.pages.pop().is_some() {
            self.visits.replaces();
            self.moved(cx);
        }
    }

    fn step_back(&mut self, cx: &mut Context<Self>) {
        match self.visits.pops(self.pages.depth()) {
            true => self.back(cx),
            false => self.visits.back(cx),
        }
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        let page = std::str::from_utf8(place).ok().and_then(routed);
        self.visits.returned();
        self.pages = Pages::root(Page::Roster);
        if let Some(page) = page {
            self.pages.push(page);
        }
        self.moved(cx);
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        let place = place_of(*self.pages.top()).into_bytes();
        self.visits.settle(self.pages.depth(), place, cx);
    }

    /// The desktop's Close on a floating detail: the roster again.
    fn close(&mut self, cx: &mut Context<Self>) {
        while self.pages.pop().is_some() {}
        self.visits.replaces();
        self.moved(cx);
    }

    /// The page moved: read what the member shown signed lately.
    fn moved(&mut self, cx: &mut Context<Self>) {
        self.show_owned(cx);
        self.read_status(cx);
        self.read_moderation(cx);
        self.activity = Loadable::Idle;
        self.read_account(cx);
        self.read_managed(cx);
        self.read_activity(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        match (page, *self.pages.top()) {
            (Page::Member(number), Page::Roster | Page::Member(_)) => self.select(number, cx),
            _ => self.open_page(page, cx),
        }
    }

    fn shows_detail(&self) -> bool {
        match *self.pages.top() {
            Page::Roster => false,
            Page::Member(_) => self.selected_row().is_some(),
            Page::Group(_) | Page::Policy(_) => true,
        }
    }

    /// The account the top page shows, if it is a member's.
    fn selected(&self) -> Option<u64> {
        match *self.pages.top() {
            Page::Member(number) => Some(number),
            Page::Roster | Page::Group(_) | Page::Policy(_) => None,
        }
    }

    /// Reads the selected account's recent activity, once its keys are
    /// known; an account with no keys signs nothing and asks nothing.
    /// Notifies when the detail's activity changes.
    fn read_activity(&mut self, cx: &mut Context<Self>) {
        self.rereading = None;
        self.signs = self.selected_keys();
        let Some(row) = self.selected_row() else {
            return;
        };
        if row.devices.is_empty() {
            if !self.activity.is_idle() {
                self.activity = Loadable::Idle;
                cx.notify();
            }
            return;
        }
        let number = row.number;
        let work = activity::recent(cx.host(), number, self.touch);
        // held in `activity` or `rereading`, so choosing someone else drops
        // it unfinished
        let task = cx.land(work, move |view, result, cx| {
            if let Ok(recent) = &result {
                view.seen.insert(number, recent.clone());
            }
            match result {
                // read anew and the same: nothing to draw
                Ok(recent) if view.activity.ready() == Some(&recent) => {}
                Err(refusal) if view.activity.ready().is_some() => {
                    cx.log_refused("the recent activity", &refusal);
                }
                result => {
                    view.activity = Loadable::from(result);
                    cx.notify();
                }
            }
        });
        match self.seen.get(&number) {
            Some(recent) => {
                if self.activity.ready() != Some(recent) {
                    self.activity = Loadable::Ready(recent.clone());
                    cx.notify();
                }
                self.rereading = Some(task);
            }
            None => {
                self.activity = Loadable::Loading(task);
                cx.notify();
            }
        }
    }

    fn selected_row(&self) -> Option<&Row> {
        self.account.ready()?.as_ref()
    }

    /// The roster's state: its rows, or why there are none to show (nobody
    /// on the network, or nobody the filter and the chip let through).
    fn roster(&self) -> Roster<'_> {
        let shown = match self.filter.text().trim() {
            "" => self.listed(),
            text => self.matching(text),
        };
        let shown = match shown {
            Ok(shown) => shown,
            Err(roster) => return roster,
        };
        if !shown.is_empty() {
            return Roster::Rows(shown);
        }
        if self.count() == Some(0) {
            return Roster::Empty {
                id: "members-empty",
                title: words::NO_ACCOUNTS,
                detail: words::NO_ACCOUNTS_WHY.into(),
            };
        }
        let only = self.only.map(Group::label);
        Roster::Empty {
            id: "members-no-match",
            title: words::NOTHING_MATCHES,
            detail: words::no_match(self.filter.text().trim(), only),
        }
    }

    fn groups(&self) -> impl Iterator<Item = Group> {
        let only = self.only;
        let shown = move |group: &Group| only.is_none_or(|only| only == *group);
        Group::ALL.into_iter().filter(shown)
    }

    fn listed(&self) -> Result<Vec<Listed<'_>>, Roster<'_>> {
        let mut shown = Vec::new();
        for group in self.groups() {
            let Some(list) = self.lists.get(group as usize) else {
                return Err(Roster::Reading);
            };
            if let Some(refusal) = list.failed() {
                return Err(Roster::Refused(refusal));
            }
            if list.is_loading() {
                return Err(Roster::Reading);
            }
            let faces: Vec<&Face> = list.rows().iter().collect();
            if faces.is_empty() {
                continue;
            }
            let count = self.counts.of(group.sort());
            shown.push(Listed {
                group,
                count: count
                    .map_or_else(|| known(&faces, list.goes_on()), |count| count.to_string()),
                goes_on: list.goes_on(),
                faces,
            });
        }
        Ok(shown)
    }

    fn matching(&self, text: &str) -> Result<Vec<Listed<'_>>, Roster<'_>> {
        if let Some(refusal) = self.found.refused() {
            return Err(Roster::Refused(refusal));
        }
        if self.found.is_loading() {
            return Err(Roster::Reading);
        }
        let every = self.found.finds(text, self.names());
        let every = every
            .into_iter()
            .filter(|face| Sort::of(&face.kind) != Sort::Linked);
        let every: Vec<&Face> = every.collect();
        let groups = self.groups().map(|group| {
            let faces = every.iter().copied().filter(|face| face.group() == group);
            let faces: Vec<&Face> = faces.collect();
            Listed {
                group,
                count: known(&faces, self.found.goes_on()),
                goes_on: false,
                faces,
            }
        });
        Ok(groups.filter(|listed| !listed.faces.is_empty()).collect())
    }

    fn finds_more(&self) -> bool {
        !self.filter.text().trim().is_empty() && self.found.goes_on()
    }

    /// The chips: All, People, Agents, Programs, each with how many the
    /// network holds.
    fn choices(&self) -> [(Option<Group>, &'static str, u64); 4] {
        let count = |group: Group| self.counts.of(group.sort());
        let all = self.count().unwrap_or_default();
        let chip = |group: Group| (Some(group), group.label(), count(group).unwrap_or_default());
        let [people, agents, programs] = Group::ALL.map(chip);
        [(None, words::ALL, all), people, agents, programs]
    }

    /// The network's label: the session's chain id before its salt
    /// (`testkit#0a1b` reads `testkit`).
    fn network(&self) -> &str {
        self.chain
            .split_once('#')
            .map_or(self.chain.as_str(), |(label, _)| label)
    }

    /// Open DM's link to `row`: any account but the reader and one they block,
    /// while chat runs.
    fn dm_link(&self, row: &Row) -> Option<String> {
        if !self.chat.runs() {
            return None;
        }
        if self.blocks(row) {
            return None;
        }
        let me = self.me.filter(|me| *me != row.number)?;
        ducklink::mint(
            &self.chain,
            chat_contract::PROGRAM,
            &[&chat_contract::dm_channel_id(me, row.number)],
        )
    }
}

fn managed_slot(view: &mut Members) -> Option<&mut Paged<Face, Members>> {
    view.managed.as_mut()
}

pub(crate) fn known(faces: &[&Face], goes_on: bool) -> String {
    let more = if goes_on { "+" } else { "" };
    format!("{}{more}", faces.len())
}

const HARNESS: &str = "ducktape-industries/harness";

async fn account(host: Host, number: u64) -> Result<Option<Row>, Error> {
    let account = host.query(identity_contract::ask::Get { number }).await?;
    let listed =
        |account: &Account| !account.revoked() && Sort::of(&account.kind()) != Sort::Linked;
    let Some(account) = account.filter(listed) else {
        return Ok(None);
    };
    let mut seat = None;
    for key in account.keys() {
        let key = key.key.clone();
        let member = host.query(valset_contract::ask::Membership { key }).await?;
        seat = seat.or(member.map(|member| member.role));
    }
    let harnessed = match account.kind() {
        identity_contract::Kind::Program {
            script: Some(script),
            ..
        } => {
            let mut names = view::renamed::Names::default();
            names.same(&host, &script.calls, HARNESS).await?
        }
        _ => false,
    };
    let device = |key: &identity_contract::Key| Device {
        label: key.label.clone(),
        key: key.key.clone(),
        added_at: key.added_at,
    };
    Ok(Some(Row {
        bio: account.card.bio.clone(),
        devices: account.keys().iter().map(device).collect(),
        face: account.face(),
        seat,
        harnessed,
    }))
}

export_view!(Members);

#[cfg(test)]
mod tests;
