//! Apps: every app this node's pack offers beside what the network runs, and the one act each takes
//! in its own pane: adding it, updating it, or taking a change back before it lands (README).
use hosting_view::{Door, Hosted, Press, Row};
use programs_contract::Op;
use schedule_view::{Reader, Way};
use serde::{Deserialize, Serialize};
use view::methods::{BulkStep, ChainHeads, HaloAt, HostSession, Session, Submit};
use view::prelude::*;

pub mod adding;
pub mod channel;
pub mod clock;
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

use nodes::Nodes;
use pack::{Checked, Next, Pack};
use picked::{Picked, Shown};
use shelf::{Shelf, read_pack};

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
    Updating,
    Releasing,
    Going,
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
            let apps = shelf.apps().into_iter();
            let apps: Vec<&str> = apps.filter(|app| self.group(shelf, app) == group).collect();
            (group, apps)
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
        let is_listed = |id: &&str| shelf.apps().contains(id);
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
        let picked = self.app();
        let is_shown = |said: &&Said| {
            let is_here = said.app.is_none() || said.app == picked;
            acts.contains(&said.act) && is_here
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
        let released = self.shelf.ready().map_or(0, Shelf::released_to_go);
        if released == 0 {
            return self.update_the_packs(cx);
        }
        let host = cx.host();
        let work = async move {
            let problem = channel::go_latest(&host).await?;
            Ok(problem.into_iter().collect())
        };
        self.act(Busy::Releasing, work, cx);
    }

    fn go(&mut self, cx: &mut Context<Self>) {
        let app = self.app();
        let shelf = self.shelf.ready();
        let update = app.and_then(|app| shelf?.released(&app));
        let Some(arrival) = update.map(|update| update.arrival) else {
            return;
        };
        let host = cx.host();
        let work = async move { Ok(channel::go(&host, arrival).await.into_iter().collect()) };
        self.act(Busy::Going, work, cx);
    }

    fn update_the_packs(&mut self, cx: &mut Context<Self>) {
        let asked = self.shelf.ready().map(Shelf::outdated);
        let asked = asked.unwrap_or_default();
        let Some(first) = asked.first().cloned() else {
            return;
        };
        self.select(first, cx);
        self.check(asked, cx);
    }

    fn check(&mut self, asked: Vec<String>, cx: &mut Context<Self>) {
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
        let work = async move { pack::check(&host, &reader, &pack, &asked).await };
        cx.land(work, |view, answer: Result<Checked, Error>, cx| {
            view.busy = None;
            let problem = match answer {
                Ok(checked) => {
                    view.checked = Some(checked);
                    view.drop_a_stale_check().then(|| CHANGED.to_owned())
                }
                Err(refusal) => Some(design::sentence(&refusal)),
            };
            view.said = problem.map(|problem| Said {
                act: Busy::Checking,
                app,
                problems: vec![problem],
            });
            cx.notify();
            let checked = view.checked.as_ref().zip(view.pack());
            let goes = checked.is_some_and(|(checked, pack)| pack.is_all_that_was_asked(checked));
            if goes {
                view.update(cx);
            }
        })
        .detach();
        cx.notify();
    }

    fn update(&mut self, cx: &mut Context<Self>) {
        let (Some(pack), Some(checked)) = (self.pack(), self.checked.clone()) else {
            return;
        };
        let offered = pack.as_the_node_offers();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_pack(&host, &reader, offered).await?;
            if !pack.still_judged(&checked) {
                return Ok(vec![CHANGED.to_owned()]);
            }
            let (steps, web) = match pack.next(&checked) {
                Next::Send { steps, web, .. } => (steps, web),
                Next::VoteWebApp(archive) => (Vec::new(), Some(archive)),
                _ => return Ok(Vec::new()),
            };
            let votes = !pack.voices.is_empty() && !steps.is_empty();
            let allows = match votes {
                true => allows(&host, &pack, &checked, &steps).await?,
                false => Vec::new(),
            };
            Ok(send(&host, &pack, steps, allows, web).await)
        };
        self.act(Busy::Updating, work, cx);
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some((app, pack)) = self.app().zip(self.pack()) else {
            return;
        };
        let offered = pack.as_the_node_offers();
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_pack(&host, &reader, offered).await?;
            let steps = pack.take_back(&reader, &app);
            Ok(send(&host, &pack, steps, Vec::new(), None).await)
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
        let app = picked.filter(|_| busy != Busy::Releasing);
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
            let packs_are_left = busy == Busy::Releasing && is_done;
            if packs_are_left {
                view.update_the_packs(cx);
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

async fn send(
    host: &Host,
    pack: &Pack,
    steps: Vec<(Op, Way)>,
    allows: Vec<(String, halo_contract::Op)>,
    web: Option<abi::BlobId>,
) -> Vec<String> {
    let web = web.map(web_app::vote);
    let several = steps.len() + allows.len() + usize::from(web.is_some()) > 1;
    let go_as_one = pack.bulks && several;
    if go_as_one {
        let step = |target: &str, body: Vec<u8>| BulkStep {
            target: target.to_owned(),
            body,
            fills: Vec::new(),
        };
        let web = web.map(|vote| step(valset_contract::PROGRAM, abi::encode(&vote)));
        let whole = step(updates_contract::PROGRAM, abi::encode(&pack.whole(&steps)));
        let votes = allows.iter().map(|(_, op)| hosting_view::motion(op));
        let beside = web.into_iter().chain([whole]).collect();
        let sent = schedule_view::send_as_one(host, &steps, votes.collect(), beside).await;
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
    if let Some(vote) = web {
        let sent = host.ask::<Submit<valset_contract::Contract>>(vote).await;
        problem.extend(design::failure(&sent));
    }
    for (op, way) in steps {
        problem.extend(schedule_view::send(host, op, way).await.err());
    }
    problem
}

export_view!(Apps);
