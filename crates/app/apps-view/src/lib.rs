//! Apps: every app this node's pack offers beside what the network runs, and the one act each takes
//! in its own pane: adding it, updating it, taking a change back before it lands, or undoing the last
//! one after (README).
use hosting_view::{Door, Hosted, Press, Row};
use programs_contract::Op;
use schedule_view::{Reader, Undone, Way};
use serde::{Deserialize, Serialize};
use view::Task;
use view::host::needs_press;
use view::methods::{ChainHeads, HaloAt, HostSession, Session, Submit};
use view::prelude::*;

pub mod adding;
pub mod by_vote;
pub mod channel;
mod linked;
mod names;
pub mod nodes;
mod old_page;
pub mod pack;
mod picked;
mod senders;
mod shelf;
mod ui;
mod undo;
mod web_app;

#[cfg(test)]
mod tests;

use channel::{Channels, Sent};
use nodes::Nodes;
use pack::{Asked, Checked, Next, Pack};
use picked::{Picked, Shown};
use senders::Senders;
use shelf::{Catalog, Offering, Parts, Plan, Roster, Shelf, read_again};
use ui::NONE_MATCH;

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
    Fetching { all: bool },
    Stopping,
    TakingBack,
    Undoing,
    Allowing,
    Adding,
    Hosting,
}

/// What became of a press: one spent before its op asked the person needs another.
enum Went {
    Through,
    Refused(Vec<String>),
    NeedsPress(Option<Box<Checked>>),
}

impl From<Vec<String>> for Went {
    fn from(problems: Vec<String>) -> Went {
        match problems.is_empty() {
            true => Went::Through,
            false => Went::Refused(problems),
        }
    }
}

impl From<Vec<Undone>> for Went {
    fn from(undone: Vec<Undone>) -> Went {
        let (waits, refused): (Vec<Undone>, Vec<Undone>) =
            undone.into_iter().partition(|undone| undone.needs_press);
        let refused = refused.into_iter().flat_map(|undone| {
            let untaken = undone.untaken.into_iter().map(|(_, why)| why);
            [undone.why].into_iter().chain(untaken)
        });
        let refused: Vec<String> = refused.collect();
        let only_waits = refused.is_empty() && !waits.is_empty();
        match only_waits {
            true => Went::NeedsPress(None),
            false => refused.into(),
        }
    }
}

struct Said {
    act: Busy,
    app: Option<String>,
    went: Went,
}

fn is_out<T>(read: &Loadable<T>) -> bool {
    matches!(read, Loadable::Loading(_) | Loadable::Reloading(..))
}

fn has_nothing_yet<T>(read: &Loadable<T>) -> bool {
    matches!(read, Loadable::Loading(_))
}

#[derive(Default, Serialize, Deserialize)]
pub struct Apps {
    shelf: Option<Shelf>,
    #[serde(skip)]
    catalog: Reread<Catalog>,
    #[serde(skip)]
    roster: Reread<Roster>,
    #[serde(skip)]
    sent: Reread<Option<Sent>>,
    #[serde(skip)]
    plan: Reread<Plan>,
    #[serde(skip)]
    senders: Reread<Option<Senders>>,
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
    is_connected: bool,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    reader: Reader,
    #[serde(skip)]
    chain: String,
    #[serde(skip)]
    answers: design::Answers,
    #[serde(skip)]
    checked: Option<Checked>,
    #[serde(skip)]
    busy: Option<Busy>,
    #[serde(skip)]
    pressed: Option<(String, Press)>,
    // ended with its account: what is left of it is never signed by the next
    #[serde(skip)]
    acting: Option<Task<()>>,
    #[serde(skip)]
    said: Option<Said>,
    #[serde(skip)]
    results: design::Results,
    #[serde(skip)]
    told: design::Told,
}

impl View for Apps {
    const NAME: &'static str = "Apps";
    const DESCRIPTION: &'static str = "Every app this network can run: adding one, updating what runs, taking a change back before it lands, and undoing the last one.";
    const ICON: &'static str = "icons/package.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = "Monitor";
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
        self.reread_catalog(cx);
        self.reread_the_network(cx);
    }

    fn reread_the_network(&mut self, cx: &mut Context<Self>) {
        self.reread_roster(cx);
        self.reread_sent(cx);
        self.reread_nodes(cx);
        self.read_here(cx);
    }

    fn reread_catalog(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.catalog,
            |_, reading| shelf::catalog(reading.host()),
            Self::reread_catalog,
            Self::reread_what_is_made_of_it,
        );
    }

    fn reread_roster(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.roster,
            |_, reading| shelf::roster(reading.host()),
            Self::reread_roster,
            Self::reread_what_is_made_of_it,
        );
    }

    fn reread_sent(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.sent,
            |view, reading| channel::read(reading.host(), view.reader.account),
            Self::reread_sent,
            Self::reread_what_is_made_of_it,
        );
    }

    fn reread_what_is_made_of_it(&mut self, cx: &mut Context<Self>) {
        self.reread_plan(cx);
        self.reread_senders(cx);
    }

    fn parts(&self) -> Option<Parts> {
        let is_out = [
            is_out(&self.catalog),
            is_out(&self.roster),
            is_out(&self.sent),
        ];
        let roster = self.roster.ready().filter(|_| !is_out.contains(&true))?;
        let sent = match self.sent.ready() {
            Some(sent) => sent.clone(),
            None => roster.releaser().map(Sent::unread),
        };
        Some(Parts {
            catalog: self.catalog.ready().cloned().unwrap_or_default(),
            roster: roster.clone(),
            sent,
        })
    }

    fn reread_plan(&mut self, cx: &mut Context<Self>) {
        let Some(parts) = self.parts() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.plan,
            |view, reading| parts.plan(reading.host(), view.reader.clone()),
            Self::reread_plan,
            Self::lay_out,
        );
    }

    fn reread_senders(&mut self, cx: &mut Context<Self>) {
        let Some(parts) = self.parts() else {
            return;
        };
        let is_read = self.sent.ready().is_some();
        let sent = parts.sent.filter(|_| is_read);
        cx.reread_then(
            self,
            |view| &mut view.senders,
            |_, reading| {
                let host = reading.host();
                async move {
                    match sent {
                        Some(sent) => senders::read(&host, sent).await,
                        None => Ok(None),
                    }
                }
            },
            Self::reread_senders,
            Self::lay_out,
        );
    }

    fn laid_out(&self) -> Option<Shelf> {
        let parts = self.parts()?;
        let is_out = is_out(&self.plan) || is_out(&self.senders);
        if is_out {
            return None;
        }
        let offering = match (self.catalog.failed(), parts.catalog.apps.is_empty()) {
            (Some(refusal), _) => Offering::Unread(refusal.clone()),
            (None, true) => Offering::Nothing,
            (None, false) => Offering::Apps,
        };
        let sent_unread = self.sent.failed().filter(|_| parts.sent.is_some());
        let sent_unread = sent_unread.cloned();
        let plan = match (self.plan.ready(), self.plan.failed()) {
            (Some(plan), _) => plan.clone(),
            (None, Some(refusal)) => parts.unplanned(refusal.clone()),
            (None, None) => return None,
        };
        Some(Shelf {
            pack: plan.pack,
            channels: plan.channels,
            senders: self.senders.ready().cloned().flatten(),
            offering,
            sent_unread,
            senders_unread: self.senders.failed().cloned(),
        })
    }

    fn lay_out(&mut self, cx: &mut Context<Self>) {
        let Some(shelf) = self.laid_out() else {
            return;
        };
        let is_another = self.shelf.as_ref() != Some(&shelf);
        if is_another {
            self.shelf = Some(shelf);
            self.drop_a_stale_check();
            cx.notify();
        }
        self.read_picked(cx);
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

    fn reread_picked(&mut self, cx: &mut Context<Self>) {
        self.picked = Reread::default();
        self.read_picked(cx);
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
            self.roster.ask_anew();
            self.sent.ask_anew();
            self.plan.ask_anew();
            self.senders.ask_anew();
            self.reread_the_network(cx);
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        if somebody_else {
            *self = Self {
                selected: self.selected.take(),
                filter: self.filter,
                opened: self.opened,
                code_is_open: self.code_is_open,
                search: std::mem::take(&mut self.search),
                catalog: std::mem::take(&mut self.catalog),
                roster: std::mem::take(&mut self.roster),
                here: std::mem::take(&mut self.here),
                is_connected: self.is_connected,
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
            cx.notify();
        }
        let is_back = session.connected && !self.is_connected;
        self.is_connected = session.connected;
        let reader = Reader::of(&session);
        self.chain = session.chain_id;
        if somebody_else || reader != self.reader {
            self.reader = reader;
            self.checked = None;
            self.read_again(cx);
        } else if is_back {
            self.reread_catalog(cx);
        }
    }

    fn pack(&self) -> Option<&Pack> {
        Some(&self.shelf.as_ref()?.pack)
    }

    fn channels(&self) -> Option<&Channels> {
        self.shelf.as_ref()?.channels.as_ref()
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

    fn query(&self) -> String {
        self.search.text().trim().to_lowercase()
    }

    fn listed<'a>(&self, shelf: &'a Shelf) -> Vec<(Group, Vec<&'a str>)> {
        let query = self.query();
        let filter = match shelf.offers_apps() {
            true => self.filter,
            false => Filter::All,
        };
        let is_listed = |app: &&str| {
            if !query.is_empty() {
                let words = format!("{} {}", shelf.title(app), shelf.summary(app));
                return words.to_lowercase().contains(&query);
            }
            match filter {
                Filter::All => true,
                Filter::Running => shelf.runs(app),
                Filter::ToAdd => !shelf.runs(app),
            }
        };
        let groups = self.grouped(shelf).into_iter();
        let groups = groups.map(|(group, apps)| {
            let apps: Vec<&str> = apps.into_iter().filter(is_listed).collect();
            (group, apps)
        });
        groups.filter(|(_, apps)| !apps.is_empty()).collect()
    }

    fn found(&self, shelf: &Shelf) -> Option<design::Said> {
        if self.query().is_empty() {
            return None;
        }
        let found: usize = self.listed(shelf).iter().map(|(_, apps)| apps.len()).sum();
        let words = match found {
            0 => NONE_MATCH.to_owned(),
            1 => "1 app matches".to_owned(),
            found => format!("{} apps match", design::grouped(found as u64)),
        };
        Some(design::Said::polite(words))
    }

    fn app(&self) -> Option<String> {
        let shelf = self.shelf.as_ref()?;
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
        match self.went(acts) {
            Some(Went::Refused(problems)) => problems,
            _ => &[],
        }
    }

    fn needs_press(&self, acts: &[Busy]) -> bool {
        matches!(self.went(acts), Some(Went::NeedsPress(_)))
    }

    fn went(&self, acts: &[Busy]) -> Option<&Went> {
        let picked = self.app();
        let is_shown = |said: &&Said| {
            let is_here = said.app.is_none() || said.app == picked;
            acts.contains(&said.act) && is_here
        };
        Some(&self.said.as_ref().filter(is_shown)?.went)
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

    fn point(&mut self, id: String, cx: &mut Context<Self>) {
        self.selected = Some(id);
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
        let to_fetch = self.shelf.as_ref().map(Shelf::to_fetch);
        let to_fetch = to_fetch.unwrap_or_default();
        match to_fetch.is_empty() {
            true => self.update_what_is_here(cx),
            false => self.fetch(to_fetch, true, cx),
        }
    }

    fn update_what_is_here(&mut self, cx: &mut Context<Self>) {
        let asked = self.shelf.as_ref().map(Shelf::outdated);
        let asked = asked.unwrap_or_default();
        let Some(first) = asked.first().cloned() else {
            return;
        };
        self.select(first, cx);
        self.check(Asked::All(asked), cx);
    }

    fn fetch(&mut self, arrivals: Vec<u64>, all: bool, cx: &mut Context<Self>) {
        let goes = arrivals.into_iter();
        let goes = goes.map(|arrival| release_contract::Op::Go { arrival });
        self.tell_release(Busy::Fetching { all }, goes.collect(), cx);
    }

    fn stop_fetching(&mut self, arrival: u64, cx: &mut Context<Self>) {
        let withdraw = release_contract::Op::Withdraw { arrival };
        self.tell_release(Busy::Stopping, vec![withdraw], cx);
    }

    fn tell_release(&mut self, busy: Busy, ops: Vec<release_contract::Op>, cx: &mut Context<Self>) {
        let bulks = self.pack().is_some_and(|pack| pack.bulks);
        let Some(channels) = self.channels() else {
            return;
        };
        let calls = ops.iter().map(|op| channels.releaser.call(op)).collect();
        let sent = releaser::send(cx.host().past(needs_press), bulks, calls);
        self.act(busy, async move { Ok(sent.await) }, cx);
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
        let checking = cx.land(work, |view, answer: Result<Checked, Error>, cx| {
            match answer {
                Ok(checked) => view.finish_the_check(app, checked, cx),
                Err(refusal) => view.stops_checking(app, design::sentence(&refusal)),
            }
            cx.notify();
        });
        self.acting = Some(checking);
        cx.notify();
    }

    fn stops_checking(&mut self, app: Option<String>, problem: String) {
        self.busy = None;
        self.said = Some(Said {
            act: Busy::Checking,
            app,
            went: Went::Refused(vec![problem]),
        });
    }

    fn finish_the_check(&mut self, app: Option<String>, checked: Checked, cx: &mut Context<Self>) {
        self.busy = None;
        self.checked = Some(checked);
        if self.drop_a_stale_check() {
            return self.stops_checking(app, CHANGED.to_owned());
        }
        self.show_what_goes(cx);
        let shown = app.as_deref().and_then(|app| self.shown(app));
        let shown = shown.and_then(|shown| shown.as_ref().ok());
        let was_shown_for_good = shown.is_some_and(|shown| shown.for_good.is_some());
        let checked = self.checked.as_ref().zip(self.shelf.as_ref());
        let goes = checked.is_some_and(|(checked, shelf)| {
            shelf.is_all_that_was_asked(checked, was_shown_for_good)
        });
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
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_again(&host, &reader, pack).await?;
            if !pack.still_judged(&checked) {
                return Ok(Went::Refused(vec![CHANGED.to_owned()]));
            }
            let Next::Send { steps, beside, .. } = pack.next(&checked) else {
                return Ok(Went::Through);
            };
            let votes_to_allow = !pack.voices.is_empty() && !steps.is_empty();
            let allows = match votes_to_allow {
                true => allows(&host, &pack, &checked, &steps).await?,
                false => Vec::new(),
            };
            let beside = beside.into_iter().map(|(_, vote)| vote);
            let opens = linked::votes(&host, &pack, &steps).await?.into_iter();
            let votes = beside.chain(opens).collect();
            let sending = Sending {
                steps,
                allows,
                votes,
            };
            Ok(send(&host, &pack, sending).await)
        };
        self.act(Busy::Updating, work, cx);
    }

    fn take_back(&mut self, cx: &mut Context<Self>) {
        let Some((app, pack)) = self.app().zip(self.pack().cloned()) else {
            return;
        };
        let (host, reader) = (cx.host(), self.reader.clone());
        let work = async move {
            let pack = read_again(&host, &reader, pack).await?;
            let sending = Sending {
                steps: pack.take_back(&reader, &app),
                ..Sending::default()
            };
            Ok(send(&host, &pack, sending).await)
        };
        self.act(Busy::TakingBack, work, cx);
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let Some((app, pack)) = self.app().zip(self.pack().cloned()) else {
            return;
        };
        let judged = match self.said.take() {
            Some(Said {
                went: Went::NeedsPress(judged),
                ..
            }) => judged,
            _ => None,
        };
        let work = undo::undo(cx.host(), self.reader.clone(), pack, app, judged);
        self.act(Busy::Undoing, work, cx);
    }

    fn allow(&mut self, cx: &mut Context<Self>) {
        let app = self.app();
        let row = app.and_then(|app| self.lacks(&app).cloned());
        let bulks = self.pack().map(|pack| pack.bulks);
        let waits = self.nodes.ready().map(|nodes| nodes.waits.clone());
        let Some(((row, bulks), waits)) = row.zip(bulks).zip(waits) else {
            return;
        };
        let host = cx.host().past(needs_press);
        let work = async move {
            let sent = hosting_view::allow(&host, &row.votes(), bulks, &waits).await;
            Ok(sent.err().into_iter().collect::<Vec<Undone>>())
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
        if self.busy.is_none() {
            self.pressed = Some((app.clone(), press.clone()));
        }
        let sent = hosting_view::send(cx.host(), app, press);
        let work = async move { Ok(sent.await?.into_iter().collect::<Vec<String>>()) };
        self.act(Busy::Hosting, work, cx);
    }

    pub(crate) fn hosting(&self, app: &str) -> Option<&Press> {
        let is_hosting = self.busy == Some(Busy::Hosting);
        let (pressed, press) = self.pressed.as_ref().filter(|_| is_hosting)?;
        (pressed == app).then_some(press)
    }

    fn sent(&self, act: Busy, app: Option<&str>) -> String {
        let shelf = self.shelf.as_ref();
        let title = shelf.zip(app).map(|(shelf, app)| shelf.title(app));
        let title = title.unwrap_or("the app");
        let what = match act {
            Busy::Checking => format!("check {title}"),
            Busy::Fetching { all: true } => "update all".to_owned(),
            Busy::Fetching { all: false } | Busy::Updating => format!("update {title}"),
            Busy::Stopping => format!("stop fetching {title}"),
            Busy::TakingBack => format!("take back {title}"),
            Busy::Undoing => format!("undo the last update of {title}"),
            Busy::Allowing => format!("allow {title} on a node"),
            Busy::Adding => format!("add {title}"),
            Busy::Hosting => format!("where {title} runs"),
        };
        format!("Sent: {what}")
    }

    fn act<W: Into<Went> + 'static>(
        &mut self,
        busy: Busy,
        work: impl Future<Output = Result<W, Error>> + 'static,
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
        let acting = cx.land(work, move |view, answer: Result<W, Error>, cx| {
            view.busy = None;
            let went = match answer {
                Ok(went) => went.into(),
                Err(refusal) => Went::Refused(vec![design::sentence(&refusal)]),
            };
            let is_done = matches!(went, Went::Through);
            if is_done {
                let sent = view.sent(busy, app.as_deref());
                view.results.say(sent);
            }
            let only_looked = matches!(busy, Busy::Checking | Busy::Fetching { .. });
            if is_done && !only_looked {
                cx.haptic(Haptic::Done);
            }
            view.said = Some(Said {
                act: busy,
                app,
                went,
            });
            cx.notify();
            view.reread_the_network(cx);
            let goes_on = is_about_all && is_done;
            if goes_on {
                view.update_what_is_here(cx);
            }
        });
        self.acting = Some(acting);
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
/// node, and the votes on what goes up by one of its own or keeps an app heard by linked networks.
#[derive(Default)]
struct Sending {
    steps: Vec<(Op, Way)>,
    allows: Vec<(String, halo_contract::Op)>,
    votes: Vec<valset_contract::Op>,
}

async fn send(host: &Host, pack: &Pack, sending: Sending) -> Went {
    let host = &host.past(needs_press);
    let Sending {
        steps,
        allows,
        votes,
    } = sending;
    let several = steps.len() + allows.len() + votes.len() > 1;
    let go_as_one = pack.bulks && several;
    if go_as_one {
        let votes = votes.iter().map(abi::encode);
        let votes = votes.map(|vote| schedule_view::step(valset_contract::PROGRAM, vote));
        let whole = (!steps.is_empty()).then(|| {
            let whole = abi::encode(&pack.whole(&steps));
            schedule_view::step(updates_contract::PROGRAM, whole)
        });
        let allowing = allows.iter().map(|(_, op)| hosting_view::motion(op));
        let beside = votes.chain(whole).collect();
        let sent =
            schedule_view::send_as_one(host, &steps, allowing.collect(), beside, &pack.waits).await;
        let undone = match sent {
            Ok(_) => return Went::Through,
            Err(undone) if undone.needs_press => return Went::NeedsPress(None),
            Err(undone) => undone,
        };
        let changed = steps.iter().filter_map(|(op, _)| pack::app_of(op));
        let allowed = allows.iter().map(|(app, _)| app.as_str());
        let apps: Vec<&str> = changed.chain(allowed).collect();
        return pack.why_undone(&apps, undone).into();
    }
    let mut undone = Vec::new();
    for (app, op) in &allows {
        let refused = hosting_view::vote(host, op, &pack.waits).await.err();
        undone.extend(refused.map(|undone| Undone {
            why: pack.why(app, &undone.why),
            ..undone
        }));
    }
    for vote in votes {
        let sent = host.ask::<Submit<valset_contract::Contract>>(vote).await;
        undone.extend(Undone::of(&sent));
    }
    for (op, way) in steps {
        undone.extend(schedule_view::send(host, op, way, &pack.waits).await.err());
    }
    undone.into()
}

export_view!(Apps);
