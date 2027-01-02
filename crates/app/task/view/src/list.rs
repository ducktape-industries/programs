//! The list of tasks: what waits on the reader, what is under way, waiting and not started, what was
//! finished in the last day, and every read that fills them. A task opened beside it, a hand over it
//! and a block each move their own part of it; the row pressed is told to the view around it.
use std::collections::HashMap;
use std::rc::Rc;

use gallery_view::Pictures;
use serde::{Deserialize, Serialize};
use view::Paged;
use view::design::{Arrivals, Press};
use view::faces::{Faces, Worn};
use view::labels::Labels;
use view::prelude::*;
use working_view::{Kinds, SaysWaits, Waits};

use crate::find::Finding;
use crate::finished::Finished;
use crate::hands::{self, AtIt, Hands};
use crate::laid::{Laid, Line};
use crate::panes::Panes;
use crate::sections::Section;
use crate::sessions;
use crate::waits::{self, Yours};
use crate::{PAGE, Row, Word, words};

/// What the view around the list tells it: whose network and account it reads as, or that no account
/// does, how the panes stand, the task opened beside it and the link that led to no task.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Around {
    /// Whether the list is the summary another view frames, none while nothing shows it. It reads nothing
    /// before it is shown once: whoever follows a link to one task waits for no other.
    pub(crate) in_summary: Option<bool>,
    pub(crate) chain: Option<String>,
    pub(crate) account: Option<u64>,
    pub(crate) has_no_reader: bool,
    pub(crate) panes: Panes,
    pub(crate) opened: Option<u32>,
    pub(crate) nowhere: Option<String>,
    pub(crate) kinds: Kinds,
}

/// The row of this task pressed: it opens beside the list.
pub(crate) struct Picked {
    pub(crate) task: u32,
    pub(crate) title: String,
}

impl Picked {
    pub(crate) fn of(row: &Row) -> Self {
        Self {
            task: row.id,
            title: row.title.clone(),
        }
    }
}

impl EventEmitter<Picked> for List {}

/// The New task button pressed.
pub(crate) struct Began;

impl EventEmitter<Began> for List {}

/// What is said of a link that led to no task, put away.
pub(crate) struct PutAway;

impl EventEmitter<PutAway> for List {}

/// What a row says that neither a block's time nor who is at its task moves: a row that would say the
/// same is kept.
#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    pub(crate) row: Rc<Row>,
    pub(crate) says: Says,
    pub(crate) who: Option<String>,
    pub(crate) worn: Option<Worn>,
    pub(crate) picked: bool,
}

/// The words under a row's title.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Says {
    Now(String),
    Waits(String),
    Stopped(String),
}

/// A listing read a page at a time and the rows it drew last.
pub(crate) struct Listing {
    pub(crate) pages: Paged<Rc<Row>, List>,
    came: Arrivals<u32>,
}

impl Listing {
    pub(crate) fn new(pages: Paged<Rc<Row>, List>) -> Self {
        Self {
            pages,
            came: Arrivals::default(),
        }
    }

    pub(crate) fn says_how_it_stands(&self) -> bool {
        let is_read = self.pages.failed().is_none() && !self.pages.is_loading();
        !is_read || self.pages.rows().is_empty()
    }

    pub(crate) fn turns(&self, cx: &App) -> HashMap<u32, usize> {
        let listed = self.pages.rows().iter();
        let of_its_own = listed.filter(|_| !self.pages.stands_in());
        let listed = of_its_own.map(|row| row.id);
        self.came.turns_of_first(PAGE as usize, listed, cx)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct List {
    pub(crate) yours_laid: bool,
    pub(crate) unfolded: Vec<Word>,
    #[serde(skip)]
    pub(crate) folded: HashMap<Word, bool>,
    #[serde(skip)]
    pub(crate) reading_folds: Option<Task<()>>,
    #[serde(skip)]
    pub(crate) around: Around,
    #[serde(skip)]
    pub(crate) faces: Faces,
    #[serde(skip)]
    pub(crate) labels: Labels,
    #[serde(skip)]
    active: HashMap<(u32, u64), Reread<Vec<agents_trait::Work>>>,
    #[serde(skip)]
    waits: Waits,
    #[serde(skip)]
    pub(crate) counts: Reread<Vec<(Word, u64)>>,
    #[serde(skip)]
    pub(crate) sections: Vec<(Word, Listing)>,
    #[serde(skip)]
    pub(crate) yours: Yours,
    #[serde(skip)]
    pub(crate) finished: Finished,
    #[serde(skip)]
    pub(crate) finding: Option<Finding>,
    #[serde(skip)]
    pub(crate) laid: Laid,
    #[serde(skip)]
    pub(crate) live: crate::live::Live,
    #[serde(skip)]
    pub(crate) now: Option<u64>,
    #[serde(skip)]
    pub(crate) seen: Option<Entity<Pictures>>,
    #[serde(skip)]
    pub(crate) app_reads_colours: bool,
    #[serde(skip)]
    hands: Option<Entity<Hands>>,
    #[serde(skip)]
    made: Option<Made>,
}

#[derive(Clone, Copy)]
pub(crate) struct Made {
    pub(crate) task: u32,
    pub(crate) brings_the_keys: bool,
}

impl SaysWaits for List {
    fn waits(&mut self) -> &mut Waits {
        &mut self.waits
    }
}

impl List {
    pub(crate) fn start(&mut self, hands: Entity<Hands>, cx: &mut Context<Self>) {
        cx.observe(&hands, |list, _, cx| list.follow_live(cx))
            .detach();
        self.hands = Some(hands);
        cx.observe_self(Self::settle).detach();
        self.learn_whether_the_app_reads_colours(cx);
    }

    pub(crate) fn stand(&mut self, mut around: Around, faces: &Faces, cx: &mut Context<Self>) {
        // what it read goes on while a task stands in its place, so that Back finds it there
        around.in_summary = around.in_summary.or(self.around.in_summary);
        if self.around == around && self.faces.same_as(faces) {
            return;
        }
        self.faces = faces.clone();
        let before = std::mem::replace(&mut self.around, around);
        self.made = (self.made).filter(|made| self.around.opened == Some(made.task));
        if before.in_summary != self.around.in_summary {
            return self.read_anew(cx);
        }
        if before.account != self.around.account && self.around.in_summary == Some(false) {
            self.list_yours(cx);
        }
        cx.notify();
    }

    /// The tasks waiting on their answer are asked for as the view around says who they are.
    pub(crate) fn read_for_another(&mut self, cx: &mut Context<Self>) {
        self.around.account = None;
        self.unfolded.clear();
        self.finding = None;
        self.leave_pictures(cx);
        self.read_anew(cx);
    }

    pub(crate) fn read_anew(&mut self, cx: &mut Context<Self>) {
        self.labels = Labels::default();
        self.active.clear();
        self.waits = Waits::default();
        self.counts = Reread::default();
        self.sections.clear();
        self.finished = Finished::default();
        self.live = crate::live::Live::default();
        self.yours = Yours::default();
        if let Some(in_summary) = self.around.in_summary {
            self.count(cx);
            self.follow_live(cx);
            if !in_summary {
                self.list_yours(cx);
                self.list_sections(cx);
                self.reach_the_day(cx);
            }
        }
        cx.notify();
    }

    fn settle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_labels(cx);
        if self.around.in_summary == Some(false) {
            self.follow_active(cx);
            self.settle_yours(cx);
            self.settle_the_day(cx);
        }
        self.lay();
        self.stand_on_the_made(window);
    }

    pub(crate) fn goes_on_from(&mut self, made: Made, cx: &mut Context<Self>) {
        self.made = Some(made);
        cx.notify();
    }

    fn stand_on_the_made(&mut self, window: &mut Window) {
        let Some(made) = self.made else {
            return;
        };
        let Some(place) = self.place_of(made.task) else {
            return;
        };
        self.made = None;
        self.laid.stand_on(place, false);
        if made.brings_the_keys {
            window.focus(crate::ui::LIST);
        }
    }

    pub(crate) fn shown(&self, section: Section, row: &Rc<Row>) -> Shown {
        let what_came_of_it = section == Section::Finished;
        Shown {
            says: match what_came_of_it {
                true => self.says_now(row),
                false => waits::says(self, row),
            },
            who: row.owner.map(|owner| self.who(Some(owner))),
            worn: row.owner.map(|owner| hands::worn(&self.faces, owner)),
            picked: self.around.opened == Some(row.id),
            row: row.clone(),
        }
    }

    pub(crate) fn hands(&self) -> &Entity<Hands> {
        self.hands.as_ref().expect("held since the list started")
    }

    /// Who is at a task, and what each does there.
    pub(crate) fn at_it(&self, task: u32) -> Vec<AtIt> {
        self.hands().tells(move |hands| hands.at(task).to_vec())
    }

    fn show_labels(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.around.chain.clone() else {
            return;
        };
        let waited = self.waited_links();
        self.labels
            .show(&chain, waited, PAGE, cx, |list: &mut List| &mut list.labels);
    }

    fn follow_active(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.around.chain.clone() else {
            return;
        };
        let active = self.listed().filter(|row| row.status == Word::Active);
        let owners: std::collections::HashSet<_> = active
            .filter_map(|row| {
                let owner = row.owner?;
                crate::whom::is_agent(self.faces.names(), owner).then_some((row.id, owner))
            })
            .collect();
        self.active.retain(|key, _| owners.contains(key));
        for key in owners {
            if !self.active.contains_key(&key) {
                self.follow_one(key, chain.clone(), cx);
            }
        }
        let rows = self
            .active
            .values()
            .filter_map(|read| read.ready())
            .flatten();
        let owners = working_view::session_owners(rows);
        working_view::follow_owners(self, &chain, owners, cx);
    }

    fn follow_one(&mut self, key: (u32, u64), chain: String, cx: &mut Context<Self>) {
        let again = chain.clone();
        cx.reread(
            self,
            move |list| list.active.entry(key).or_default(),
            move |_, reading| sessions::first_sessions(reading.host(), chain, key.0),
            move |list, cx| list.follow_one(key, again, cx),
        );
    }

    /// Said only where nothing will wake the owner: while something will, the row keeps its NOW.
    pub(crate) fn stopped(&self, row: &Row) -> Option<Says> {
        let id = row.id;
        let read = self.active.get(&(id, row.owner?))?;
        let idle = self.waits.idle(row.owner?, read.ready()?)?;
        let working = self.hands().tells(move |hands| !hands.at(id).is_empty());
        let unknown = working || read.refused().is_some();
        let unheld = idle.hold().is_none();
        (unheld && !unknown).then(|| Says::Stopped(say!(stopped).to_owned()))
    }

    fn listed(&self) -> impl Iterator<Item = &Row> {
        let found = self
            .finding
            .iter()
            .filter_map(|finding| finding.found.as_ref());
        let found = found.flat_map(|found| found.pages.rows()).map(Rc::as_ref);
        self.rows().chain(self.yours.rows()).chain(found)
    }

    fn waited_links(&self) -> Vec<String> {
        let waits = self.listed().filter_map(|row| row.wait.as_ref());
        waits.map(|wait| wait.link.clone()).collect()
    }

    pub(crate) fn who(&self, account: Option<u64>) -> String {
        words::who(&self.faces, account)
    }

    pub(crate) fn says_now(&self, row: &Row) -> Says {
        Says::Now(words::on_one_line(&self.faces, &row.now))
    }

    fn rows(&self) -> impl Iterator<Item = &Row> {
        let rows = (self.sections.iter()).flat_map(|(_, listing)| listing.pages.rows());
        rows.map(Rc::as_ref)
    }

    pub(crate) fn total(&self) -> Option<u64> {
        let counts = self.counts.ready()?;
        Some(counts.iter().map(|(_, count)| count).sum())
    }

    pub(crate) fn is_listing(&self) -> bool {
        self.counts.failed().is_none() && self.total() != Some(0)
    }

    pub(crate) fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        self.now = Some(time);
        if self.around.in_summary == Some(false) {
            self.reach_the_day(cx);
        }
    }

    pub(crate) fn walk_to(&mut self, place: usize, cx: &mut Context<Self>) {
        self.made = None;
        self.laid.walk_to(place, self.is_summary());
        cx.notify();
    }

    pub(crate) fn press(&mut self, press: &Press, cx: &mut Context<Self>) {
        let is_by_keys = matches!(press.click, ClickEvent::Keyboard(_));
        self.made = None;
        self.laid.stand_on(press.index, is_by_keys);
        match self.laid.item(press.index) {
            Some(Line::Head { word, .. }) => self.toggle(*word, cx),
            Some(Line::Task { row, .. }) => cx.emit(Picked::of(row)),
            _ => return,
        }
        cx.notify();
    }
}
