//! Network settings: what has one value for the whole network, and the validators' votes that change
//! it (README).
use logo_view::Logo;
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use valset_contract::{Contract as Valset, Motion, Op};
use view::methods::catalog::CORE;
use view::methods::{
    BlobBody, ChainHeads, HostRoute, HostSession, NewBlob, PutBlobs, Session, Submit, Submitted,
};
use view::prelude::*;

mod by_vote;
mod core;
mod following;
mod network;
mod releases;
mod request;
mod schedule;
mod setting;
mod software;
mod turning;
mod ui;
mod values;
mod votes;
mod web;
mod who;
mod words;

#[cfg(test)]
mod tests;

use following::{Act, Following};
use network::Network;
use releases::Arrival;
use schedule::Schedule;
use setting::{Place, Setting};
use software::Software;
use values::{Entries, Wrong};
use votes::Vote;
use web::Web;

const CHANGED: &str = "What this network runs changed meanwhile, so nothing was sent. Press again.";
const VOTE_ROUTE: &str = "vote/";
const NODES_ROUTE: &str = "here";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Voting,
    Asking,
    TakingBack,
    Fetching,
    Bringing { done: usize, of: usize },
    Following { link: u64, act: Act },
}

struct Said {
    place: Place,
    problems: Vec<String>,
}

struct Bringing {
    left: Vec<String>,
    of: usize,
    op: Op,
}

#[derive(Default, Serialize, Deserialize)]
pub struct NetworkSettings {
    picked: Option<Place>,
    opened: bool,
    #[serde(skip)]
    network: Reread<Network>,
    #[serde(skip)]
    software: Reread<Software>,
    #[serde(skip)]
    following: Reread<Option<Following>>,
    #[serde(skip)]
    web: Reread<Option<Web>>,
    #[serde(skip)]
    schedule: Reread<Schedule>,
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
    proposes_another: bool,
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

impl View for NetworkSettings {
    const NAME: &'static str = "Network settings";
    const DESCRIPTION: &'static str = "What has one value for the whole network: its software, who joins and reads, how it runs and how it looks, and the validators' votes that change it.";
    const ICON: &'static str = "icons/settings.svg";
    const TINT: Tint = Tint::Blue;
    const DOORLESS: bool = true;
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
        let logo = cx.new(|_| Logo::default());
        self.sees_the_logo = Some(cx.observe(&logo, |_, _, cx| cx.notify()));
        self.logo = Some(logo);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.route_to(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.head_moved(head.height, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        self.read_again(cx);
    }
}

impl NetworkSettings {
    fn read_again(&mut self, cx: &mut Context<Self>) {
        self.read_network(cx);
        self.read_software(cx);
        self.read_following(cx);
        self.read_web(cx);
        self.read_schedule(cx);
        self.read_whether_it_has_a_logo(cx);
    }

    fn read_network(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.network,
            |view, reading| network::read(reading.host(), view.reader.clone()),
            Self::read_network,
            Self::pick_the_setting_a_vote_is_for,
        );
    }

    fn read_software(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.software,
            |view, reading| software::read(reading.host(), view.reader.clone()),
            Self::read_software,
        );
    }

    fn read_software_anew(&mut self, cx: &mut Context<Self>) {
        self.software = Reread::default();
        self.read_software(cx);
        cx.notify();
    }

    fn read_following(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.following,
            |view, reading| following::read(reading.host(), view.reader.clone()),
            Self::read_following,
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

    fn read_schedule(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.schedule,
            |_, reading| schedule::read(reading.host()),
            Self::read_schedule,
        );
    }

    fn read_whether_it_has_a_logo(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.has_a_logo,
            |_, reading| {
                let host = reading.host();
                async move { releases::runs(&host, profile_contract::PROGRAM).await }
            },
            Self::read_whether_it_has_a_logo,
        );
    }

    fn head_moved(&mut self, height: u64, cx: &mut Context<Self>) {
        let next = self.network.ready().and_then(Network::next_block);
        let lands = self.schedule.ready().and_then(Schedule::next_block);
        let has_passed = next.into_iter().chain(lands).any(|at| height >= at);
        if has_passed {
            self.network.ask_anew();
            self.software.ask_anew();
            self.schedule.ask_anew();
            self.read_again(cx);
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        if somebody_else {
            *self = Self {
                picked: self.picked.take(),
                opened: self.opened,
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

    fn route_to(&mut self, route: &str, cx: &mut Context<Self>) {
        if route == NODES_ROUTE {
            self.offers_nodes = true;
            self.opened = false;
            return cx.notify();
        }
        if let Some(vote) = route.strip_prefix(VOTE_ROUTE) {
            self.picked = Some(Place::Vote(vote.to_owned()));
            self.opened = true;
            self.pick_the_setting_a_vote_is_for(cx);
            cx.notify();
        }
    }

    fn nodes_link(&self) -> Option<String> {
        let chain: ducklink::ChainId = self.chain.parse().ok()?;
        let (chain, nodes) = (chain.authority(), halo_contract::PROGRAM);
        Some(format!("duck://{chain}/{nodes}/{NODES_ROUTE}"))
    }

    fn go_to_nodes(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.nodes_link() else {
            return;
        };
        self.offers_nodes = false;
        cx.host().open_link(&link);
        cx.notify();
    }

    fn pick_the_setting_a_vote_is_for(&mut self, cx: &mut Context<Self>) {
        let Some(Place::Vote(id)) = &self.picked else {
            return cx.notify();
        };
        let network = self.network.ready();
        let vote = network.and_then(|network| network.vote(id));
        if let Some(vote) = vote {
            self.picked = Some(self.place_of(vote));
        }
        cx.notify();
    }

    fn is_listed(&self, setting: Setting) -> bool {
        match setting {
            Setting::Following => matches!(self.following.ready(), Some(Some(_))),
            Setting::Web => matches!(self.web.ready(), Some(Some(_))),
            Setting::Logo => self.has_a_logo.ready() == Some(&true),
            _ => true,
        }
    }

    fn place_of(&self, vote: &Vote) -> Place {
        let setting = vote.setting().filter(|setting| self.is_listed(*setting));
        setting.map_or_else(|| Place::Vote(vote.id.clone()), Place::Setting)
    }

    fn votes_at<'a>(&self, network: &'a Network, place: &Place) -> Vec<&'a Vote> {
        let votes = network.votes.iter();
        votes.filter(|vote| self.place_of(vote) == *place).collect()
    }

    fn place(&self) -> Place {
        let picked = self.picked.clone().filter(|place| match place {
            Place::Setting(setting) => self.is_listed(*setting),
            Place::Vote(_) | Place::Coming { .. } => true,
        });
        picked.unwrap_or(Place::Setting(Setting::Software))
    }

    fn said(&self, place: &Place) -> &[String] {
        let said = self.said.as_ref().filter(|said| said.place == *place);
        said.map_or(&[], |said| &said.problems)
    }

    fn title(&self, place: &Place) -> String {
        match place {
            Place::Setting(setting) => setting.title().to_owned(),
            Place::Vote(id) => {
                let network = self.network.ready();
                let vote = network.and_then(|network| Some((network, network.vote(id)?)));
                vote.map_or_else(
                    || "This vote is over".to_owned(),
                    |(network, vote)| words::title(network, vote),
                )
            }
            Place::Coming { at, program } => {
                let schedule = self.schedule.ready();
                let change = schedule.and_then(|schedule| schedule.change(*at, program));
                change.map_or_else(|| program.clone(), |change| schedule::words(&change.change))
            }
        }
    }

    fn point(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.picked.as_ref() != Some(&place) {
            self.clear_the_entry();
        }
        self.picked = Some(place);
        cx.notify();
    }

    fn select(&mut self, place: Place, cx: &mut Context<Self>) {
        self.opened = true;
        self.point(place, cx);
    }

    fn clear_the_entry(&mut self) {
        self.entries = Entries::default();
        self.wrong = None;
        self.proposes_another = false;
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        cx.notify();
    }

    fn propose_another(&mut self, setting: Setting, window: &mut Window, cx: &mut Context<Self>) {
        self.proposes_another = true;
        if let Some(field) = values::first_field(setting) {
            gives_the_keys(field, window);
        }
        cx.notify();
    }

    fn propose_what_is_entered(
        &mut self,
        setting: Setting,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.wrong = None;
        match values::entered(setting, &self.entries) {
            Ok(Some(motion)) => self.vote(vec![motion], cx),
            Ok(None) => (),
            Err(wrong) => {
                self.said = Some(Said {
                    place: self.place(),
                    problems: vec![wrong.why.clone()],
                });
                gives_the_keys(wrong.field, window);
                self.wrong = Some(wrong);
                cx.notify();
            }
        }
    }

    fn vote(&mut self, motions: Vec<Motion>, cx: &mut Context<Self>) {
        let host = cx.host();
        let shown = self.network.ready().map(|network| network.waits.clone());
        let waits = shown.unwrap_or_default();
        let work = async move {
            for motion in motions {
                if let Some(why) = cast(&host, waits.vote(motion)).await {
                    return vec![why];
                }
            }
            Vec::new()
        };
        self.act(Busy::Voting, async move { Ok(work.await) }, cx);
    }

    fn take_back(&mut self, motions: Vec<Motion>, cx: &mut Context<Self>) {
        let host = cx.host();
        let work = async move {
            for motion in motions {
                let sent = host.ask::<Submit<Valset>>(Op::Unvote(motion)).await;
                if let Some(why) = refused(&host, sent).await {
                    return vec![why];
                }
            }
            Vec::new()
        };
        self.act(Busy::TakingBack, async move { Ok(work.await) }, cx);
    }

    fn follow(&mut self, network: following::Network, act: Act, cx: &mut Context<Self>) {
        let Some(following) = self.following.ready().cloned().flatten() else {
            return;
        };
        let link = network.link;
        let work = following::send(cx.host(), following, network, act);
        let busy = Busy::Following { link, act };
        self.act(busy, async move { Ok(work.await) }, cx);
    }

    fn fetch(&mut self, arrival: Arrival, cx: &mut Context<Self>) {
        let work = releases::fetch(cx.host(), arrival);
        self.act(Busy::Fetching, work, cx);
    }

    fn ask(&mut self, motion: Motion, cx: &mut Context<Self>) {
        let host = cx.host();
        let note = String::new();
        let work = async move {
            let sent = host.ask::<Submit<Valset>>(Op::Ask { motion, note }).await;
            Ok(refused(&host, sent).await.into_iter().collect())
        };
        self.act(Busy::Asking, work, cx);
    }

    fn ask_for_the_software(&mut self, cx: &mut Context<Self>) {
        let Some(shown) = self.software.ready().cloned() else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        self.begin(Busy::Asking);
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let now = software::read(host, reader).await?;
            let goes = |software: &Software| software.asks().map(|vote| vote.goes.clone());
            Ok((goes(&now) == goes(&shown)).then_some(now))
        };
        let looks = cx.land(work, |view, answer: Result<Option<Software>, Error>, cx| {
            let software = match answer {
                Ok(Some(software)) => software,
                Ok(None) => return view.ends(vec![CHANGED.to_owned()], cx),
                Err(refusal) => return view.ends(vec![design::sentence(&refusal)], cx),
            };
            let Some(op) = software.ask() else {
                return view.ends(vec![CHANGED.to_owned()], cx);
            };
            let left = software.brings();
            let of = left.len();
            view.bring(Bringing { left, of, op }, cx);
        });
        self.acting = Some(looks);
        cx.notify();
    }

    fn bring(&mut self, mut bringing: Bringing, cx: &mut Context<Self>) {
        cx.notify();
        let host = cx.host();
        if bringing.left.is_empty() {
            self.busy = Some(Busy::Asking);
            let asks = async move {
                let sent = host.ask::<Submit<Valset>>(bringing.op).await;
                Ok(refused(&host, sent).await.into_iter().collect())
            };
            let asks = cx.land(asks, |view, answer: Result<Vec<String>, Error>, cx| {
                let refused = |refusal| vec![design::sentence(&refusal)];
                view.ends(answer.unwrap_or_else(refused), cx);
            });
            self.acting = Some(asks);
            return;
        }
        let of = bringing.of;
        let done = of - bringing.left.len();
        self.busy = Some(Busy::Bringing { done, of });
        let body = BlobBody::Offered {
            blob: bringing.left.remove(0),
            len: 0,
        };
        let binary = NewBlob {
            kind: CORE.to_owned(),
            body,
        };
        let blobs = vec![binary];
        let work = host.put(PutBlobs { blobs });
        let brings = cx.land(work, move |view, held, cx| match held {
            Ok(_) => view.bring(bringing, cx),
            Err(refusal) => view.ends(vec![design::sentence(&refusal)], cx),
        });
        self.acting = Some(brings);
    }

    fn begin(&mut self, busy: Busy) {
        self.picked = Some(self.place());
        self.busy = Some(busy);
        self.said = None;
    }

    fn done(&self, act: Busy) -> String {
        let about = self.title(&self.place());
        match act {
            Busy::Voting => format!("Your vote is in: {about}"),
            Busy::Asking | Busy::Bringing { .. } => format!("Asked for approval: {about}"),
            Busy::TakingBack => format!("Your vote is taken back: {about}"),
            Busy::Fetching => "The new version is being brought here".to_owned(),
            Busy::Following { link, act } => {
                let following = self.following.ready().and_then(Option::as_ref);
                let mut networks = following
                    .into_iter()
                    .flat_map(|following| &following.networks);
                let network = networks.find(|network| network.link == link);
                let name = network.map(following::Network::title).unwrap_or_default();
                match act {
                    Act::Follow => format!("Sent: follow {name}"),
                    Act::Unfollow => format!("Sent: unfollow {name}"),
                    Act::TurnOn => format!("Sent: install updates from {name} automatically"),
                    Act::TurnOff => format!("Sent: install updates from {name} by hand"),
                }
            }
        }
    }

    fn ends(&mut self, problems: Vec<String>, cx: &mut Context<Self>) {
        let act = self.busy.take().filter(|_| problems.is_empty());
        if let Some(act) = act {
            let done = self.done(act);
            self.results.say(done);
            self.clear_the_entry();
        }
        self.said = Some(Said {
            place: self.place(),
            problems,
        });
        cx.notify();
        self.read_again(cx);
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
        self.begin(busy);
        let acting = cx.land(work, |view, answer: Result<Vec<String>, Error>, cx| {
            let problems = answer.unwrap_or_else(|refusal| vec![design::sentence(&refusal)]);
            view.ends(problems, cx);
        });
        self.acting = Some(acting);
        cx.notify();
    }
}

fn gives_the_keys(field: &'static str, window: &mut Window) {
    if !window.touch() {
        window.focus(field);
    }
}

async fn refused(host: &Host, sent: Result<Submitted, Error>) -> Option<String> {
    let ended = host.ended(valset_contract::PROGRAM, sent).await;
    design::ended(&ended)
}

async fn cast(host: &Host, vote: Op) -> Option<String> {
    use vote_view::RoleVote;
    let is_for_a_role = vote_view::is_role_vote(valset_contract::PROGRAM, &abi::encode(&vote));
    let sent = host.ask::<Submit<Valset>>(vote.clone()).await;
    if !is_for_a_role {
        return refused(host, sent).await;
    }
    match vote_view::submitted(host, vote, sent).await {
        Ok(RoleVote::Applied | RoleVote::Counted { .. }) => None,
        Ok(refused) => Some(refused.message()),
        Err(why) => Some(why),
    }
}

export_view!(NetworkSettings);
