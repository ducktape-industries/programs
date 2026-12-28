//! Members: every account the `identity` program holds, listed by kind, and over that list one
//! account read in full (`member`), one ownership group or one policy (`owned`). `ui` draws it under
//! a pointer and `ui::phone` under a finger, over this one model; README.md says who holds what.

#[macro_use(say)]
extern crate view as _;

mod activity;
mod member;
mod owned;
mod roster;
mod status;
mod trust;
mod ui;
mod words;

use identity_contract::{Being, Face, Sort};
use programs_contract::PageRequest;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::rc::Rc;
use view::accounts::{Accounts, Counts, Found, Names, Principal, Read};
use view::design::{self, Ladder, Pages};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, Paged, Reading, Stateful};

use member::{Device, Member};
use owned::Owned;
use roster::Laid;

type Listing = Paged<Rc<Face>, Members>;

#[derive(Serialize, Deserialize)]
pub struct Members {
    #[serde(skip)]
    accounts: Accounts,
    #[serde(skip)]
    lists: Vec<Listing>,
    #[serde(skip)]
    counts: Counts,
    #[serde(skip)]
    found: Found,
    #[serde(skip)]
    laid: Laid,
    // Every account opened stays, at rest while another page is shown: chosen again it shows at once
    // what it held, and a write sent from its page ends there.
    #[serde(skip)]
    opened: BTreeMap<u64, Entity<Member>>,
    #[serde(skip)]
    owned: Owned,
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
    #[serde(skip)]
    answers: view::design::Answers,
    /// the phone's filter field is open in the title row, in the title's
    /// place
    filtering: bool,
    /// the row the arrows rest on in the phone's roster, where moving them
    /// opens nothing; `None` until they move
    #[serde(skip)]
    cursor: Option<usize>,
    /// whose typed words and writes the page holds
    #[serde(skip)]
    whose: view::Whose,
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
    /// the list's dragged width; `None` until the first drag
    #[serde(skip)]
    list: Option<f32>,
    #[serde(skip)]
    moderation: trust::Moderation,
    #[serde(skip)]
    told: design::Told,
}

impl Default for Members {
    fn default() -> Self {
        Self {
            accounts: Accounts::default(),
            lists: Vec::new(),
            counts: Counts::default(),
            found: Found::default(),
            laid: Laid::default(),
            opened: BTreeMap::new(),
            owned: Owned::default(),
            filter: TextField::default(),
            only: None,
            pages: Pages::root(Page::Roster),
            visits: Default::default(),
            chat: Default::default(),
            filtering: false,
            cursor: None,
            whose: Default::default(),
            me: None,
            signer: String::new(),
            chain: String::new(),
            list: None,
            moderation: trust::Moderation::default(),
            told: design::Told::default(),
            answers: design::Answers::default(),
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

/// The list's three groups, in the order they are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Group {
    People,
    Agents,
    Programs,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::People, Group::Agents, Group::Programs];

    pub fn slug(self) -> &'static str {
        match self {
            Group::People => "people",
            Group::Agents => "agents",
            Group::Programs => "programs",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Group::People => say!(people),
            Group::Agents => say!(agents),
            Group::Programs => say!(programs),
        }
    }

    fn sort(self) -> Sort {
        match self {
            Group::People => Sort::Person,
            Group::Agents => Sort::Agent,
            Group::Programs => Sort::Program,
        }
    }

    pub(crate) fn list(self) -> fn(&mut Members) -> Option<&mut Listing> {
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
            Group::People => say!(user),
            Group::Agents => say!(agent),
            Group::Programs => say!(program),
        }
    }
}

/// What this screen says of any account.
pub(crate) trait Told {
    fn group(&self) -> Group;
    fn is_linked(&self) -> bool;
    fn manager(&self) -> Option<u64>;
    fn standing(&self) -> Option<identity_contract::Standing>;
    fn kind_word(&self) -> String;
    fn life(&self) -> &'static str;
}

impl Told for Face {
    fn group(&self) -> Group {
        match Sort::of(&self.kind) {
            Sort::Person => Group::People,
            Sort::Agent => Group::Agents,
            Sort::Program | Sort::Computer => Group::Programs,
            Sort::Linked => match self.being {
                Some(Being::Agent { .. }) => Group::Agents,
                Some(Being::Program) => Group::Programs,
                Some(Being::Person) | None => Group::People,
            },
        }
    }

    fn is_linked(&self) -> bool {
        Sort::of(&self.kind) == Sort::Linked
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
    /// agent, `Computer` for a computer's, `Program` for a program named after
    /// its program (it says so once), else `Program · chat`.
    fn kind_word(&self) -> String {
        match &self.kind {
            identity_contract::Kind::User | identity_contract::Kind::Foreign { .. } => {
                self.group().word().into()
            }
            identity_contract::Kind::Program {
                category: identity_contract::Category::Computer,
                ..
            } => say!(computer).into(),
            kind @ identity_contract::Kind::Program { .. } => match design::runs(kind) {
                Some(runs) => format!("{} · {runs}", say!(agent)),
                None => self.group().word().into(),
            },
            identity_contract::Kind::System(program) if *program == self.name => {
                say!(program).into()
            }
            identity_contract::Kind::System(program) => format!("{} · {program}", say!(program)),
        }
    }

    /// An agent's standing word: `active`, else why it no longer acts.
    fn life(&self) -> &'static str {
        design::note(&self.kind).unwrap_or(say!(active))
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
        design::capital(row.life()),
        ladder,
        foreground,
        background,
    ))
}

/// A key's valset seat as a badge: a validator in the success colours, a
/// resident quiet (Nodes' memberships drew them so).
fn valset_badge(seat: valset_contract::Role, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let (word, foreground, background) = match seat {
        valset_contract::Role::Validator => (say!(validator), theme.success, theme.success_soft),
        valset_contract::Role::Resident => (say!(resident), theme.muted, theme.surface_raised),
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

fn no_account(number: u64, ladder: &Ladder, theme: &Theme) -> impl IntoElement {
    design::empty_state(
        "members-no-account",
        "user-x",
        words::no_account(number),
        say!(no_account_has_this_number),
        ladder,
        theme,
    )
}

type Reads<V> = fn(&mut V, &mut Context<V>);

fn again<V: 'static>(
    id: &'static str,
    refusal: &Error,
    (of, read): (&Entity<V>, Reads<V>),
    ladder: &Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let of = of.clone();
    let retry = move |_: &ClickEvent, _: &mut Window, cx: &mut App| of.update(cx, read);
    design::refused(id, design::sentence(refusal), ladder, theme, retry)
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
    names.called_or_number(number).unwrap_or_default()
}

fn spoken(names: &Names, number: u64) -> String {
    names.spoken(&Principal::Account(number))
}

impl View for Members {
    const NAME: &'static str = crate::sentences::members.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/users.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = crate::sentences::more.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Link,
        Capability::Clipboard,
        // each card's picture (`blob.get`)
        Capability::Blob,
    ];
    // the list and the detail fit at 320, the desk's smallest window
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.read_as(session, cx),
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
        self.hold_trust(cx);
        self.read_lists(cx);
        self.show(cx);
        cx.observe_self(Self::settle).detach();
    }
}

impl Render for Members {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // a finger draws the phone's screens (the Expo app's), a pointer
        // the desk's: two trees over the one model, picked here once
        let ladder = &window.ladder();
        match ladder.touch {
            true => ui::phone::render(self, ladder, cx).into_any_element(),
            false => ui::render(self, ladder, cx).into_any_element(),
        }
    }
}

impl Members {
    fn names(&self) -> &Names {
        self.accounts.names()
    }

    fn wearer(&self, face: &Face) -> Wearer {
        self.accounts.faces().wearing(face)
    }

    fn worn(&self, face: &Face, look: impl Into<design::Face>, theme: &Theme) -> Div {
        let look = look.into();
        let worn = design::face(self.wearer(face), look, theme);
        design::network_badge(worn, self.names().home(face), look.side, theme)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        self.read_lists(cx);
        let search_was_refused = self.found.refused().is_some();
        if search_was_refused {
            self.find_more(cx);
        }
        if let Some(member) = self.member() {
            member.update(cx, Member::ask);
        }
    }

    fn read_as(&mut self, session: Session, cx: &mut Context<Self>) {
        if self.whose.changes(&session) {
            self.hold_trust(cx);
            for member in self.opened.values() {
                member.update(cx, Member::drop_draft);
            }
        }
        let now = (session.account, &session.chain_id, &session.signer);
        if (self.me, &self.chain, &self.signer) == now {
            return;
        }
        self.me = session.account;
        self.chain = session.chain_id;
        self.signer = session.signer;
        self.read_moderation(cx);
        cx.notify();
    }

    fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.look(cx);
        let reads_on = self.found.reads_further() && self.seeks();
        if reads_on {
            self.find_more(cx);
        }
        self.lay();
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
                    Ok((faces.map(Rc::new).collect(), page.next))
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

    fn show_roster(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.pages = Pages::root(Page::Roster);
        self.moved(cx);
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

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.show(cx);
        self.name_place(cx);
        cx.notify();
    }

    fn show(&mut self, cx: &mut Context<Self>) {
        let shown = self.selected();
        for (number, member) in &self.opened {
            if shown != Some(*number) {
                member.update(cx, Member::rest);
            }
        }
        self.owned = Owned::open(*self.pages.top(), cx);
        if let Some(number) = shown {
            match self.opened.get(&number) {
                Some(member) => member.update(cx, Member::ask),
                None => {
                    let member = cx.new(|cx| Member::open(number, cx));
                    self.opened.insert(number, member);
                }
            }
        }
        self.trust_held().update(cx, trust_view::Trust::leave);
        self.read_moderation(cx);
    }

    fn open_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if *self.pages.top() == page {
            return;
        }
        self.pages.push(page);
        self.moved(cx);
    }

    fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        match (page, *self.pages.top()) {
            (Page::Member(number), Page::Roster | Page::Member(_)) => self.select(number, cx),
            _ => self.open_page(page, cx),
        }
    }

    fn shows_detail(&self) -> bool {
        *self.pages.top() != Page::Roster
    }

    fn detail_has_what_it_opens_with(&self) -> bool {
        match &self.owned {
            Owned::Group(group) => group.get().has_what_it_opens_with(),
            Owned::Policy(_, policy) => policy.get().is_whole(),
            Owned::Nothing => {
                let member = self.member().map(Entity::get);
                member.is_none_or(|member| member.has_what_it_opens_with())
            }
        }
    }

    fn face(&self, number: u64) -> Option<&Face> {
        let listed = self.laid.members().find(|face| face.number == number);
        let named = || match self.names().read(number) {
            Read::Is(face) => Some(face),
            Read::Coming | Read::Nobody => None,
        };
        listed.or_else(named).filter(|face| !face.revoked)
    }

    fn called(&self, face: &Face) -> String {
        self.names().called(face).unwrap_or_default().to_owned()
    }

    fn numbered(&self, number: u64) -> String {
        if number < identity_contract::FOREIGN {
            return words::account(number);
        }
        let there = self.names().afar(number);
        let home = self.names().network(&Principal::Account(number));
        let said = there.zip(home);
        said.map(|((_, account), home)| words::account_on(account, home.name))
            .unwrap_or_default()
    }

    /// The account the top page shows, if it is a member's.
    fn selected(&self) -> Option<u64> {
        match *self.pages.top() {
            Page::Member(number) => Some(number),
            Page::Roster | Page::Group(_) | Page::Policy(_) => None,
        }
    }

    fn member(&self) -> Option<&Entity<Member>> {
        self.opened.get(&self.selected()?)
    }

    /// The chips: All, People, Agents, Programs, each with how many the
    /// network holds.
    fn choices(&self) -> [(Option<Group>, &'static str, Option<u64>); 4] {
        let chip = |group: Group| (Some(group), group.label(), self.counts.of(group.sort()));
        let [people, agents, programs] = Group::ALL.map(chip);
        [(None, say!(all), self.count()), people, agents, programs]
    }

    fn counts_are_coming(&self) -> bool {
        self.count().is_none() & self.counts.refused().is_none()
    }

    /// The network's label: the session's chain id before its salt
    /// (`testkit#0a1b` reads `testkit`).
    fn network(&self) -> &str {
        self.chain
            .split_once('#')
            .map_or(self.chain.as_str(), |(label, _)| label)
    }

    pub(crate) fn link_to(&self, page: Page) -> Option<String> {
        let place = place_of(page);
        let tail: Vec<&str> = place.split('/').collect();
        ducklink::mint(&self.chain, identity_contract::PROGRAM, &tail)
    }

    /// Open DM's link to `row`: any account but the reader and one they block,
    /// while chat runs.
    fn dm_link(&self, row: &Face) -> Option<String> {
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
            &[&chat_contract::direct_room(me, row)],
        )
    }
}

pub(crate) fn known<T>(rows: &[T], goes_on: bool) -> String {
    let more = if goes_on { "+" } else { "" };
    format!("{}{more}", rows.len())
}

export_view!(Members);

#[cfg(test)]
mod tests;

view::sentences!();
