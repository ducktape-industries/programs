//! Crosspond: the networks this one is connected with, those that ask to be, what each may use here, who
//! can connect at all, and what is on its way to each. Where the reader stands is kept here; what is read
//! is `reads.rs`'s, what a press changes `press.rs`'s, and what is on its way over one link `link.rs`'s.

#[macro_use(say)]
extern crate view as _;

mod crossing;
mod link;
mod press;
mod reads;
mod switch;
#[cfg(test)]
mod tests;
mod ui;
mod words;

use crosspond_contract::lets::NETWORK;
use crosspond_contract::{Connection, LinkId, NetworkId, Position};
use forge_sync_contract::Shared;
use serde::{Deserialize, Serialize};
use setting_view::{Keeps, Setting};
use view::design::Ladder;
use view::methods::ChainHeads;
use view::prelude::*;
use view::{Div, Paged, Visits};

use link::OpenLink;
use press::Of;
use reads::{Known, Stands, Uses};
use switch::Chat;

/// The first part of each place's route, beside [`NETWORK`]. crosspond announces a link at this one too.
const LINK: &str = "link";
const DOOR: &str = "door";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Place {
    #[default]
    List,
    Network(NetworkId),
    /// Who can connect at all.
    Door,
    /// What is on its way over a link.
    Way(LinkId),
}

impl Place {
    fn of(route: &str) -> Option<Self> {
        let route = route.trim_matches('/');
        match route.split_once('/') {
            Some((NETWORK, id)) => Some(Self::Network(abi::unhex(id)?.try_into().ok()?)),
            Some((LINK, link)) => link.parse().ok().map(Self::Way),
            None if route == DOOR => Some(Self::Door),
            None if route.is_empty() => Some(Self::List),
            _ => None,
        }
    }

    fn route(self) -> String {
        match self {
            Self::List => String::new(),
            Self::Network(network) => format!("{NETWORK}/{}", abi::hex(&network)),
            Self::Door => DOOR.to_owned(),
            Self::Way(link) => format!("{LINK}/{link}"),
        }
    }

    /// How many pages it lies over the list.
    pub(crate) fn depth(self) -> usize {
        match self {
            Self::List => 0,
            Self::Network(_) | Self::Door => 1,
            Self::Way(_) => 2,
        }
    }
}

/// What a link opens here.
enum Opens {
    Place(Place),
    /// The switch of one network, by the route of its link (`switch.rs`).
    Switch(String),
}

impl Default for Opens {
    fn default() -> Self {
        Self::Place(Place::default())
    }
}

impl Opens {
    fn of(route: &str) -> Option<Self> {
        match switch::is_one(route) {
            true => Some(Self::Switch(route.to_owned())),
            false => Place::of(route).map(Self::Place),
        }
    }
}

/// What lies over the page. No link leads there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Over {
    Connect,
    /// Which repositories the network shown may copy.
    Share,
    /// Copying one of its repositories here.
    Copy,
    Disconnect,
    KeepOut,
}

/// What a network to connect with may use here, as the reader has ticked it.
pub(crate) struct Ticked {
    /// The network the link led to by then.
    pub(crate) of: Option<NetworkId>,
    pub(crate) roles: Vec<String>,
}

/// What the reader has picked and typed, and the network has not been asked for yet.
#[derive(Default)]
pub(crate) struct Drafts {
    /// The apps a request asks for that the reader took out of it.
    pub(crate) left_out: Vec<String>,
    pub(crate) door: Option<Position>,
    pub(crate) address: TextField,
    pub(crate) ticked: Option<Ticked>,
    pub(crate) why: TextField,
    pub(crate) shared: Option<Shared>,
    pub(crate) find: TextField,
    pub(crate) there: TextField,
    pub(crate) here: TextField,
}

/// Takes `word` out of `words`, or puts it in where it was not.
pub(crate) fn turns(words: &mut Vec<String>, word: &str) {
    match words.iter().position(|held| held == word) {
        Some(at) => {
            words.remove(at);
        }
        None => words.push(word.to_owned()),
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Links {
    place: Place,
    /// The route of the switch shown in place of everything else.
    switch: Option<String>,
    #[serde(skip)]
    chat: Reread<Option<Chat>>,
    #[serde(skip)]
    over: Option<Over>,
    #[serde(skip)]
    visits: Visits,
    #[serde(skip)]
    setting: Setting,
    #[serde(skip)]
    known: Reread<Known>,
    #[serde(skip)]
    asking: Reread<Vec<Connection>>,
    #[serde(skip)]
    connected: Option<Paged<Connection, Links>>,
    #[serde(skip)]
    kept_out: Option<Paged<(NetworkId, String), Links>>,
    /// The network shown beside the list while the reader has picked none.
    #[serde(skip)]
    first: Option<NetworkId>,
    /// The network `stands` and `uses` are of.
    #[serde(skip)]
    read_of: Option<NetworkId>,
    #[serde(skip)]
    stands: Reread<Stands>,
    /// Whether that network stood here since its page is shown.
    #[serde(skip)]
    was_here: bool,
    #[serde(skip)]
    uses: Reread<Uses>,
    #[serde(skip)]
    repos: Reread<Vec<String>>,
    /// The network the link in the sheet leads to, and how this one stands toward it.
    #[serde(skip)]
    pasted_of: Option<NetworkId>,
    #[serde(skip)]
    pasted: Reread<Stands>,
    #[serde(skip)]
    drafts: Drafts,
    #[serde(skip)]
    open: Option<Entity<OpenLink>>,
    #[serde(skip)]
    tip_time: Option<u64>,
    #[serde(skip)]
    answers: design::Answers,
}

impl View for Links {
    const NAME: &'static str = crate::sentences::crosspond.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/arrow-right-left.svg";
    const TINT: Tint = Tint::Teal;
    const GROUP: &'static str = crate::sentences::monitor.english();
    const MIN_WINDOW_WIDTH: view::Rems = design::rem(320.);
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
        Capability::Link,
        Capability::Clock,
        Capability::Clipboard,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        setting_view::attach(cx);
        cx.follow::<ChainHeads>((), |links, head, cx| match head {
            Ok(head) => {
                let drawn = links.oldest_owed();
                links.tip_time = Some(head.time);
                if links.oldest_owed() != drawn {
                    cx.notify();
                }
            }
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        Visits::follow_links(cx, |view| &mut view.visits, Opens::of, Self::leads);
        self.visits = Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, place, cx| {
                view.visits.returned();
                let opens = std::str::from_utf8(&place).ok().and_then(Opens::of);
                view.leads(opens.unwrap_or_default(), cx);
            },
        );
    }
}

impl Keeps for Links {
    fn setting(&self) -> &Setting {
        &self.setting
    }

    fn setting_mut(&mut self) -> &mut Setting {
        &mut self.setting
    }

    fn forget(&mut self) {
        *self = Self {
            place: self.place,
            switch: self.switch.take(),
            visits: std::mem::take(&mut self.visits),
            setting: std::mem::take(&mut self.setting),
            ..Self::default()
        };
    }

    fn over_content(&self, ladder: &Ladder, theme: &Theme, cx: &Context<Self>) -> Option<Div> {
        (self.visits).led_nowhere(|view| &mut view.visits, ladder, theme, cx)
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        if self.switch.is_some() {
            return self.reads_chat(cx);
        }
        self.reads_known(cx);
        self.reads_networks(cx);
        if let Some(open) = &self.open {
            open.update(cx, OpenLink::read);
        }
        self.reads_shown(cx);
        if self.over == Some(Over::Connect) {
            self.reads_pasted(cx);
        }
    }
}

impl Links {
    fn leads(&mut self, opens: Opens, cx: &mut Context<Self>) {
        match opens {
            Opens::Place(place) => {
                let left_a_switch = self.switch.take().is_some();
                self.goes(place, cx);
                if left_a_switch {
                    self.read(cx);
                }
            }
            Opens::Switch(route) => {
                self.switch = Some(route);
                self.chat = Reread::default();
                self.over = None;
                self.setting.stops();
                self.visits.settle(self.where_it_stands(), cx);
                self.reads_chat(cx);
                cx.notify();
            }
        }
    }

    fn reads_chat(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.chat,
            |view, reading| {
                let route = view.switch.clone().unwrap_or_default();
                switch::read(reading.host(), route, view.setting.reader.account)
            },
            Self::reads_chat,
        );
    }

    fn reads_known(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.known,
            |view, reading| reads::known(reading.host(), view.setting.reader.account),
            Self::reads_known,
        );
    }

    /// Reads who asks and who is connected.
    fn reads_networks(&mut self, cx: &mut Context<Self>) {
        self.reads_asking(cx);
        match &mut self.connected {
            Some(connected) if connected.failed().or(connected.refused()).is_some() => {
                connected.reread(cx);
            }
            Some(_) => {}
            None => {
                let connected = Paged::new(
                    |reading, after| reads::connections(reading.host(), after),
                    |view: &mut Self| view.connected.as_mut(),
                    cx,
                );
                self.connected = Some(connected.on_moved(Self::shows_one));
            }
        }
    }

    fn reads_asking(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.asking,
            |_, reading| reads::asking(reading.host()),
            Self::reads_asking,
            Self::shows_one,
        );
    }

    /// Those that ask to connect, then those that are.
    fn every_network(&self) -> impl Iterator<Item = &Connection> {
        let asking = self.asking.ready().map_or(&[][..], Vec::as_slice);
        let connected = self.connected.as_ref();
        let connected = connected.map_or(&[][..], |connected| connected.rows());
        asking
            .iter()
            .filter(|network| asks_to_connect(network))
            .chain(connected)
    }

    /// Picks the network shown beside the list once both parts of it are read. It stays until it is gone,
    /// so nothing jumps as rows come in.
    fn shows_one(&mut self, cx: &mut Context<Self>) {
        let is_read = (self.connected.as_ref()).is_some_and(|connected| !connected.is_loading());
        if !is_read | self.asking.ready().is_none() {
            return;
        }
        let first = self.first.filter(|first| {
            let mut every = self.every_network();
            every.any(|shown| shown.network == *first)
        });
        let first = first.or_else(|| self.every_network().next().map(|shown| shown.network));
        if first != self.first {
            self.first = first;
            self.reads_shown(cx);
            cx.notify();
        }
    }

    /// The network the page shows, or whose link it does.
    fn network(&self) -> Option<NetworkId> {
        match self.place {
            Place::List => self.first,
            Place::Network(network) => Some(network),
            Place::Door => None,
            Place::Way(_) => {
                let open = self.open.as_ref()?.get();
                Some(open.row.ready()?.as_ref()?.network)
            }
        }
    }

    fn reads_shown(&mut self, cx: &mut Context<Self>) {
        match self.place {
            Place::Way(link) => {
                let is_open = (self.open.as_ref()).is_some_and(|open| open.get().link == link);
                if !is_open {
                    self.open = Some(cx.new(|cx| OpenLink::open(link, cx)));
                }
                return;
            }
            Place::Door => self.reads_kept_out(cx),
            Place::List | Place::Network(_) => self.reads_stands(cx),
        }
        self.open = None;
    }

    fn reads_kept_out(&mut self, cx: &mut Context<Self>) {
        match &mut self.kept_out {
            Some(kept_out) if kept_out.failed().or(kept_out.refused()).is_some() => {
                kept_out.reread(cx);
            }
            Some(_) => {}
            None => {
                self.kept_out = Some(Paged::new(
                    |reading, after| reads::kept_out(reading.host(), after),
                    |view: &mut Self| view.kept_out.as_mut(),
                    cx,
                ));
            }
        }
    }

    fn reads_stands(&mut self, cx: &mut Context<Self>) {
        let network = self.network();
        if self.read_of != network {
            self.read_of = network;
            self.stands = Reread::default();
            self.uses = Reread::default();
            self.was_here = false;
            self.drafts.left_out.clear();
        }
        let Some(network) = network else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.stands,
            move |_, reading| reads::stands(reading.host(), network),
            Self::reads_stands,
            Self::stays,
        );
    }

    /// A network that is gone takes its page with it, unless an open vote would connect it.
    fn stays(&mut self, cx: &mut Context<Self>) {
        let is_gone = self.stands.ready() == Some(&Stands::Nothing);
        let is_left = is_gone & self.was_here & matches!(self.place, Place::Network(_));
        self.was_here |= self.stands.ready().is_some() & !is_gone;
        let mut put_up = self.put_up().into_iter();
        if is_left & !put_up.any(|of| Some(of.network) == self.read_of) {
            return self.leaves(cx);
        }
        self.reads_uses(cx);
    }

    /// The networks an open vote would connect this one with, each once.
    pub(crate) fn put_up(&self) -> Vec<Of> {
        let votes = self.setting.votes.ready();
        let votes = votes.into_iter().flat_map(|votes| &votes.open.votes);
        let mut put_up: Vec<Of> = votes.filter_map(press::connects_with).collect();
        put_up.sort_by_key(|of| of.network);
        put_up.dedup_by_key(|of| of.network);
        put_up
    }

    fn reads_uses(&mut self, cx: &mut Context<Self>) {
        let Some((network, link)) = self.between().map(|shown| (shown.network, shown.link)) else {
            self.uses = Reread::default();
            return;
        };
        cx.reread(
            self,
            |view| &mut view.uses,
            move |_, reading| reads::uses(reading.host(), network, link),
            Self::reads_uses,
        );
    }

    fn reads_pasted(&mut self, cx: &mut Context<Self>) {
        let typed = self.drafts.address.text();
        let home = self.known.ready().map(|known| known.home);
        let to = home.and_then(|home| reads::address(&typed, home).ok());
        let to = to.map(|to| to.network);
        if self.pasted_of != to {
            self.pasted_of = to;
            self.pasted = Reread::default();
        }
        let Some(network) = to else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.pasted,
            move |_, reading| reads::stands(reading.host(), network),
            Self::reads_pasted,
        );
    }

    fn reads_repos(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.repos,
            |_, reading| reads::repos(reading.host()),
            Self::reads_repos,
        );
    }

    /// What stands between this network and the one shown.
    pub(crate) fn between(&self) -> Option<&Connection> {
        match self.stands.ready()? {
            Stands::Between(connection) => Some(connection),
            Stands::KeptOut(_) | Stands::Nothing => None,
        }
    }

    fn where_it_stands(&self) -> view::Stands {
        match &self.switch {
            Some(route) => view::Stands::page(0, route.clone()),
            None => view::Stands::page(self.place.depth(), self.place.route()),
        }
    }

    fn goes(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.place != place {
            self.drafts = Drafts::default();
        }
        self.over = None;
        self.place = place;
        self.setting.stops();
        self.visits.settle(self.where_it_stands(), cx);
        self.reads_shown(cx);
        cx.notify();
    }

    /// Beside the list a picked row only turns the pane; on a page of its own it is a visit.
    pub(crate) fn picks(&mut self, place: Place, cx: &mut Context<Self>) {
        let is_beside = !design::one_page(design::widths::SIDE, cx);
        if is_beside & (place.depth() == 1) & (self.place.depth() < 2) {
            self.visits.replaces();
        }
        self.goes(place, cx);
    }

    /// The network shown is gone from here.
    pub(crate) fn leaves(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.goes(Place::List, cx);
    }

    pub(crate) fn opens(&mut self, over: Over, cx: &mut Context<Self>) {
        let door = self.drafts.door.take();
        self.drafts = Drafts {
            left_out: std::mem::take(&mut self.drafts.left_out),
            door,
            ..Drafts::default()
        };
        self.over = Some(over);
        self.setting.stops();
        match over {
            Over::Connect => self.reads_pasted(cx),
            Over::Share | Over::Copy => self.reads_repos(cx),
            Over::Disconnect | Over::KeepOut => {}
        }
        cx.notify();
    }

    pub(crate) fn closes(&mut self, cx: &mut Context<Self>) {
        self.over = None;
        self.setting.stops();
        cx.notify();
    }

    fn has_a_packet_open(&self) -> bool {
        (self.open.as_ref()).is_some_and(|open| open.get().packet.is_some())
    }

    /// The page under the one shown.
    fn under(&self) -> Place {
        match self.place {
            Place::Way(_) => self.network().map_or(Place::List, Place::Network),
            Place::List | Place::Network(_) | Place::Door => Place::List,
        }
    }

    /// Whether Back closes something of the view's own.
    fn pops(&self, is_one_page: bool) -> bool {
        let is_a_page = is_one_page | matches!(self.place, Place::Way(_));
        let pops = is_a_page & self.visits.pops(self.place.depth());
        self.over.is_some() | self.has_a_packet_open() | pops
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.over.is_some() {
            return self.closes(cx);
        }
        if self.has_a_packet_open() {
            return self.in_open(cx, OpenLink::close_packet);
        }
        match self.visits.pops(self.place.depth()) {
            true => {
                self.visits.replaces();
                self.goes(self.under(), cx);
            }
            false => self.visits.back(cx),
        }
    }

    /// From a page a link landed on to the one under it, as a visit of its own.
    fn steps_under(&mut self, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.goes(self.under(), cx);
    }

    fn oldest_owed(&self) -> Option<String> {
        self.open.as_ref()?.get().oldest(self.tip_time)
    }

    fn in_open(
        &self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut OpenLink, &mut Context<OpenLink>),
    ) {
        if let Some(open) = &self.open {
            open.update(cx, change);
        }
    }
}

/// Whether it asks to be connected, and not for one app more over a connection that stands.
pub(crate) fn asks_to_connect(connection: &Connection) -> bool {
    let asked = connection.asks.as_ref();
    asked.is_some_and(|asked| asked.why.is_some())
}

impl Render for Links {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ui::render(self, window, cx)
    }
}

export_view!(Links);

view::sentences!();
