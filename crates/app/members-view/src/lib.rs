//! Members lists accounts, the reader's unused invites and the selected account or approvals.
//! The app can open the invite card on its own. Both layouts draw from the same model.

#[macro_use(as_is, say)]
extern crate view as _;

mod activity;
mod approvals;
mod guarding;
mod invites;
mod member;
mod owned;
mod roster;
mod status;
mod trust;
mod ui;
mod words;

use identity_role::link::{APPROVALS, INVITES};
use identity_role::{Category, Kind, Known, Nature, Sort, Which};
use ownership_role::Party;
use ownership_role::link::Place;
use policy_view::Screens;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::rc::Rc;
use store::PageRequest;
use view::accounts::{Accounts, Counts, Found, Names, Principal, Read};
use view::design::{self, Ladder, Pages};
use view::faces::Wearer;
use view::prelude::*;
use view::{Div, HelpSection, Menu, MenuRow, Paged, Reading, Stateful, Words};

use member::{Device, Member};
use roster::Laid;

type Listing = Paged<Rc<Known>, Members>;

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
    /// Where whoever keeps policies and teams shows them.
    #[serde(skip)]
    screens: Reread<Screens>,
    /// A team or a policy a link asked for here, until where it is shown is known.
    #[serde(skip)]
    leads_on: Option<Place>,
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
    rooms: view::Seat,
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
    /// What is done as the reader without their yes, while its page is shown.
    #[serde(skip)]
    acting: approvals::Acting,
    /// Which keys of the reader sign only once their person was checked, while that page is shown.
    #[serde(skip)]
    guarding: guarding::Guarding,
    #[serde(skip)]
    device: invites::DeviceInviting,
    #[serde(skip)]
    offers_share: bool,
    #[serde(skip)]
    meeting: meeting_view::Meeting,
    #[serde(skip)]
    computers: view::Seat,
    /// What a press on one of the reader's own pages came to.
    #[serde(skip)]
    results: design::Results,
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
            screens: Reread::default(),
            leads_on: None,
            filter: TextField::default(),
            only: None,
            pages: Pages::root(Page::Roster),
            visits: Default::default(),
            rooms: Default::default(),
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
            acting: approvals::Acting::default(),
            guarding: guarding::Guarding::default(),
            device: invites::DeviceInviting::default(),
            offers_share: false,
            meeting: meeting_view::Meeting::default(),
            computers: Default::default(),
            results: design::Results::default(),
        }
    }
}

/// A page of the view's stack.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Page {
    /// every account
    #[default]
    Roster,
    /// one account, by its number
    Member(u64),
    /// what is done as the reader without their yes
    Approvals,
    /// what the reader brings a person or a device in with
    Invites,
}

const OWN: [Own; 2] = [
    Own {
        page: Page::Invites,
        way: INVITES,
        icon: "icons/user-plus.svg",
        title: crate::sentences::invites,
        row: crate::sentences::invite_someone,
        about: crate::sentences::link_or_qr_code_that_lets,
    },
    Own {
        page: Page::Approvals,
        way: APPROVALS,
        icon: "icons/circle-check.svg",
        title: crate::sentences::approvals,
        row: crate::sentences::approvals,
        about: crate::sentences::what_is_done_without_asking,
    },
];

/// A menu entry, its route and the label for it in search.
struct Own {
    page: Page,
    way: &'static str,
    icon: &'static str,
    title: Words,
    /// What the account's menu calls it: the name identity's description sends people to.
    row: Words,
    about: Words,
}

impl Own {
    const fn place(&self) -> view::Place {
        view::Place {
            route: self.way,
            icon: self.icon,
            name: self.title.english(),
        }
    }

    const fn menu(&self) -> MenuRow {
        MenuRow {
            menu: Menu::Account,
            route: self.way,
            icon: self.icon,
            name: self.row.english(),
            about: self.about.english(),
        }
    }
}

/// Where a link to this view leads.
enum Way {
    Here(Page),
    /// A team or a policy, which had their pages here once
    Sharing(Place),
}

impl Default for Way {
    fn default() -> Self {
        Way::Here(Page::Roster)
    }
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
    fn kind_word(&self) -> String;
    fn note(&self) -> Option<&'static str>;
    fn life(&self) -> &'static str;
}

impl Told for Known {
    fn group(&self) -> Group {
        match (self.nature(), self.kind()) {
            (Some(Nature::Agent { .. }), _) => Group::Agents,
            (Some(Nature::Person), _) | (None, Some(Kind::Foreign { .. })) => Group::People,
            _ => Group::Programs,
        }
    }

    fn is_linked(&self) -> bool {
        matches!(self.kind(), Some(Kind::Foreign { .. }))
    }

    fn manager(&self) -> Option<u64> {
        match self.kind() {
            Some(Kind::Program { manager, .. }) => Some(manager),
            _ => None,
        }
    }

    /// What the account is, in words: `User` for a person, `Agent` for an
    /// agent, `Computer` for a computer's, `Program` for a program named after
    /// its program (it says so once), else `Program · chat`.
    fn kind_word(&self) -> String {
        let kind = self.kind();
        let runs = kind.as_ref().and_then(design::runs_itself);
        match kind {
            Some(Kind::Program {
                category: Category::Computer,
                ..
            }) => say!(computer).into(),
            Some(Kind::System(program)) if program == self.name => say!(program).into(),
            Some(Kind::System(program)) => format!("{} · {program}", say!(program)),
            _ => match runs {
                Some(runs) => format!("{} · {runs}", say!(agent)),
                None => self.group().word().into(),
            },
        }
    }

    /// Why an agent no longer acts, none while it does.
    fn note(&self) -> Option<&'static str> {
        design::note(self.kind().as_ref()?)
    }

    /// An agent's standing word: `active`, else why it no longer acts.
    fn life(&self) -> &'static str {
        self.note().unwrap_or(say!(active))
    }
}

/// An agent's standing as a badge: its word, active in the success
/// colours, suspended in the warning ones, revoked in danger
/// (`[number].tsx:141`). `None` for a person or a program.
fn standing_badge(
    id: &'static str,
    row: &Known,
    ladder: &Ladder,
    theme: &Theme,
) -> Option<Stateful<Div>> {
    row.manager()?;
    let (foreground, background) = match row.standing {
        identity_role::Standing::Active => (theme.success, theme.success_soft),
        identity_role::Standing::Suspended => (theme.warning, theme.warning_soft),
        identity_role::Standing::Revoked => (theme.danger, theme.danger_soft),
    };
    Some(design::badge(
        id,
        design::capital(row.life()),
        ladder,
        foreground,
        background,
    ))
}

/// The seat of one of its keys among the validators as a badge: a validator in the success colours, a
/// resident quiet (Nodes' memberships drew them so).
fn seat_badge(seat: validators_role::Role, ladder: &Ladder, theme: &Theme) -> Stateful<Div> {
    let (word, foreground, background) = match seat {
        validators_role::Role::Validator => (say!(validator), theme.success, theme.success_soft),
        validators_role::Role::Resident => (say!(resident), theme.muted, theme.surface_raised),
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
        Page::Approvals => APPROVALS.to_owned(),
        Page::Invites => INVITES.to_owned(),
    }
}

fn routed(route: &str) -> Option<Page> {
    if let Some(own) = OWN.iter().find(|own| own.way == route) {
        return Some(own.page);
    }
    let steps: Vec<&str> = route.split('/').collect();
    identity_role::link::account_at(&steps).map(Page::Member)
}

fn way_of(route: &str) -> Option<Way> {
    let steps: Vec<&str> = route.split('/').collect();
    let sharing = Place::at(&steps).map(Way::Sharing);
    sharing.or_else(|| routed(route).map(Way::Here))
}

/// A press that opens `link` through the host.
fn opens(link: String) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.host().open_link(&link)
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
        Capability::Invite,
    ];
    const PLACES: &'static [view::Place] = &[OWN[0].place(), OWN[1].place()];
    const MENUS: &'static [MenuRow] = &[OWN[0].menu(), OWN[1].menu()];
    const MENU_CARDS: &'static [&'static str] = &[INVITES];
    const HELP: &'static [HelpSection] = words::HELP;
    // the list and the detail fit at 320, the desk's smallest window
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.accounts = Accounts::follow(cx, |view| &mut view.accounts);
        let hosted = cx.host().hosted();
        cx.hear(hosted, |view, hosted, cx| {
            view.offers_share = hosted.is_some_and(|hosted| hosted.has(ShareText::KIND));
            cx.notify();
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.read_as(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |_, head, cx| match head {
            Ok(head) => cx.time_is(head.time),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        view::Visits::follow_links(cx, |view| &mut view.visits, way_of, Self::follow_link);
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow_seat(self, rooms_trait::NAME, |view| &mut view.rooms, |_, _| {});
        cx.follow_seat(
            self,
            messaging_trait::NAME,
            |view| &mut view.moderation.messaging,
            |_, _| {},
        );
        let computers = program::abi::role::HALO;
        cx.follow_seat(self, computers, |view| &mut view.computers, |_, _| {});
        cx.follow_guard(|view| &mut view.guarding.here);
        self.hold_trust(cx);
        self.read_screens(cx);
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
        if cx.in_card() & (*self.pages.top() == Page::Invites) {
            let theme = *cx.global::<Theme>();
            return ui::invites::body(self, cx, ladder, &theme).into_any_element();
        }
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

    fn wearer(&self, face: &Known) -> Wearer {
        self.accounts.faces().wearing(face)
    }

    fn worn(&self, face: &Known, look: impl Into<design::Face>, theme: &Theme) -> Div {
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
            self.acting = Default::default();
            self.guarding = self.guarding.kept();
            self.device = Default::default();
            self.laid = Default::default();
            self.meeting = Default::default();
        }
        let now = (session.account, &session.chain_id, &session.signer);
        if (self.me, &self.chain, &self.signer) == now {
            return;
        }
        self.me = session.account;
        self.chain = session.chain_id;
        self.signer = session.signer;
        self.lead_on(cx);
        self.read_moderation(cx);
        self.read_own(cx);
        cx.notify();
    }

    /// Reads what the page shown holds of the reader's own, and rests the rest.
    fn read_own(&mut self, cx: &mut Context<Self>) {
        let page = *self.pages.top();
        self.follow_acting(page == Page::Approvals, cx);
        self.follow_invites(page == Page::Invites, cx);
    }

    fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.look(cx);
        self.look_for_whom_to_add(cx);
        let reads_on = self.found.reads_further() && self.seeks();
        if reads_on {
            self.find_more(cx);
        }
        self.lay();
    }

    fn read_lists(&mut self, cx: &mut Context<Self>) {
        let list = |group: Group| {
            let ask = move |reading: &Reading, after| {
                let found = reading.host().query(identity_role::ask::Find {
                    which: Which::Of(group.sort()),
                    page: PageRequest { after, limit: None },
                });
                async move {
                    let page = found.await?.accounts;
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
        self.turn_to(Page::Member(number), cx);
    }

    fn turn_to(&mut self, page: Page, cx: &mut Context<Self>) {
        if *self.pages.top() == page {
            return;
        }
        match self.pages.depth() {
            0 => self.pages.push(page),
            _ => self.pages.replace(page),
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

    fn follow_link(&mut self, way: Way, cx: &mut Context<Self>) {
        match way {
            Way::Here(Page::Roster) => self.pages = Pages::root(Page::Roster),
            Way::Here(page) => self.turn_to(page, cx),
            Way::Sharing(place) => {
                self.leads_on = Some(place);
                self.lead_on(cx);
            }
        }
        self.moved(cx);
    }

    fn read_screens(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.screens,
            |_, reading| {
                let host = reading.host();
                async move { Screens::here(&host).await }
            },
            Self::read_screens,
            Self::lead_on,
        );
    }

    /// Goes on to the screen that shows what a link asked for here, once that is known.
    fn lead_on(&mut self, cx: &mut Context<Self>) {
        let Some((place, screens)) = self.leads_on.zip(self.screens.ready()) else {
            return;
        };
        let link = match place {
            Place::Group(id) => screens.party(&self.chain, &Party::Group(id)),
            Place::Policy(id) => screens.policy(&self.chain, id),
        };
        let is_shown_nowhere = screens.sharing.is_none();
        if let Some(link) = link {
            self.leads_on = None;
            cx.host().open_link(&link);
        } else if is_shown_nowhere {
            self.leads_on = None;
            self.visits.leads_nowhere(&place.way().join("/"), cx);
        }
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        let place = place_of(*self.pages.top());
        view::Stands::page(self.pages.depth(), place)
    }

    /// The desktop's Close on a floating detail: the roster again.
    fn close(&mut self, cx: &mut Context<Self>) {
        if cx.in_card() & (*self.pages.top() == Page::Invites) {
            cx.host()
                .notify::<view::methods::HostNavigate>(view::methods::Navigation::Done);
            return;
        }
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
        self.read_own(cx);
    }

    fn shows_detail(&self) -> bool {
        matches!(self.pages.top(), Page::Approvals | Page::Member(_))
    }

    fn detail_has_what_it_opens_with(&self) -> bool {
        let member = self.member().map(Entity::get);
        member.is_none_or(|member| member.has_what_it_opens_with())
    }

    fn face(&self, number: u64) -> Option<&Known> {
        let listed = self.laid.members().find(|face| face.number == number);
        let named = || match self.names().read(number) {
            Read::Is(face) => Some(face),
            Read::Coming | Read::Nobody => None,
        };
        listed.or_else(named).filter(|face| !face.revoked())
    }

    fn numbered(&self, number: u64) -> String {
        if number < identity_role::FOREIGN {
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
            Page::Roster | Page::Approvals | Page::Invites => None,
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

    fn network(&self) -> &str {
        design::network_called(&self.chain)
    }

    pub(crate) fn link_to(&self, page: Page) -> Option<String> {
        let place = place_of(page);
        let tail: Vec<&str> = place.split('/').collect();
        ducklink::mint(&self.chain, identity_contract::PROGRAM, &tail)
    }

    fn dm_link(&self, row: &Known) -> Option<String> {
        let rooms = self.rooms.program()?;
        if self.blocks(row) {
            return None;
        }
        let me = self.me.filter(|me| rooms_trait::direct::offers(*me, row))?;
        let room = rooms_trait::direct::with(me, row);
        ducklink::mint(&self.chain, rooms, &[&room])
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
