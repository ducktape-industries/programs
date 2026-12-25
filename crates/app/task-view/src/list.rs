//! The list of tasks: a section per status under one time axis, the tasks waiting on the reader
//! first, and every read that fills them. A task opened beside it, a pointer over a row and a block
//! each move their own part of it; the row pressed is told to the view around it.
use std::collections::HashMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};
use view::Paged;
use view::design::{Arrivals, Presses, Rows, Stand};
use view::faces::Faces;
use view::labels::Labels;
use view::prelude::*;
use view::{Div, Stateful};

use crate::age::{self, Age};
use crate::faces::People;
use crate::panes::Panes;
use crate::read::status_word;
use crate::river::{Axis, Period, axis};
use crate::sections::Folded;
use crate::ui::when;
use crate::{PAGE, Row, Word, waits};

/// What the view around the list tells it: whose network and account it reads as, how the panes
/// stand and the task opened beside it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Around {
    pub(crate) chain: Option<String>,
    pub(crate) account: Option<u64>,
    pub(crate) panes: Panes,
    pub(crate) opened: Option<u32>,
}

fn rows_id(section: &str) -> String {
    format!("tasks-{section}")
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
    pub(crate) row: Row,
    /// What a waiting task waits on, or where its answer goes.
    pub(crate) place: Option<String>,
    pub(crate) people: People,
    pub(crate) spread: bool,
    pub(crate) picked: bool,
}

/// A row on screen and the age beside its title.
#[derive(Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) shown: Rc<Shown>,
    pub(crate) age: Entity<Age>,
}

/// A listing read a page at a time and the lines drawn of it.
pub(crate) struct Listing {
    pub(crate) pages: Paged<Row, List>,
    pub(crate) lines: Vec<Line>,
    pub(crate) came: Arrivals<u32>,
}

impl Listing {
    pub(crate) fn new(pages: Paged<Row, List>) -> Self {
        Self {
            pages,
            lines: Vec::new(),
            came: Arrivals::default(),
        }
    }

    fn settle(
        &mut self,
        shows: impl Fn(&Row) -> Option<(Shown, u64)>,
        now: u64,
        cx: &mut Context<List>,
    ) {
        let held = std::mem::take(&mut self.lines).into_iter();
        let mut ages: HashMap<u32, Entity<Age>> =
            held.map(|line| (line.shown.row.id, line.age)).collect();
        for (shown, since) in self.pages.rows().iter().filter_map(shows) {
            let held = ages.remove(&shown.row.id);
            self.lines.push(Line {
                age: age::told(held, since, now, cx),
                shown: Rc::new(shown),
            });
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct List {
    pub(crate) period: Period,
    pub(crate) folded: Folded,
    pub(crate) yours_folded: bool,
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
    pub(crate) yours: Option<Listing>,
    #[serde(skip)]
    pub(crate) spread: Option<u32>,
    #[serde(skip)]
    stands: HashMap<&'static str, Stand>,
    #[serde(skip)]
    walked: Option<&'static str>,
    #[serde(skip)]
    now: Option<u64>,
    /// The time the axis is drawn up to: a block moves it only once a bar or a tick would move.
    #[serde(skip)]
    axis_to: Option<u64>,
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
        self.read_anew(cx);
    }

    pub(crate) fn read_anew(&mut self, cx: &mut Context<Self>) {
        self.labels = Labels::default();
        self.counts = Reread::default();
        self.count(cx);
        self.sections.clear();
        self.list_sections(cx);
        self.list_yours(cx);
        cx.notify();
    }

    fn settle(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.show_labels(cx);
        let now = self.now.unwrap_or_else(|| self.newest());
        let is_listing = self.is_listing();
        let mut sections = std::mem::take(&mut self.sections);
        for (_, listing) in &mut sections {
            match is_listing {
                true => listing.settle(|row| Some(self.line_of(row)), now, cx),
                false => listing.lines.clear(),
            }
        }
        self.sections = sections;
        let mut yours = self.yours.take();
        if let Some(listing) = &mut yours {
            match is_listing && !self.yours_folded {
                true => listing.settle(|row| self.line_of_yours(row), now, cx),
                false => listing.lines.clear(),
            }
        }
        self.yours = yours;
    }

    fn line_of(&self, row: &Row) -> (Shown, u64) {
        let shown = Shown {
            place: waits::on(self, row),
            people: People::of(&self.faces, row),
            spread: self.spread == Some(row.id),
            picked: self.around.opened == Some(row.id),
            row: row.clone(),
        };
        (shown, row.updated)
    }

    fn line_of_yours(&self, row: &Row) -> Option<(Shown, u64)> {
        let wait = row.wait.as_ref()?;
        let shown = Shown {
            place: Some(self.place(&wait.link)),
            people: People::default(),
            spread: false,
            picked: false,
            row: row.clone(),
        };
        Some((shown, wait.since))
    }

    fn show_labels(&mut self, cx: &mut Context<Self>) {
        let Some(chain) = self.around.chain.clone() else {
            return;
        };
        let waited = self.waited_links();
        self.labels
            .show(&chain, waited, PAGE, cx, |list: &mut List| &mut list.labels);
    }

    pub(crate) fn place(&self, link: &str) -> String {
        waits::place(link, self.around.chain.as_deref(), &self.labels)
    }

    pub(crate) fn who(&self, account: Option<u64>) -> String {
        crate::faces::who(&self.faces, account)
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = &Row> {
        (self.sections.iter()).flat_map(|(_, listing)| listing.pages.rows())
    }

    fn newest(&self) -> u64 {
        self.rows().map(|row| row.updated).max().unwrap_or(0)
    }

    pub(crate) fn axis(&self) -> Axis {
        self.axis_up_to(self.axis_to.unwrap_or_else(|| self.newest()))
    }

    fn axis_up_to(&self, now: u64) -> Axis {
        axis(self.rows().map(|row| row.opened), now, self.period)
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
        let across = cx.measure(move |size| panes.list_across(size.width));
        let across = across.filter(|_| self.is_listing());
        let drawn = self.now.replace(time);
        let lines = self.sections.iter().map(|(_, listing)| listing);
        let ages = (lines.chain(&self.yours)).flat_map(|listing| &listing.lines);
        let Some(across) = across else {
            for line in ages {
                line.age.update(cx, |age, _| age.pass_unseen(time));
            }
            self.axis_to = Some(time);
            return;
        };
        for line in ages {
            line.age.update(cx, |age, cx| age.reach(time, cx));
        }
        let axis_moves = drawn.is_none() || self.axis_moves(across, time);
        if axis_moves {
            self.axis_to = Some(time);
            cx.notify();
        }
    }

    fn axis_moves(&self, across: f32, later: u64) -> bool {
        let (was, will) = (self.axis(), self.axis_up_to(later));
        let labels = |axis: &Axis| -> Vec<String> {
            let ticks = axis.ticks(across, design::width::LABEL as f32);
            ticks.into_iter().map(|time| when(time, axis)).collect()
        };
        let a_bar_slides = self.rows().next().is_some() && was.slides(later, across);
        a_bar_slides || labels(&was) != labels(&will)
    }

    pub(crate) fn walks(
        &self,
        section: &'static str,
        named: &'static str,
        held: Vec<Presses>,
        cx: &Context<Self>,
    ) -> (Stateful<Div>, Rows) {
        let stand = self.stands.get(section).cloned().unwrap_or_default();
        let moved = cx.processor(move |list: &mut List, stand: Stand, _, cx| {
            list.stands.insert(section, stand);
            list.walked = Some(section);
            cx.notify();
        });
        design::options(rows_id(section), named, &stand, held, moved)
    }

    pub(crate) fn walked_last(&self) -> Option<String> {
        let walked = self.walked?;
        let yours = self.yours.iter().map(|listing| (waits::SECTION, listing));
        let sections = self.sections.iter();
        let sections = sections.map(|(word, listing)| (status_word(*word), listing));
        let mut drawn = yours
            .chain(sections)
            .filter(|(_, listing)| !listing.lines.is_empty());
        drawn.find(|(section, _)| *section == walked)?;
        Some(rows_id(walked))
    }

    pub(crate) fn pick(&mut self, task: u32, in_a_new_window: bool, cx: &mut Context<Self>) {
        cx.emit(Picked {
            task,
            in_a_new_window,
        });
    }

    pub(crate) fn pick_period(&mut self, period: Period, cx: &mut Context<Self>) {
        self.period = period;
        cx.notify();
    }

    pub(crate) fn spread_people(&mut self, task: u32, spread: bool, cx: &mut Context<Self>) {
        let was = self.spread;
        self.spread = match spread {
            true => Some(task),
            false => self.spread.filter(|open| *open != task),
        };
        if self.spread != was {
            cx.notify();
        }
    }
}
