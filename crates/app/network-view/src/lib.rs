//! Operations: the votes that are open on a network, and Network settings, what has one value for the
//! whole of it and what starts a vote to change one (README).

#[macro_use(say)]
extern crate view as _;

use crosspond_contract::Contract as Crosspond;
use logo_view::Logo;
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use valset_contract::{Contract as Valset, Motion, Op};
use view::Whence;
use view::host::{Ended, is_declined};
use view::methods::{ChainHeads, Head, HostSession, NamedSubmit, Session, Submit};
use view::prelude::*;

mod following;
mod link;
mod network;
mod passed;
mod setting;
mod ui;
mod values;
mod votes;
mod web;
mod words;

#[cfg(test)]
mod tests;

use following::{Act, Following, Press, Whom};
use link::Link;
use network::Network;
use setting::Setting;
use values::{Entries, Wrong};
use web::Web;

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
    Following {
        whom: Whom,
        act: Act,
    },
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
    kept_vote: Option<Task<()>>,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    network: Reread<Network>,
    #[serde(skip)]
    following: Reread<Option<Following>>,
    #[serde(skip)]
    link: Reread<Option<Link>>,
    #[serde(skip)]
    web: Reread<Option<Web>>,
    #[serde(skip)]
    has_a_logo: Reread<bool>,
    #[serde(skip)]
    logo: Option<Entity<Logo>>,
    #[serde(skip)]
    sees_the_logo: Option<Subscription>,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    reader: Reader,
    #[serde(skip)]
    chain: String,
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
    /// What a press that was taken did, said once the page has read what came of it.
    #[serde(skip)]
    taken: Option<String>,
    #[serde(skip)]
    said: Option<Said>,
    #[serde(skip)]
    results: design::Results,
    #[serde(skip)]
    answers: design::Answers,
}

fn is_a_route(route: &str) -> bool {
    let vote = route.strip_prefix(VOTE_ROUTE);
    vote.is_some_and(|vote| !vote.is_empty()) || matches!(route, NODES_ROUTE | SETTINGS_ROUTE)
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
        icon: "icons/settings.svg",
        name: crate::sentences::network_settings.english(),
    }];
    const MENUS: &'static [view::MenuRow] = &[view::MenuRow {
        menu: view::Menu::Network,
        route: SETTINGS_ROUTE,
        icon: "icons/sliders-horizontal.svg",
        name: crate::sentences::network_settings.english(),
        about: "",
    }];
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
        Capability::File,
        Capability::Link,
        Capability::Clipboard,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.follow_the_kept_vote(cx);
        let logo = cx.new(|_| Logo::default());
        self.sees_the_logo = Some(cx.observe(&logo, |_, _, cx| cx.notify()));
        self.logo = Some(logo);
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
        if self.screen == Screen::Settings {
            self.read_the_settings_of_others(cx);
        }
    }

    /// What release, halo, egress and profile keep, which only the settings show.
    fn read_the_settings_of_others(&mut self, cx: &mut Context<Self>) {
        self.read_following(cx);
        self.read_link(cx);
        self.read_web(cx);
        self.read_whether_it_has_a_logo(cx);
    }

    fn read_network(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.network,
            |view, reading| network::read(reading.host(), view.reader.clone(), view.vote.clone()),
            Self::read_network,
            Self::shows_what_came,
        );
    }

    fn follow_the_kept_vote(&mut self, cx: &mut Context<Self>) {
        let Some(vote) = self.vote.clone() else {
            return;
        };
        self.kept_vote = Some(cx.keep_with_whence(
            move |_, reading| votes::is_open(reading.host(), vote.clone()),
            |view, is_open, whence, cx| match (is_open, whence) {
                (Ok(true), Whence::Node) => view.kept_vote = None,
                (Ok(false), Whence::Node) => view.leaves_the_kept_vote(cx),
                (_, Whence::Memory) | (Err(_), Whence::Node) => {}
            },
        ));
    }

    fn leaves_the_kept_vote(&mut self, cx: &mut Context<Self>) {
        self.kept_vote = None;
        self.vote = None;
        cx.notify();
        if self.screen == Screen::Votes {
            self.turn_to(Screen::Votes, cx);
        }
    }

    fn read_following(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.following,
            |view, reading| following::read(reading.host(), view.reader.clone()),
            Self::read_following,
            Self::shows_what_came,
        );
    }

    fn read_link(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.link,
            |_, reading| link::read(reading.host()),
            Self::read_link,
        );
    }

    fn read_web(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.web,
            |_, reading| web::read(reading.host()),
            Self::read_web,
        );
    }

    fn read_whether_it_has_a_logo(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.has_a_logo,
            |_, reading| has_a_logo(reading.host()),
            Self::read_whether_it_has_a_logo,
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
        if network.clock.heard(head.height, head.time, to_come) {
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
                kept_vote: self.kept_vote.take(),
                opened: self.opened,
                visits: std::mem::take(&mut self.visits),
                offers_nodes: self.offers_nodes,
                logo: self.logo.take(),
                sees_the_logo: self.sees_the_logo.take(),
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
            cx.notify();
        }
        let reader = Reader::of(&session);
        self.chain.clone_from(&session.chain_id);
        if let Some(logo) = &self.logo {
            logo.update(cx, |logo, cx| logo.seated(session, cx));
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
        let Some(setting) = address.strip_prefix(SETTINGS_ROUTE) else {
            self.vote = None;
            self.show(Screen::Votes, cx);
            return self.name_the_page(cx);
        };
        self.show(Screen::Settings, cx);
        match setting.strip_prefix('/').and_then(Setting::named) {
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
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> (usize, Vec<u8>) {
        (usize::from(self.opened), self.address().into_bytes())
    }

    /// The other of the two screens, a tab of the page more than a page of its own.
    fn turn_to(&mut self, screen: Screen, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.show(screen, cx);
        self.name_the_page(cx);
    }

    fn show(&mut self, screen: Screen, cx: &mut Context<Self>) {
        let comes_to_the_settings = screen != self.screen && screen == Screen::Settings;
        self.screen = screen;
        self.opened = false;
        if comes_to_the_settings {
            self.read_the_settings_of_others(cx);
        }
        cx.notify();
    }

    fn nodes_link(&self) -> Option<String> {
        ducklink::mint(&self.chain, halo_contract::PROGRAM, &[NODES_ROUTE])
    }

    fn go_to_nodes(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.nodes_link() else {
            return;
        };
        self.offers_nodes = false;
        cx.host().open_link(&link);
        cx.notify();
    }

    /// Whether this network has the setting, `None` until the program that keeps it has answered.
    fn has(&self, setting: Setting) -> Option<bool> {
        match setting {
            Setting::Following => answered(&self.following, Option::is_some),
            Setting::Link => answered(&self.link, Option::is_some),
            Setting::Web => answered(&self.web, Option::is_some),
            Setting::Logo => answered(&self.has_a_logo, |has| *has),
            _ => Some(true),
        }
    }

    /// The settings to list: a row stands only once those before it do, so none pushes another down.
    fn listed(&self) -> Vec<Setting> {
        let settings = setting::GROUPS
            .iter()
            .flat_map(|(_, _, settings)| *settings);
        let known = settings.map_while(|setting| Some((*setting, self.has(*setting)?)));
        let listed = known.filter(|(_, has)| *has);
        listed.map(|(setting, _)| setting).collect()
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
            Screen::Settings => {
                let picked = self
                    .setting
                    .filter(|setting| self.has(*setting) != Some(false));
                Some(Place::Setting(picked.unwrap_or(Setting::Door)))
            }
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
                self.kept_vote = None;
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
        let is_beside = !design::one_page(design::widths::SIDE, cx);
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
                ui::gives_the_list_the_keys(window);
            }
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to its list, as a visit of its own: Back returns here.
    fn step_under(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(cx);
        ui::gives_the_list_the_keys(window);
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

    /// Has valset ask each validator's person: no press of this page is a vote.
    fn ask(&mut self, press: String, (motion, note): (Motion, String), cx: &mut Context<Self>) {
        let work = submits(cx.host(), Op::Ask { motion, note });
        self.act(Busy::Asking(press), work, cx);
    }

    fn take_back(&mut self, motion: Motion, cx: &mut Context<Self>) {
        let work = submits(cx.host(), Op::Unvote(motion));
        self.act(Busy::TakingBack, work, cx);
    }

    fn follow(&mut self, network: &following::Network, act: Act, cx: &mut Context<Self>) {
        let Some(following) = self.following.ready().and_then(Option::as_ref) else {
            return;
        };
        let whom = network.whom;
        let busy = Busy::Following { whom, act };
        match following.press(network, act) {
            Press::Sends(op) => {
                let (host, told) = (cx.host(), following.releaser.call(&op));
                let work = async move {
                    match host.ask::<NamedSubmit>(told).await {
                        Err(refusal) if is_declined(&refusal) => Err(refusal),
                        sent => Ok(design::failure(&sent).into_iter().collect()),
                    }
                };
                self.act(busy, work, cx);
            }
            Press::Asks(motion) => {
                let note = String::new();
                let work = submits(cx.host(), Op::Ask { motion, note });
                self.act(busy, work, cx);
            }
            Press::Seeks(network) => {
                let host = cx.host();
                let work = async move {
                    let seek = crosspond_contract::Op::Seek { network };
                    let sent = host.ask::<Submit<Crosspond>>(seek).await;
                    problems_unless_declined(host.ended(crosspond_contract::PROGRAM, sent).await)
                };
                self.act(busy, work, cx);
            }
            Press::NotTheirs => {}
        }
    }

    fn done(&self, act: &Busy) -> String {
        let about = self.place().map(|place| self.title(&place));
        let about = about.unwrap_or_default();
        match act {
            Busy::Asking(_) => say!(validators_are_asked_about, about),
            Busy::TakingBack => say!(your_vote_is_taken_back, about),
            Busy::Following { whom, act } => {
                let following = self.following.ready().and_then(Option::as_ref);
                let mut networks = following.into_iter().flat_map(|each| &each.networks);
                let network = networks.find(|network| network.whom == *whom);
                let name = network
                    .map(following::Network::name_and_channel)
                    .unwrap_or_default();
                let does = following::words(*act, &name);
                let is_asked = following.is_some_and(|following| {
                    let press = network.map(|network| following.press(network, *act));
                    matches!(press, Some(Press::Asks(_)))
                });
                match is_asked {
                    true => say!(validators_are_asked_does, does),
                    false => say!(sent_does, does),
                }
            }
        }
    }

    fn ends(&mut self, problems: Vec<String>, cx: &mut Context<Self>) {
        let taken = self.busy.as_ref().filter(|_| problems.is_empty());
        self.taken = taken.map(|act| self.done(act));
        self.said = Some(Said {
            place: self.place(),
            problems,
        });
        if self.taken.is_none() {
            self.busy = None;
        }
        self.network = self.network.set_aside();
        self.following = self.following.set_aside();
        cx.notify();
        self.read_again(cx);
    }

    /// A press that was taken goes on turning until what came of it is read, or what it asked for
    /// would stand there to be asked for once more.
    fn shows_what_came(&mut self, cx: &mut Context<Self>) {
        let is_behind = self.network.is_behind() | self.following.is_behind();
        if is_behind {
            return;
        }
        let Some(done) = self.taken.take() else {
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

/// What a program's answer says, `None` until it has given one or refused to.
fn answered<T>(read: &Reread<T>, says: impl Fn(&T) -> bool) -> Option<bool> {
    let refused = read.failed().map(|_| false);
    read.ready().map(says).or(refused)
}

async fn submits(host: Host, op: Op) -> Result<Vec<String>, Error> {
    let sent = host.ask::<Submit<Valset>>(op).await;
    problems_unless_declined(host.ended(valset_contract::PROGRAM, sent).await)
}

fn problems_unless_declined(ended: Ended) -> Result<Vec<String>, Error> {
    match ended {
        Ended::Unsent(refusal) if is_declined(&refusal) => Err(refusal),
        ended => Ok(design::ended(&ended).into_iter().collect()),
    }
}

async fn has_a_logo(host: Host) -> Result<bool, Error> {
    let live = programs_contract::ask::Program(profile_contract::PROGRAM.to_owned());
    let (_, live) = host.query(live).await?;
    Ok(live.is_some())
}

export_view!(Operations);

view::sentences!();
