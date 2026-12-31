//! The network page and Operations: what the network is, how to join it, the settings shared by
//! everyone here and the votes that can change them.

#[macro_use(say)]
extern crate view as _;

use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use setting_view::sends;
use validators_role::{Motion, Op};
use view::host::is_declined;
use view::methods::{
    AnswerItem, ChainHeads, Head, HostSession, ItemIs, Lead, Session, WatchItemAsks, refusal,
};
use view::prelude::*;

mod about;
mod network;
mod passed;
mod setting;
mod ui;
mod values;
mod votes;
mod words;

#[cfg(test)]
mod tests;

use network::Network;
use setting::Setting;
use values::{Entries, Wrong};
use votes::Vote;

const VOTE_ROUTE: &str = "vote/";
const SETTINGS_ROUTE: &str = "settings";
const NODES_ROUTE: &str = "here";
const OVER: Words = crate::sentences::this_vote_is_over;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Screen {
    #[default]
    Votes,
    Settings,
}

/// What a screen shows beside its list: a vote by its id, or a setting.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Place {
    Vote(String),
    Setting(Setting),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Busy {
    /// The press that asks, by its id.
    Asking(String),
    TakingBack,
}

struct Said {
    place: Option<Place>,
    problems: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Operations {
    setting: Option<Setting>,
    screen: Screen,
    vote: Option<String>,
    opened: bool,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    network: Reread<Network>,
    /// The program that fills each role, by which a page and a setting another program keeps are found.
    #[serde(skip)]
    roles: Reread<abi::Roles>,
    #[serde(skip)]
    about: about::About,
    #[serde(skip)]
    device: about::Device,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    reader: Reader,
    #[serde(skip)]
    chain: String,
    /// What the reader's app says leads any device here, none from one that doesn't say.
    #[serde(skip)]
    lead: Option<Lead>,
    #[serde(skip)]
    offers_nodes: bool,
    #[serde(skip)]
    entries: Entries,
    #[serde(skip)]
    wrong: Option<Wrong>,
    #[serde(skip)]
    busy: Option<Busy>,
    #[serde(skip)]
    acting: Option<Task<()>>,
    #[serde(skip)]
    said: Option<Said>,
    #[serde(skip)]
    results: design::Results,
    #[serde(skip)]
    answers: design::Answers,
}

fn is_a_route(route: &str) -> bool {
    let vote = route.strip_prefix(VOTE_ROUTE);
    vote.is_some_and(|vote| !vote.is_empty())
        || setting_at(route).is_some()
        || matches!(route, NODES_ROUTE | SETTINGS_ROUTE)
}

fn setting_at(address: &str) -> Option<Setting> {
    let setting = address.strip_prefix(SETTINGS_ROUTE)?;
    Setting::named(setting.strip_prefix('/')?)
}

impl View for Operations {
    const NAME: &'static str = crate::sentences::operations.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/vote.svg";
    const TINT: Tint = Tint::Blue;
    const GROUP: &'static str = crate::sentences::monitor.english();
    const PLACES: &'static [view::Place] = &[view::Place {
        route: SETTINGS_ROUTE,
        icon: "icons/info.svg",
        name: crate::sentences::network_settings.english(),
    }];
    const MENUS: &'static [view::MenuRow] = &[view::MenuRow {
        menu: view::Menu::Network,
        route: SETTINGS_ROUTE,
        icon: "icons/info.svg",
        name: crate::sentences::network_settings.english(),
        about: "",
    }];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
        Capability::Link,
        Capability::Clipboard,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if !self.opened {
            self.vote = None;
        }
        Self::ask_device(cx);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        view::Visits::follow_links(
            cx,
            |view| &mut view.visits,
            |route| is_a_route(route).then(|| route.to_owned()),
            Self::route_to,
        );
        cx.follow::<WatchItemAsks>((), |_, asked, cx| match asked {
            Ok(asked) => {
                let no_item = String::new();
                let (ask, item) = (asked.ask, no_item);
                cx.host().notify::<AnswerItem>(ItemIs { ask, item });
            }
            Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
            Err(refused) => cx.log_refused("the host's item asks", &refused),
        })
        .detach();
        cx.set_showing(self.address());
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, address, cx| {
                view.visits.returned();
                view.go_to(std::str::from_utf8(&address).unwrap_or_default(), cx);
            },
        );
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.head_moved(&head, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        self.read_again(cx);
    }
}

impl Operations {
    fn read_again(&mut self, cx: &mut Context<Self>) {
        self.read_network(cx);
        self.read_roles(cx);
        if self.screen == Screen::Settings {
            self.read_about(cx);
        }
    }

    fn read_network(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.network,
            |view, reading| network::read(reading.host(), view.reader.clone(), view.vote.clone()),
            Self::read_network,
        );
    }

    fn read_roles(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.roles,
            |_, reading| {
                let host = reading.host();
                async move { votes::filled(&host).await }
            },
            Self::read_roles,
        );
    }

    fn head_moved(&mut self, head: &Head, cx: &mut Context<Self>) {
        let Some(network) = self.network.ready_mut() else {
            return;
        };
        let to_come: Vec<u64> = network.blocks_to_come().collect();
        let has_passed = to_come.iter().any(|at| head.height >= *at);
        if has_passed {
            self.network.ask_anew();
            return self.read_again(cx);
        }
        let asked_for = network.votes.iter().filter_map(Vote::begins_at);
        let said_as_a_time: Vec<u64> = to_come.into_iter().chain(asked_for).collect();
        if network.clock.heard(head.height, head.time, said_as_a_time) {
            cx.notify();
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        if somebody_else {
            *self = Self {
                screen: self.screen,
                setting: self.setting,
                vote: self.vote.take(),
                opened: self.opened,
                visits: std::mem::take(&mut self.visits),
                offers_nodes: self.offers_nodes,
                device: std::mem::take(&mut self.device),
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
            cx.notify();
        }
        let reader = Reader::of(&session);
        self.chain.clone_from(&session.chain_id);
        self.name_the_window(cx);
        if self.lead != session.lead {
            self.lead = session.lead;
            cx.notify();
        }
        let another_reads = somebody_else || reader != self.reader;
        if another_reads {
            self.reader = reader;
            self.read_again(cx);
        }
    }

    fn route_to(&mut self, route: String, cx: &mut Context<Self>) {
        let is_to_the_nodes = route == NODES_ROUTE;
        self.offers_nodes |= is_to_the_nodes;
        match is_to_the_nodes {
            true => self.go_to(SETTINGS_ROUTE, cx),
            false => self.go_to(&route, cx),
        }
    }

    /// Shows what [`Self::address`] named.
    fn go_to(&mut self, address: &str, cx: &mut Context<Self>) {
        if let Some(vote) = address.strip_prefix(VOTE_ROUTE) {
            self.show(Screen::Votes, cx);
            return self.select(Place::Vote(vote.to_owned()), cx);
        }
        if !address.starts_with(SETTINGS_ROUTE) {
            self.vote = None;
            self.show(Screen::Votes, cx);
            return self.name_the_page(cx);
        }
        self.show(Screen::Settings, cx);
        match setting_at(address) {
            Some(setting) => self.select(Place::Setting(setting), cx),
            None => self.name_the_page(cx),
        }
    }

    /// The page the reader stands on, as the window's history keeps it: a route wherever one leads there.
    fn address(&self) -> String {
        let vote = self.vote.as_deref().filter(|_| self.opened);
        let setting = self.setting.filter(|_| self.opened);
        match (self.screen, vote, setting) {
            (Screen::Votes, Some(vote), _) => format!("{VOTE_ROUTE}{vote}"),
            (Screen::Votes, None, _) => String::new(),
            (Screen::Settings, _, Some(setting)) => format!("{SETTINGS_ROUTE}/{}", setting.key()),
            (Screen::Settings, _, None) => SETTINGS_ROUTE.to_owned(),
        }
    }

    fn name_the_page(&mut self, cx: &mut Context<Self>) {
        cx.set_showing(self.address());
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        match self.opened {
            true => view::Stands::page(1, self.address()),
            false => view::Stands::root().on(self.address()),
        }
    }

    fn name_the_window(&self, cx: &mut Context<Self>) {
        cx.set_title(match self.screen {
            Screen::Votes => "",
            Screen::Settings => design::network_called(&self.chain),
        });
    }

    /// The other of the two screens, a tab of the page more than a page of its own.
    fn turn_to(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.show(screen, cx);
        self.name_the_page(cx);
    }

    fn show(&mut self, screen: Screen, cx: &mut Context<Self>) {
        let changed = screen != self.screen;
        self.screen = screen;
        self.opened = false;
        self.name_the_window(cx);
        if changed {
            match screen {
                Screen::Settings => self.read_about(cx),
                Screen::Votes => self.about = about::About::default(),
            }
        }
        cx.notify();
    }

    /// A link to what the program that fills `role` shows at `tail`, none until it is known.
    fn link_to(&self, role: &str, tail: &[&str]) -> Option<String> {
        let program = self.roles.ready()?.get(role)?;
        ducklink::mint(&self.chain, program, tail)
    }

    fn nodes_link(&self) -> Option<String> {
        self.link_to(abi::role::HALO, &[NODES_ROUTE])
    }

    fn go_to_nodes(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.nodes_link() else {
            return;
        };
        self.offers_nodes = false;
        cx.host().open_link(&link);
        cx.notify();
    }

    /// Whether this network has the setting: one another program keeps only where a program fills its role.
    fn has(&self, setting: Setting) -> bool {
        let is_filled = |role| {
            let roles = self.roles.ready();
            roles.is_some_and(|roles| roles.get(role).is_some())
        };
        setting.role().is_none_or(is_filled)
    }

    /// The settings to list. The role of each is known by then, since the votes themselves are asked by role.
    fn listed(&self) -> Vec<Setting> {
        let settings = setting::GROUPS
            .iter()
            .flat_map(|(_, _, settings)| *settings);
        let listed = settings.filter(|setting| self.has(**setting));
        listed.copied().collect()
    }

    /// The picked row's, else the first one's; none where no vote is open and none was picked.
    fn place(&self) -> Option<Place> {
        match self.screen {
            Screen::Votes => {
                let network = self.network.ready();
                let first = network.and_then(|network| network.votes.first());
                let first = first.map(|vote| vote.open.id.clone());
                self.vote.clone().or(first).map(Place::Vote)
            }
            Screen::Settings => Some(Place::Setting(self.setting.unwrap_or(Setting::Door))),
        }
    }

    fn said(&self, place: &Place) -> &[String] {
        let said = self.said.as_ref();
        let said = said.filter(|said| said.place.as_ref() == Some(place));
        said.map_or(&[], |said| &said.problems)
    }

    fn title(&self, place: &Place) -> String {
        match place {
            Place::Setting(setting) => setting.title().to_owned(),
            Place::Vote(id) => {
                let title = self.network.ready().and_then(|network| {
                    let passed = network.passed(id).map(|passed| &passed.vote);
                    let vote = network.vote(id).or(passed)?;
                    Some(words::title(&words::lines(network, vote)))
                });
                title.unwrap_or_else(|| OVER.to_owned())
            }
        }
    }

    fn point(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.place().as_ref() != Some(&place) {
            self.clear_the_entry();
        }
        match place {
            Place::Vote(id) => {
                let network = self.network.ready();
                let is_open = network.is_some_and(|network| network.vote(&id).is_some());
                self.vote = Some(id);
                if !is_open {
                    self.network.ask_anew();
                    self.read_network(cx);
                }
            }
            Place::Setting(setting) => self.setting = Some(setting),
        }
        cx.notify();
    }

    /// Beside the list a picked row only turns the pane; on a page of its own it is a visit.
    fn select(&mut self, place: Place, cx: &mut Context<Self>) {
        let is_beside = self.screen == Screen::Votes && !design::one_page(design::widths::SIDE, cx);
        if is_beside {
            self.visits.replaces();
        }
        self.opened = true;
        self.point(place, cx);
        self.name_the_page(cx);
    }

    fn clear_the_entry(&mut self) {
        self.entries = Entries::default();
        self.wrong = None;
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.opened = false;
        self.name_the_page(cx);
        cx.notify();
    }

    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => {
                self.back(cx);
                ui::return_the_keys(window);
            }
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to its list, as a visit of its own: Back returns here.
    fn step_under(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(cx);
        ui::return_the_keys(window);
    }

    fn ask_for_what_is_entered(
        &mut self,
        setting: Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.wrong = None;
        let network = self.network.ready();
        let is_open = |motion: &Motion| network.is_some_and(|network| network.is_open(motion));
        let wrong = match values::entered(setting, &self.entries) {
            Ok(Some(motion)) if is_open(&motion) => Wrong {
                field: values::first_field(setting).unwrap_or_default(),
                why: say!(vote_for_exactly_this_is).to_owned(),
            },
            Ok(Some(motion)) => {
                return self.ask(ui::START.to_owned(), (motion, String::new()), cx);
            }
            Ok(None) => return,
            Err(wrong) => wrong,
        };
        self.said = Some(Said {
            place: self.place(),
            problems: vec![wrong.why.clone()],
        });
        if !window.touch() {
            window.focus(wrong.field);
        }
        self.wrong = Some(wrong);
        cx.notify();
    }

    /// Has each validator's person asked: no press of this page is a vote.
    fn ask(&mut self, press: String, (motion, note): (Motion, String), cx: &mut Context<Self>) {
        let work = sends(
            cx.host(),
            Op::Propose {
                motion,
                note,
                from: None,
            },
        );
        self.act(Busy::Asking(press), work, cx);
    }

    fn take_back(&mut self, motion: Motion, cx: &mut Context<Self>) {
        let work = sends(cx.host(), Op::Unvote(motion));
        self.act(Busy::TakingBack, work, cx);
    }

    fn done(&self, act: &Busy) -> String {
        let about = self.place().map(|place| self.title(&place));
        let about = about.unwrap_or_default();
        let network = self.network.ready();
        let passes_at_once = network.is_some_and(Network::passes_at_once);
        match act {
            Busy::Asking(_) if passes_at_once => say!(sent_does, does = about),
            Busy::Asking(_) => say!(asked_for_approval_about, about),
            Busy::TakingBack => say!(your_vote_is_taken_back, about),
        }
    }

    fn ends(&mut self, problems: Vec<String>, cx: &mut Context<Self>) {
        let taken = self.busy.as_ref().filter(|_| problems.is_empty());
        let done = taken.map(|act| self.done(act));
        self.said = Some(Said {
            place: self.place(),
            problems,
        });
        if done.is_none() {
            self.busy = None;
        }
        cx.notify();
        self.acting = Some(cx.once_read_anew(|view, cx| view.shows_what_came(done, cx)));
    }

    fn shows_what_came(&mut self, done: Option<String>, cx: &mut Context<Self>) {
        let Some(done) = done else {
            return;
        };
        self.busy = None;
        self.results.say(done);
        self.clear_the_entry();
        cx.notify();
    }

    fn act(
        &mut self,
        busy: Busy,
        work: impl Future<Output = Result<Vec<String>, Error>> + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy.is_some() {
            return;
        }
        self.pins_the_place();
        self.busy = Some(busy);
        self.said = None;
        let acting = cx.land(
            work,
            |view, answer: Result<Vec<String>, Error>, cx| match answer {
                Ok(problems) => view.ends(problems, cx),
                Err(refusal) if is_declined(&refusal) => {
                    view.busy = None;
                    cx.notify();
                }
                Err(refusal) => view.ends(vec![design::sentence(&refusal)], cx),
            },
        );
        self.acting = Some(acting);
        cx.notify();
    }

    /// What the reader acts on stays before them, whatever the lists do meanwhile.
    fn pins_the_place(&mut self) {
        match self.place() {
            Some(Place::Vote(id)) => self.vote = Some(id),
            Some(Place::Setting(setting)) => self.setting = Some(setting),
            None => {}
        }
    }
}

export_view!(Operations);

view::sentences!();
