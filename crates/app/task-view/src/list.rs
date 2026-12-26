//! The list of tasks: what waits on the reader, what is under way, waiting and not started, what was
//! finished in the last day, and every read that fills them. A task opened beside it, a hand over it
//! and a block each move their own part of it; the row pressed is told to the view around it.
use std::collections::HashMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::Paged;
use view::design::{Arrivals, Press};
use view::faces::{Faces, Wearer};
use view::labels::Labels;
use view::prelude::*;

use crate::find::Finding;
use crate::finished::Finished;
use crate::hands::{self, AtIt, Hands};
use crate::laid::Laid;
use crate::panes::Panes;
use crate::sections::Section;
use crate::waits::{self, Yours};
use crate::{PAGE, Row, Word, words};

/// What the view around the list tells it: whose network and account it reads as, how the panes
/// stand, the task opened beside it and who is at which task.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Around {
    pub(crate) chain: Option<String>,
    pub(crate) account: Option<u64>,
    pub(crate) panes: Panes,
    pub(crate) opened: Option<u32>,
    pub(crate) hands: Hands,
}

/// A row pressed: its task opens beside the list, or in a window of its own.
pub(crate) struct Picked {
    pub(crate) task: u32,
    pub(crate) in_a_new_window: bool,
}

impl EventEmitter<Picked> for List {}

/// The New task button pressed.
pub(crate) struct Began;

impl EventEmitter<Began> for List {}

/// What a row says that no block's time moves: a row that would say the same is kept.
#[derive(Clone, PartialEq)]
pub(crate) struct Shown {
    pub(crate) row: Rc<Row>,
    pub(crate) says: Says,
    pub(crate) who: Option<String>,
    pub(crate) wears: Option<Wearer>,
    pub(crate) hands: Vec<AtIt>,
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
    pub(crate) around: Around,
    #[serde(skip)]
    pub(crate) faces: Faces,
    #[serde(skip)]
    pub(crate) labels: Labels,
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
    pub(crate) now: Option<u64>,
    #[serde(skip)]
    pictures: Option<Subscription>,
}

impl List {
    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        cx.observe_self(Self::settle).detach();
        self.count(cx);
        self.list_sections(cx);
    }

    pub(crate) fn stand(&mut self, around: Around, faces: &Faces, cx: &mut Context<Self>) {
        if self.around == around && self.faces.same_as(faces) {
            return;
        }
        self.faces = faces.clone();
        if self.pictures.is_none() {
            let portraits = self.faces.portraits().cloned();
            self.pictures =
                portraits.map(|portraits| cx.observe(&portraits, |_, _, cx| cx.notify()));
        }
        let before = std::mem::replace(&mut self.around, around);
        if before.account != self.around.account {
            self.list_yours(cx);
        }
        cx.notify();
    }

    /// The tasks waiting on their answer are asked for as the view around says who they are.
    pub(crate) fn read_for_another(&mut self, cx: &mut Context<Self>) {
        self.around.account = None;
        self.finding = None;
        self.read_anew(cx);
    }

    pub(crate) fn read_anew(&mut self, cx: &mut Context<Self>) {
        self.labels = Labels::default();
        self.counts = Reread::default();
        self.count(cx);
        self.sections.clear();
        self.list_sections(cx);
        self.list_yours(cx);
        self.finished = Finished::default();
        self.reach_the_day(cx);
        cx.notify();
    }

    fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.show_labels(cx);
        self.settle_yours(self.now.unwrap_or_else(|| self.newest()), cx);
        self.settle_the_day(cx);
        self.lay(cx);
    }

    pub(crate) fn shown(&self, section: Section, row: &Rc<Row>) -> Shown {
        let hands = self.around.hands.at(row.id).to_vec();
        let what_came_of_it = section == Section::Finished;
        Shown {
            says: match what_came_of_it {
                true => Says::Now(row.now.clone()),
                false => waits::says(self, row),
            },
            who: row.owner.map(|owner| self.who(Some(owner))),
            wears: row.owner.map(|owner| {
                let look = hands::look(row.status, &hands);
                hands::worn(&self.faces, owner, look)
            }),
            picked: self.around.opened == Some(row.id),
            row: row.clone(),
            hands,
        }
    }

    fn show_labels(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.around.chain.clone() else {
            return;
        };
        let waited = self.waited_links();
        self.labels
            .show(&chain, waited, PAGE, cx, |list: &mut List| &mut list.labels);
    }

    fn waited_links(&self) -> Vec<String> {
        let found = self
            .finding
            .iter()
            .filter_map(|finding| finding.found.as_ref());
        let found = found.flat_map(|found| found.pages.rows()).map(Rc::as_ref);
        let listed = self.rows().chain(self.yours.rows()).chain(found);
        let waits = listed.filter_map(|row| row.wait.as_ref());
        waits.map(|wait| wait.link.clone()).collect()
    }

    pub(crate) fn who(&self, account: Option<u64>) -> String {
        words::who(&self.faces, account)
    }

    fn rows(&self) -> impl Iterator<Item = &Row> {
        let rows = (self.sections.iter()).flat_map(|(_, listing)| listing.pages.rows());
        rows.map(Rc::as_ref)
    }

    pub(crate) fn newest(&self) -> u64 {
        self.rows().map(|row| row.updated).max().unwrap_or(0)
    }

    pub(crate) fn total(&self) -> Option<u64> {
        let counts = self.counts.ready()?;
        Some(counts.iter().map(|(_, count)| count).sum())
    }

    pub(crate) fn is_listing(&self) -> bool {
        self.counts.failed().is_none() && self.total() != Some(0)
    }

    pub(crate) fn ticked(&mut self, time: u64, cx: &mut Context<Self>) {
        let panes = self.around.panes;
        let is_drawn = cx.measure(move |size| panes.list_across(size.width).is_some());
        self.now = Some(time);
        let yours = self.yours.ages.iter().map(|(_, age)| age);
        for age in self.laid.ages().chain(yours) {
            age.update(cx, |age, cx| match is_drawn {
                true => age.reach(time, cx),
                false => age.pass_unseen(time),
            });
        }
        self.reach_the_day(cx);
    }

    pub(crate) fn walk_to(&mut self, place: usize, cx: &mut Context<Self>) {
        self.laid.walk_to(place);
        cx.notify();
    }

    pub(crate) fn press(&mut self, press: &Press, window: &mut Window, cx: &mut Context<Self>) {
        let is_by_keys = matches!(press.click, ClickEvent::Keyboard(_));
        self.laid.stand_on(press.index, is_by_keys);
        cx.notify();
        if let Some(task) = self.laid.task(press.index).map(|row| row.id) {
            let in_a_new_window = window.secondary_held(press.click.modifiers());
            self.pick(task, in_a_new_window, cx);
        }
    }

    pub(crate) fn pick(&mut self, task: u32, in_a_new_window: bool, cx: &mut Context<Self>) {
        cx.emit(Picked {
            task,
            in_a_new_window,
        });
    }
}
