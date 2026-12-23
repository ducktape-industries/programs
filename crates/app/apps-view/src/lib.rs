//! Apps: every app this node's pack offers beside what the network runs, and the one act each takes
//! in its own pane: adding it, updating it, or taking a change back before it lands (README).
use std::collections::VecDeque;

use hosting_view::{Door, Hosted, Press, Row};
use programs_contract::Op;
use schedule_view::{Reader, Way};
use serde::{Deserialize, Serialize};
use view::methods::{ChainHeads, HaloAt, HostSession, OpCorePut, Session, Submit};
use view::prelude::*;

pub mod adding;
pub mod by_vote;
pub mod channel;
pub mod clock;
pub mod core_row;
pub mod following;
mod names;
pub mod nodes;
mod old_page;
pub mod pack;
mod picked;
mod shelf;
mod ui;
mod web_app;

#[cfg(test)]
mod tests;

use channel::Channels;
use following::{Act, Network};
use nodes::Nodes;
use pack::{Asked, Checked, Next, Pack};
use picked::{Picked, Shown};
use shelf::{Shelf, read_again};

const CHANGED: &str =
    "What this network runs changed since the check, so nothing was sent. Press again.";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    All,
    Running,
    ToAdd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Group {
    Updates,
    NotAllowed,
    Running,
    ToAdd,
    Views,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Checking,
    Bringing { done: usize, of: usize },
    Updating,
    Fetching { all: bool },
    Following { link: u64, act: Act },
    TakingBack,
    Allowing,
    Adding,
    Hosting,
}

struct Said {
    act: Busy,
    app: Option<String>,
    problems: Vec<String>,
}

struct Bringing {
    app: Option<String>,
    checked: Checked,
    left: VecDeque<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Apps {
    shelf: Reread<Shelf>,
    selected: Option<String>,
    filter: Filter,
    opened: bool,
    #[serde(skip)]
    code_is_open: bool,
    #[serde(skip)]
    search: TextField,
    #[serde(skip)]
    nodes: Reread<Nodes>,
    #[serde(skip)]
    picked: Reread<Picked>,
    #[serde(skip)]
    here: Reread<Door>,
    #[serde(skip)]
    reader: Reader,
    #[serde(skip)]
    checked: Option<Checked>,
    #[serde(skip)]
    busy: Option<Busy>,
    #[serde(skip)]
    said: Option<Said>,
}

impl View for Apps {
    const NAME: &'static str = "Apps";
    const DESCRIPTION: &'static str = "Every app this network can run: adding one, updating what runs, and taking a change back before it lands.";
    const ICON: &'static str = "icons/package.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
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

impl Apps {
    fn read_again(&mut self, cx: &mut Context<Self>) {
        self.reread(cx);
        self.reread_nodes(cx);
        self.read_here(cx);
    }

    fn reread(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.shelf,
            |view, reading| shelf::read(reading.host(), view.reader.clone()),
            Self::reread,
            |view, cx| {
                view.drop_a_stale_check();
                cx.notify();
                view.read_picked(cx);
            },
        );
    }

    fn reread_nodes(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.nodes,
            |view, reading| nodes::read(reading.host(), view.reader.clone()),
            Self::reread_nodes,
            Self::read_picked,
        );
    }

    fn read_picked(&mut self, cx: &mut Context<Self>) {
        let pack = self.pack().cloned();
        let Some((app, pack)) = self.app().zip(pack) else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.picked,
            |view, reading| picked::read(reading.host(), view.reader.clone(), pack, app),
            Self::read_picked,
        );
    }

    fn read_here(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.here,
            |_, reading| hosting_view::door(reading.host(), HaloAt::Node),
            Self::read_here,
        );
    }

    fn head_moved(&mut self, height: u64, cx: &mut Context<Self>) {
        let next = self.pack().and_then(Pack::next_block);
        let has_passed = next.is_some_and(|at| height >= at);
        if has_passed {
            self.shelf.ask_anew();
            self.read_again(cx);
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let reader = Reader::of(&session);
        if reader != self.reader {
            self.reader = reader;
            self.checked = None;
            self.read_again(cx);
        }
    }

    fn pack(&self) -> Option<&Pack> {
        Some(&self.shelf.ready()?.pack)
    }

    fn channels(&self) -> Channels {
        let shelf = self.shelf.ready();
        let channels = shelf.and_then(|shelf| shelf.channels.clone());
        channels.unwrap_or_default()
    }

    fn lacks(&self, app: &str) -> Option<&Row> {
        self.nodes.ready()?.lacks.get(app)
    }

    fn needs_a_node(&self, app: &str) -> bool {
        let nodes = self.nodes.ready();
        nodes.is_some_and(|nodes| nodes.on_no_node.iter().any(|name| name == app))
    }

    fn group(&self, shelf: &Shelf, app: &str) -> Group {
        let is_view = shelf.pack.offer(app).is_some_and(|offer| offer.view);
        match (shelf.is_update(app), shelf.runs(app), is_view) {
            (true, ..) => Group::Updates,
            (false, true, _) if self.lacks(app).is_some() => Group::NotAllowed,
            (false, true, _) => Group::Running,
            (false, false, false) => Group::ToAdd,
            (false, false, true) => Group::Views,
        }
    }

    fn grouped<'a>(&self, shelf: &'a Shelf) -> Vec<(Group, Vec<&'a str>)> {
        let of = |group: Group| {
            let rows = shelf.rows().into_iter();
            let rows: Vec<&str> = rows.filter(|row| self.group(shelf, row) == group).collect();
            (group, rows)
        };
        [
            Group::Updates,
            Group::NotAllowed,
            Group::Running,
            Group::ToAdd,
            Group::Views,
        ]
        .map(of)
        .into()
    }

    fn app(&self) -> Option<String> {
        let shelf = self.shelf.ready()?;
        let is_listed = |id: &&str| shelf.rows().contains(id);
        let selected = self.selected.as_deref().filter(is_listed);
        let groups = self.grouped(shelf).into_iter();
        let first = groups.flat_map(|(_, apps)| apps).next();
        selected.or(first).map(str::to_owned)
    }

    fn keep_picked(&mut self) -> Option<String> {
        self.selected = self.app();
        self.selected.clone()
    }

    fn shown(&self, app: &str) -> Option<&Result<Shown, String>> {
        let picked = self.picked.ready()?;
        (picked.app == app).then_some(&picked.read)
    }

    fn hosted(&self, app: &str) -> Option<&Hosted> {
        self.shown(app)?.as_ref().ok()?.hosted.as_ref()
    }

    fn said(&self, acts: &[Busy]) -> &[String] {
        self.said_where(|act| acts.contains(&act))
    }

    fn said_of_following(&self) -> &[String] {
        self.said_where(|act| matches!(act, Busy::Following { .. }))
    }

    fn said_where(&self, is_one: impl Fn(Busy) -> bool) -> &[String] {
        let picked = self.app();
        let is_shown = |said: &&Said| {
            let is_here = said.app.is_none() || said.app == picked;
            is_one(said.act) && is_here
        };
        let said = self.said.as_ref().filter(is_shown);
        said.map_or(&[], |said| &said.problems)
    }

    fn drop_a_stale_check(&mut self) -> bool {
        let Some(checked) = &self.checked else {
            return false;
        };
        let stands = self.pack().is_some_and(|pack| pack.still_judged(checked));
        if !stands {
            self.checked = None;
        }
        !stands
    }

    fn select(&mut self, id: String, cx: &mut Context<Self>) {
        self.opened = true;
        self.code_is_open = false;
        self.selected = Some(id);
        self.read_picked(cx);
        cx.notify();
    }

    fn set_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.filter = filter;
        cx.notify();
    }

    fn toggle_code(&mut self, cx: &mut Context<Self>) {
        self.code_is_open = !self.code_is_open;
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        self.opened = false;
        cx.notify();
    }

    fn update_all(&mut self, cx: &mut Context<Self>) {
        let to_fetch = self.shelf.ready().map(Shelf::to_fetch);
        let to_fetch = to_fetch.unwrap_or_default();
        match to_fetch.is_empty() {
            true => self.update_what_is_here(cx),
            false => self.fetch(to_fetch, true, cx),
        }
    }

    fn update_what_is_here(&mut self, cx: &mut Context<Self>) {
        let asked = self.shelf.ready().map(Shelf::outdated);
        let asked = asked.unwrap_or_default();
        let Some(first) = asked.first().cloned() else {
            return;
        };
        self.select(first, cx);
        self.check(Asked::All(asked), cx);
    }

    fn fetch(&mut self, arrivals: Vec<u64>, all: bool, cx: &mut Context<Self>) {
        let bulks = self.pack().is_some_and(|pack| pack.bulks);
        let work = channel::fetch(cx.host(), bulks, arrivals);
        self.act(Busy::Fetching { all }, work, cx);
    }

    fn follow(&mut self, network: Network, act: Act, cx: &mut Context<Self>) {
        let shelf = self.shelf.ready();
        let Some(following) = shelf.and_then(|shelf| shelf.following.clone()) else {
            return;
        };
        let link = network.link;
        let work = following::send(cx.host(), following, network, act);
        self.act(Busy::Following { link, act }, work, cx);
    }

    fn check(&mut self, asked: Asked, cx: &mut Context<Self>) {
        let Some(pack) = self.pack().cloned() else {
            return;
        };
        if self.busy.is_some() {
            return;
        }
        let app = self.keep_picked();
        self.busy = Some(Busy::Checking);
        self.checked = None;
        self.said = None;
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move { pack::check(&host, &reader, &pack, asked).await };
        cx.land(work, |view, answer: Result<Checked, Error>, cx| {
            match answer {
                Ok(checked) => {
                    let left = checked.brings.clone().into();
                    view.bring(Bringing { app, checked, left }, cx);
                }
                Err(refusal) => view.stops_checking(app, design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    fn stops_checking(&mut self, app: Option<String>, problem: String) {
        self.busy = None;
        self.said = Some(Said {
            act: Busy::Checking,
            app,
            problems: vec![problem],
        });
    }

    fn bring(&mut self, mut bringing: Bringing, cx: &mut Context<Self>) {
        let of = bringing.checked.brings.len();
        let done = of - bringing.left.len();
        let Some(binary) = bringing.left.pop_front() else {
            return self.finish_the_check(bringing.app, bringing.checked, cx);
        };
        self.busy = Some(Busy::Bringing { done, of });
        let host = cx.host();
        let work = async move { host.ask::<OpCorePut>(binary).await };
        cx.land(work, move |view, answer: Result<(), Error>, cx| {
            match answer {
                Ok(()) => view.bring(bringing, cx),
                Err(refusal) => view.stops_checking(bringing.app, design::sentence(&refusal)),
            }
            cx.notify();
        })
        .detach();
    }

    fn finish_the_check(&mut self, app: Option<String>, checked: Checked, cx: &mut Context<Self>) {
        self.busy = None;
        self.checked = Some(checked);
        if self.drop_a_stale_check() {
            return self.stops_checking(app, CHANGED.to_owned());
        }
        self.show_what_goes(cx);
        let checked = self.checked.as_ref().zip(self.pack());
        let goes = checked.is_some_and(|(checked, pack)| pack.is_all_that_was_asked(checked));
        if goes {
            self.update(cx);
        }
    }

    fn show_what_goes(&mut self, cx: &mut Context<Self>) {
        let (Some(app), Some(checked)) = (self.app(), &self.checked) else {
            return;
        };
        let stays_behind = checked.unfit.contains_key(&app);
        let goes = checked.apps.first().filter(|_| stays_behind);
        if let Some((app, _)) = goes {
            self.selected = Some(app.clone());
            self.read_picked(cx);
        }
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let (Some(pack), Some(checked)) = (self.pack().cloned(), self.checked.clone()) else {
            return;
        };
        let channels = self.channels();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_again(&host, &reader, pack).await?;
            if !pack.still_judged(&checked) {
                return Ok(vec![CHANGED.to_owned()]);
            }
            let Next::Send { steps, beside, .. } = pack.next(&checked) else {
                return Ok(Vec::new());
            };
            let votes_to_allow = !pack.voices.is_empty() && !steps.is_empty();
            let allows = match votes_to_allow {
                true => allows(&host, &pack, &checked, &steps).await?,
                false => Vec::new(),
            };
            let beside_it = beside.iter().map(|(app, _)| app.as_str());
            let sent = steps.iter().filter_map(|(op, _)| pack::app_of(op));
            let sent: Vec<&str> = sent.chain(beside_it).collect();
            let settles = channels.arrivals_of(&sent);
            let votes = beside.into_iter().map(|(_, vote)| vote).collect();
            let sending = Sending {
                steps,
                allows,
                votes,
                settles,
            };
            Ok(send(&host, &pack, sending).await)
        };
        self.act(Busy::Updating, work, cx);
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some((app, pack)) = self.app().zip(self.pack().cloned()) else {
            return;
        };
        let channels = self.channels();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_again(&host, &reader, pack).await?;
            let steps = pack.take_back(&reader, &app);
            let cancels = steps.iter().filter_map(|(op, _)| pack::app_of(op));
            let cancels: Vec<&str> = cancels.collect();
            let sending = Sending {
                settles: channels.arrivals_of(&cancels),
                steps,
                ..Sending::default()
            };
            Ok(send(&host, &pack, sending).await)
        };
        self.act(Busy::TakingBack, work, cx);
    }

    fn allow(&mut self, cx: &mut Context<Self>) {
        let app = self.app();
        let row = app.and_then(|app| self.lacks(&app).cloned());
        let Some(row) = row else {
            return;
        };
        let host = cx.host();
        let work = async move {
            let mut refused = Vec::new();
            for op in &row.votes() {
                refused.extend(hosting_view::vote(&host, op).await.err());
            }
            Ok(refused)
        };
        self.act(Busy::Allowing, work, cx);
    }

    fn add(&mut self, cx: &mut Context<Self>) {
        let app = self.app();
        let shown = app.and_then(|app| self.shown(&app)?.clone().ok());
        let Some((shown, pack)) = shown.zip(self.pack().cloned()) else {
            return;
        };
        self.act(Busy::Adding, adding::add(cx.host(), pack, shown.adds), cx);
    }

    fn press(&mut self, press: Press, cx: &mut Context<Self>) {
        let Some(app) = self.app() else {
            return;
        };
        let sent = hosting_view::send(cx.host(), app, press);
        let work = async move { Ok(sent.await?.into_iter().collect()) };
        self.act(Busy::Hosting, work, cx);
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
        let picked = self.keep_picked();
        let is_about_all = busy == Busy::Fetching { all: true };
        let app = picked.filter(|_| !is_about_all);
        self.busy = Some(busy);
        self.said = None;
        cx.land(work, move |view, answer: Result<Vec<String>, Error>, cx| {
            view.busy = None;
            let problems = answer.unwrap_or_else(|refusal| vec![design::sentence(&refusal)]);
            let is_done = problems.is_empty();
            view.said = Some(Said {
                act: busy,
                app,
                problems,
            });
            cx.notify();
            view.read_again(cx);
            let goes_on = is_about_all && is_done;
            if goes_on {
                view.update_what_is_here(cx);
            }
        })
        .detach();
        cx.notify();
    }
}

async fn allows(
    host: &Host,
    pack: &Pack,
    checked: &Checked,
    steps: &[(Op, Way)],
) -> Result<Vec<(String, halo_contract::Op)>, Error> {
    let sent: Vec<&str> = steps
        .iter()
        .filter_map(|(op, _)| pack::app_of(op))
        .collect();
    let mut codes = pack.new_codes(&checked.apps);
    codes.retain(|(app, _)| sent.contains(&app.as_str()));
    let lacks = nodes::lacking(host, codes).await?;
    let was_shown = |(app, row): &(String, Row)| {
        let shown = checked.allows.get(app).map(Row::asks).unwrap_or_default();
        row.asks().iter().all(|asked| shown.contains(asked))
    };
    let votes = lacks.into_iter().filter(was_shown).flat_map(|(app, row)| {
        let votes = row.votes().into_iter();
        votes.map(move |op| (app.clone(), op))
    });
    Ok(votes.collect())
}

/// What one press sends: changes to what runs, the votes that allow what their code newly does on a
/// node, the votes on what goes up by one of its own, and the arrivals release then reads anew.
#[derive(Default)]
struct Sending {
    steps: Vec<(Op, Way)>,
    allows: Vec<(String, halo_contract::Op)>,
    votes: Vec<valset_contract::Op>,
    settles: Vec<u64>,
}

async fn send(host: &Host, pack: &Pack, sending: Sending) -> Vec<String> {
    let Sending {
        steps,
        allows,
        votes,
        settles,
    } = sending;
    let settles = settles.into_iter();
    let settles = settles.map(|arrival| release_contract::Op::Settle { arrival });
    let several = steps.len() + allows.len() + votes.len() + settles.len() > 1;
    let go_as_one = pack.bulks && several;
    if go_as_one {
        let votes = votes.iter().map(abi::encode);
        let votes = votes.map(|vote| schedule_view::step(valset_contract::PROGRAM, vote));
        let whole = (!steps.is_empty()).then(|| {
            let whole = abi::encode(&pack.whole(&steps));
            schedule_view::step(updates_contract::PROGRAM, whole)
        });
        let settles = settles
            .map(|settle| schedule_view::step(release_contract::PROGRAM, abi::encode(&settle)));
        let allowing = allows.iter().map(|(_, op)| hosting_view::motion(op));
        let beside = votes.chain(settles).chain(whole).collect();
        let sent = schedule_view::send_as_one(host, &steps, allowing.collect(), beside).await;
        let Err(undone) = sent else {
            return Vec::new();
        };
        let changed = steps.iter().filter_map(|(op, _)| pack::app_of(op));
        let allowed = allows.iter().map(|(app, _)| app.as_str());
        let apps: Vec<&str> = changed.chain(allowed).collect();
        return pack.why_undone(&apps, undone);
    }
    let mut problem = Vec::new();
    for (app, op) in &allows {
        let refused = hosting_view::vote(host, op).await.err();
        problem.extend(refused.map(|why| pack.why(app, &why)));
    }
    for vote in votes {
        let sent = host.ask::<Submit<valset_contract::Contract>>(vote).await;
        problem.extend(design::failure(&sent));
    }
    for (op, way) in steps {
        problem.extend(schedule_view::send(host, op, way).await.err());
    }
    for settle in settles {
        let sent = host.ask::<Submit<release_contract::Contract>>(settle).await;
        problem.extend(design::failure(&sent));
    }
    problem
}

export_view!(Apps);
