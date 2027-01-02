//! Software: what this network runs, from the node itself to each app, beside the newest version of
//! each, and the vote that brings what is new. Anyone sees it and starts a vote; only the validators'
//! approval changes anything (README).

#[macro_use(as_is, say)]
extern crate view as _;

use std::collections::BTreeSet;

use computers_view::Row;
use program::schema::judge::Reason;
use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::Task;
use view::host;
use view::methods::{ChainHeads, Head, HostRoute, HostSession, HostVisible, Session};
use view::prelude::*;

mod acts;
pub mod adding;
mod alone;
mod asking;
pub mod channel;
mod core;
mod file;
mod keeper;
mod linked;
mod names;
pub mod nodes;
mod old_page;
mod own;
pub mod pack;
mod picked;
mod place;
mod puts;
mod senders;
mod shelf;
mod tried;
mod ui;
mod undo;
mod web_app;

#[cfg(test)]
mod tests;

use crate::core::Core;
use crate::core::goes::Command;
use acts::{Bringing, Busy, Said, Went};
use channel::Sent;
use nodes::Nodes;
use own::Chosen;
use pack::{Checked, Pack};
use picked::{OnAComputer, Picked, Shown};
use place::{Group, Place};
use releaser::Checksums;
use senders::Senders;
use shelf::{Catalog, Offering, Parts, Plan, Roster, Shelf};

const CHANGED: Words = crate::sentences::what_this_network_runs_or;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Filter {
    #[default]
    All,
    Running,
    ToAdd,
}

fn is_out<T>(read: &Loadable<T>) -> bool {
    matches!(read, Loadable::Loading(_) | Loadable::Reloading(..))
}

/// Whether a part the shelf was laid out without is being read again, or has been and the shelf is
/// yet to be laid out with it.
fn is_on_its_way<T>(read: &Loadable<T>) -> bool {
    read.failed().is_none()
}

#[derive(Default, Serialize, Deserialize)]
pub struct Software {
    shelf: Option<Shelf>,
    #[serde(skip)]
    app_guide: Reread<String>,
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
    #[serde(skip)]
    core: Reread<Core>,
    #[serde(skip)]
    coming: Reread<Vec<release_contract::Coming>>,
    selected: Option<Place>,
    filter: Filter,
    opened: bool,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    code_is_open: bool,
    #[serde(skip)]
    given: TextField,
    #[serde(skip)]
    search: TextField,
    #[serde(skip)]
    nodes: Reread<Nodes>,
    #[serde(skip)]
    picked: Reread<Picked>,
    #[serde(skip)]
    was_out_of_sight: bool,
    /// The newest block heard of, 0 before the first.
    #[serde(skip)]
    height: u64,
    /// The head at which everything was last read anew, since a block that something waited for had passed.
    #[serde(skip)]
    read_anew_at: u64,
    #[serde(skip)]
    whose: view::Whose,
    #[serde(skip)]
    reader: Reader,
    /// What the page's links are minted on, kept so that they are drawn from the first.
    #[serde(default)]
    chain: String,
    #[serde(skip)]
    answers: design::Answers,
    #[serde(skip)]
    checked: Option<Checked>,
    /// The file the reader chose, until its code runs or they leave it.
    #[serde(skip)]
    chosen: Option<Chosen>,
    #[serde(skip)]
    picking: Option<file::Picking>,
    /// What of everything new the reader leaves out of the one vote.
    #[serde(skip)]
    left_out: BTreeSet<Place>,
    #[serde(skip)]
    says: TextField,
    #[serde(skip)]
    busy: Option<Busy>,
    #[serde(skip)]
    is_putting: bool,
    #[serde(skip)]
    bringing: Option<Bringing>,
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

impl View for Software {
    const NAME: &'static str = crate::sentences::software.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/package.svg";
    const TINT: Tint = Tint::Green;
    const GROUP: &'static str = crate::sentences::monitor.english();
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Program,
        Capability::Op,
        Capability::Host,
        Capability::Blob,
        Capability::Link,
        Capability::Clipboard,
        Capability::File,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(320.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.reread_app_guide(cx);
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.session_changed(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.head_moved(&head, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        cx.follow::<HostVisible>((), |view, visible, cx| match visible {
            Ok(is_in_sight) => view.sight_changed(is_in_sight, cx),
            Err(refusal) => cx.log_refused("whether the page is in sight", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(app) if !app.is_empty() => {
                view.visits.routed();
                view.select(Place::App(app), cx);
            }
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        self.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |view| &mut view.visits,
            |view, address, cx| {
                view.visits.returned();
                match Place::at(std::str::from_utf8(&address).unwrap_or_default()) {
                    Some(place) => view.select(place, cx),
                    None => view.go_to_the_shelf(cx),
                }
            },
        );
        // a page kept as it stood may show a file chosen then, which is not kept
        if let Some(shelf) = &mut self.shelf {
            shelf.pack.chooses(None);
        }
        self.read_again(cx);
    }
}

impl Software {
    fn reread_app_guide(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.app_guide,
            |_, reading| own::guide(reading.host()),
            Self::reread_app_guide,
        );
    }

    fn read_again(&mut self, cx: &mut Context<Self>) {
        self.reread_catalog(cx);
        self.reread_the_network(cx);
    }

    fn reread_the_network(&mut self, cx: &mut Context<Self>) {
        self.reread_roster(cx);
        self.reread_sent(cx);
        self.reread_nodes(cx);
        self.reread_core(cx);
    }

    fn read_core_anew(&mut self, cx: &mut Context<Self>) {
        self.core.try_anew();
        self.reread_core(cx);
    }

    /// What the node offers follows its release channel, and no block says that it moved.
    fn sight_changed(&mut self, is_in_sight: bool, cx: &mut Context<Self>) {
        let is_back = is_in_sight && self.was_out_of_sight;
        self.was_out_of_sight = !is_in_sight;
        if is_back {
            self.reread_catalog(cx);
            self.reread_core(cx);
        }
    }

    fn reread_core(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.core,
            |view, reading| core::read(reading.host(), view.reader.clone()),
            Self::reread_core,
        );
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
            |_, reading| shelf::roster(reading.host(), None),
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
        self.reread_coming(cx);
    }

    fn reread_coming(&mut self, cx: &mut Context<Self>) {
        let Some(releaser) = self.roster.ready().and_then(Roster::releaser) else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.coming,
            |_, reading| channel::coming(reading.host(), releaser),
            Self::reread_coming,
        );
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
        let is_sent_read = self.sent.ready().is_some() || sent.is_none();
        Some(Parts {
            catalog: self.catalog.ready().cloned().unwrap_or_default(),
            roster: roster.clone(),
            sent,
            is_read: self.catalog.ready().is_some() && is_sent_read,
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
        let is_out = [
            is_out(&self.plan),
            is_out(&self.senders),
            is_out(&self.nodes),
        ];
        if is_out.contains(&true) {
            return None;
        }
        let offering = match (self.catalog.failed(), parts.catalog.apps.is_empty()) {
            (Some(refusal), _) if host::stands(refusal) => Offering::Untold,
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
        let nodes = self.nodes.ready().cloned().unwrap_or_default();
        Some(Shelf {
            pack: plan.pack,
            channels: plan.channels,
            senders: self.senders.ready().cloned().flatten(),
            offering,
            sent_unread,
            senders_unread: self.senders.failed().cloned(),
            not_allowed: nodes.not_allowed(),
            on_no_node: nodes.on_no_node,
        })
    }

    fn lay_out(&mut self, cx: &mut Context<Self>) {
        let Some(mut shelf) = self.laid_out() else {
            return;
        };
        let runs = &shelf.pack.runs;
        let has_come = |chosen: &Chosen| {
            let runs = runs.get(&chosen.app);
            runs.is_some_and(|runs| runs.code == chosen.code)
        };
        if self.chosen.as_ref().is_some_and(has_come) {
            self.chosen = None;
        }
        shelf.pack.chooses(self.chosen.clone());
        let is_another = self.shelf.as_ref() != Some(&shelf);
        if is_another {
            let has_gone = self.has_gone_from(&shelf);
            self.shelf = Some(shelf);
            self.drop_a_stale_check();
            if has_gone {
                self.go_to_the_shelf(cx);
            }
            cx.notify();
        }
        self.read_picked(cx);
    }

    /// Whether the app on the pane was taken off the network, or its coming taken back: nothing is left to
    /// show of it. A link that names an app nobody has says so instead.
    fn has_gone_from(&self, shelf: &Shelf) -> bool {
        let app = self.selected.as_ref().and_then(Place::app);
        let was_listed = |app: &&str| {
            let before = self.shelf.as_ref();
            before.is_some_and(|before| before.rows().contains(app))
        };
        let app = app.filter(was_listed).filter(|_| shelf.lists_all());
        app.is_some_and(|app| !shelf.rows().contains(&app))
    }

    fn reread_nodes(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.nodes,
            |_, reading| nodes::read(reading.host()),
            Self::reread_nodes,
            Self::lay_out,
        );
    }

    fn read_picked(&mut self, cx: &mut Context<Self>) {
        let Some((app, shelf)) = self.app().zip(self.shelf.clone()) else {
            return;
        };
        cx.reread(
            self,
            |view| &mut view.picked,
            |view, reading| picked::read(reading.host(), view.reader.clone(), shelf, app),
            Self::read_picked,
        );
    }

    fn reread_picked(&mut self, cx: &mut Context<Self>) {
        self.picked.try_anew();
        self.read_picked(cx);
    }

    fn by_command(&self) -> Option<Command> {
        self.core.ready()?.by_command(self.height)
    }

    fn head_moved(&mut self, head: &Head, cx: &mut Context<Self>) {
        let said = self.by_command();
        self.height = head.height;
        if self.by_command() != said {
            cx.notify();
        }
        let to_come = self.pack().into_iter().flat_map(Pack::blocks_to_come);
        let begins = self.core.ready().and_then(|core| core.standing.begins);
        let to_come: Vec<u64> = to_come.chain(begins).collect();
        // once for each block: the reads this starts take longer than a block on a node that is far away, and the
        // heads meanwhile would begin them again before the plan is made of them
        let passed = self.read_anew_at + 1..=head.height;
        let has_passed = to_come.iter().any(|at| passed.contains(at));
        if has_passed {
            self.read_anew_at = head.height;
            self.roster.ask_anew();
            self.sent.ask_anew();
            self.plan.ask_anew();
            self.senders.ask_anew();
            self.core.ask_anew();
            self.reread_the_network(cx);
            return;
        }
        let clock = self.plan.ready_mut().map(|plan| &mut plan.pack.clock);
        let corrects = clock.is_some_and(|clock| clock.heard(head.height, head.time, to_come));
        if corrects {
            self.lay_out(cx);
        }
    }

    fn session_changed(&mut self, session: Session, cx: &mut Context<Self>) {
        let somebody_else = self.whose.changes(&session);
        if somebody_else {
            *self = Self {
                selected: self.selected.take(),
                filter: self.filter,
                opened: self.opened,
                visits: std::mem::take(&mut self.visits),
                code_is_open: self.code_is_open,
                search: std::mem::take(&mut self.search),
                catalog: std::mem::take(&mut self.catalog),
                roster: std::mem::take(&mut self.roster),
                was_out_of_sight: self.was_out_of_sight,
                height: self.height,
                whose: std::mem::take(&mut self.whose),
                ..Self::default()
            };
            cx.notify();
        }
        let reader = Reader::of(&session);
        let moves = self.chain != session.chain_id;
        let changes_reader = moves || reader != self.reader;
        if changes_reader {
            self.leave_picker();
        }
        if moves {
            self.chain = session.chain_id;
            cx.notify();
        }
        if somebody_else || reader != self.reader {
            self.reader = reader;
            self.checked = None;
            self.read_again(cx);
        }
    }

    fn pack(&self) -> Option<&Pack> {
        Some(&self.shelf.as_ref()?.pack)
    }

    fn unvoted(&self, app: &str) -> Option<&Row> {
        self.nodes.ready()?.unvoted.get(app)
    }

    fn checked_for(&self, place: &Place) -> Option<&Checked> {
        let checked = self.checked.as_ref();
        checked.filter(|checked| checked.asked.place() == *place)
    }

    /// Why the app's new code does not fit, whichever press had it judged.
    fn unfit(&self, app: &str) -> Option<&[Reason]> {
        let unfit = self.checked.as_ref()?.unfit.get(app)?;
        Some(unfit)
    }

    fn needs_rules(&self, app: &str) -> bool {
        let checked = self.checked.as_ref();
        checked.is_some_and(|checked| checked.needs_rules.contains(app))
    }

    fn query(&self) -> String {
        self.search.text().trim().to_lowercase()
    }

    fn listed(&self, shelf: &Shelf) -> Vec<(Group, Vec<Place>)> {
        let query = self.query();
        let filter = match shelf.offers_apps() {
            true => self.filter,
            false => Filter::All,
        };
        let is_listed = |place: &Place| {
            if !query.is_empty() {
                let words = ui::searched(shelf, place);
                return words.to_lowercase().contains(&query);
            }
            let runs = place.app().is_none_or(|app| shelf.runs(app));
            match filter {
                Filter::All => true,
                Filter::Running => runs,
                Filter::ToAdd => !runs,
            }
        };
        let groups = shelf.grouped().into_iter();
        let groups = groups.map(|(group, places)| {
            let places: Vec<Place> = places.into_iter().filter(is_listed).collect();
            (group, places)
        });
        groups.filter(|(_, places)| !places.is_empty()).collect()
    }

    fn found(&self, shelf: &Shelf) -> Option<design::Said> {
        if self.query().is_empty() {
            return None;
        }
        let found: usize = self.listed(shelf).iter().map(|(_, apps)| apps.len()).sum();
        let words = match found {
            0 => say!(nothing_here_matches).to_owned(),
            1 => say!(n1_row_matches).to_owned(),
            found => say!(found_rows_match, found),
        };
        Some(design::Said::polite(words))
    }

    fn place(&self) -> Place {
        let is_listed = |place: &&Place| match (place, &self.shelf) {
            (Place::App(app), Some(shelf)) => shelf.rows().contains(&app.as_str()),
            (Place::App(_), None) => false,
            (Place::Own, shelf) => shelf.as_ref().is_some_and(|shelf| shelf.lists_all()),
            (Place::Core | Place::Halo | Place::All, _) => true,
        };
        let selected = self.selected.as_ref().filter(is_listed);
        selected.cloned().unwrap_or(Place::Core)
    }

    /// Whether what was opened stands on a page of its own where one page fits: an app that is not
    /// listed has none.
    fn is_on_its_page(&self) -> bool {
        self.opened && self.selected.as_ref() == Some(&self.place())
    }

    /// The app a link named that this network neither runs nor offers, once all that would list it is
    /// read: a part that could not be read may offer it, and a shelf kept from before lacks what came since.
    fn unlisted(&self) -> Option<&str> {
        self.shelf.as_ref().filter(|shelf| shelf.lists_all())?;
        self.plan.ready().filter(|_| !self.senders.is_loading())?;
        let app = self.selected.as_ref().filter(|_| self.opened)?.app()?;
        (self.place().app() != Some(app)).then_some(app)
    }

    fn app(&self) -> Option<String> {
        self.shelf.as_ref()?;
        self.place().app().map(str::to_owned)
    }

    fn shown(&self, app: &str) -> Option<&Result<Shown, String>> {
        let picked = self.picked.ready()?;
        (picked.app == app).then_some(&picked.read)
    }

    /// Whether an answer about the app is still to come, another app's standing there meanwhile.
    fn is_reading(&self, app: &str) -> bool {
        self.shown(app).is_none() && is_out(&self.picked)
    }

    fn on_a_computer(&self, app: &str) -> Option<&OnAComputer> {
        self.shown(app)?.as_ref().ok()?.on_a_computer.as_ref()
    }

    fn checksums(&self, app: &str) -> Option<&Checksums> {
        self.shown(app)?.as_ref().ok()?.checksums.as_ref()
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

    /// The core as a part of the one vote for everything new: there while the network could take it up
    /// and the reader left it in.
    fn core_goes(&self) -> Option<&Core> {
        let core = self.core.ready()?;
        let is_left_out = self.left_out.contains(&Place::Core);
        let goes = !is_left_out && core.update().is_some();
        goes.then_some(core)
    }

    /// Beside the shelf a picked row only turns the pane; on a page of its own it is a visit.
    fn select(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&place) {
            self.leave_picker();
        }
        let is_beside = !design::one_page(design::widths::SIDE, cx);
        if is_beside {
            self.visits.replaces();
        }
        self.opened = true;
        self.code_is_open = false;
        self.given = TextField::default();
        self.selected = Some(place);
        self.read_picked(cx);
        self.name_the_page(cx);
        cx.notify();
    }

    /// Shows `place` instead of the page the reader is at, which Back then passes over.
    fn turns_to(&mut self, place: Place, cx: &mut Context<Self>) {
        self.visits.replaces();
        self.select(place, cx);
    }

    fn name_the_page(&mut self, cx: &mut Context<Self>) {
        self.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        let opened = self.selected.as_ref().filter(|_| self.opened);
        let address = opened.map(Place::address).unwrap_or_default();
        view::Stands::page(usize::from(self.opened), address.as_bytes())
    }

    fn point(&mut self, place: Place, cx: &mut Context<Self>) {
        if self.selected.as_ref() != Some(&place) {
            self.leave_picker();
        }
        self.selected = Some(place);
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
        self.leave_picker();
        self.visits.replaces();
        self.opened = false;
        self.name_the_page(cx);
        cx.notify();
    }

    fn go_to_the_shelf(&mut self, cx: &mut Context<Self>) {
        self.selected = None;
        self.back(cx);
    }

    fn step_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.visits.pops(1) {
            true => {
                self.back(cx);
                ui::gives_the_shelf_the_keys(window);
            }
            false => self.visits.back(cx),
        }
    }

    /// From a page a link or a return landed on to the shelf.
    fn step_under(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.visits.steps_under();
        self.back(cx);
        ui::gives_the_shelf_the_keys(window);
    }
}

export_view!(Software);

view::sentences!();
