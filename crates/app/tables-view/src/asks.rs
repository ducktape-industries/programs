//! What a reader asks of a table's rows: which of them, in which order, under which heads, with which
//! columns and how they are drawn. It begins as the saved view that is open says, and is the reader's
//! own until it is saved.
use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSerialize};
use serde::{Deserialize, Serialize};
use tables_contract::pick::Names;
use tables_contract::{Column, Drawn, Every, Filter, Group, Pick, Sort, Table};
use view::TextField;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Asks {
    /// The saved view it began as.
    pub(crate) view: Option<u64>,
    /// Columns are named by `#` and their number, so that a new name changes nothing here.
    /// It and `saved` are kept under names of their own: under those of the fields older code kept them
    /// without how the rows are drawn.
    #[serde(with = "view::borsh_bytes", rename = "way")]
    pub(crate) now: Way,
    pub(crate) search: TextField,
    /// The heads that are closed, by what they say.
    pub(crate) folded: BTreeSet<String>,
    #[serde(with = "view::borsh_bytes", rename = "saved_way")]
    saved: Option<Way>,
}

/// How the rows are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub(crate) enum Drawing {
    #[default]
    Rows,
    /// As cards, in a column for each head.
    Board,
    /// On the days of a month, each where this column of dates says.
    Calendar(u32),
    /// Not one by one, but as the screen says that this change of the table wrote.
    Screen(u64),
}

/// What a saved view keeps.
#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize)]
pub(crate) struct Way {
    pub(crate) pick: Pick,
    pub(crate) group: Option<Group>,
    /// All of them where it names none.
    pub(crate) columns: Vec<u32>,
    pub(crate) drawn: Drawing,
}

pub(crate) fn hash(column: u32) -> String {
    format!("#{column}")
}

pub(crate) fn number_of(column: &str) -> Option<u32> {
    tables_contract::sheet::numbered(column)
}

impl Way {
    fn saved(table: &Table, view: Option<u64>) -> Way {
        let names = Names {
            columns: &table.columns,
            gone: &table.gone,
        };
        let view = view.and_then(|view| table.views.iter().find(|one| one.view == view));
        let Some(view) = view else {
            return Way::default();
        };
        let number = |named: &String| names.find(named).ok().map(|column| column.column);
        let group = view.group.as_ref().and_then(|group| {
            Some(Group {
                column: hash(number(&group.column)?),
                every: group.every,
            })
        });
        let pick = names.pick_numbered(&view.pick).unwrap_or_default();
        let drawn = match view.drawn.read() {
            Some(Drawn::Board) if group.is_some() => Drawing::Board,
            Some(Drawn::Calendar { by }) => number(&by).map_or(Drawing::Rows, Drawing::Calendar),
            Some(Drawn::Screen { written }) => Drawing::Screen(written),
            _ => Drawing::Rows,
        };
        Way {
            pick: tidy(pick),
            group,
            columns: view.columns.iter().filter_map(number).collect(),
            drawn,
        }
    }

    /// As a saved view keeps it.
    pub(crate) fn drawn(&self) -> Drawn {
        match self.drawn {
            Drawing::Rows => Drawn::Rows,
            Drawing::Board => Drawn::Board,
            Drawing::Calendar(by) => Drawn::Calendar { by: hash(by) },
            Drawing::Screen(written) => Drawn::Screen { written },
        }
    }

    /// What the rows are put together by as they are drawn: on a calendar each day by itself.
    pub(crate) fn headed_by(&self) -> Option<(u32, Option<Every>)> {
        match self.drawn {
            Drawing::Calendar(by) => Some((by, None)),
            Drawing::Rows | Drawing::Board => self.grouped_by(),
            Drawing::Screen(_) => None,
        }
    }

    pub(crate) fn heads(&self) -> Option<Group> {
        let headed = self.headed_by()?;
        Some(Group {
            column: hash(headed.0),
            every: headed.1,
        })
    }

    /// Which rows and in which order: a day of a calendar goes by its times where nobody sorted it.
    pub(crate) fn picks(&self) -> Pick {
        let mut pick = self.pick.clone();
        if let Drawing::Calendar(by) = self.drawn {
            pick.sorts.get_or_insert_with(|| {
                vec![Sort {
                    column: hash(by),
                    down: Some(false),
                }]
            });
        }
        pick
    }

    /// Whether the rows themselves are on the page, to be filtered, sorted and added to.
    pub(crate) fn lists_rows(&self) -> bool {
        !matches!(self.drawn, Drawing::Screen(_))
    }

    pub(crate) fn filters(&self) -> &[Filter] {
        self.pick.filters.as_deref().unwrap_or_default()
    }

    pub(crate) fn sorts(&self) -> &[Sort] {
        self.pick.sorts.as_deref().unwrap_or_default()
    }

    /// Whether rows are sorted by a column, and then whether the largest is first.
    pub(crate) fn sorted_by(&self, column: u32) -> Option<bool> {
        let named = hash(column);
        let sort = self.sorts().iter().find(|sort| sort.column == named)?;
        Some(sort.down.unwrap_or_default())
    }

    pub(crate) fn grouped_by(&self) -> Option<(u32, Option<Every>)> {
        let group = self.group.as_ref()?;
        Some((number_of(&group.column)?, group.every))
    }

    pub(crate) fn sort_by(&mut self, sort: Option<(u32, bool)>) {
        self.pick.sorts = sort.map(|(column, down)| {
            vec![Sort {
                column: hash(column),
                down: Some(down),
            }]
        });
    }

    pub(crate) fn group_by(&mut self, group: Option<(u32, Option<Every>)>) {
        self.group = group.map(|(column, every)| Group {
            column: hash(column),
            every,
        });
    }

    /// Puts a filter in the place of one that stands, or after them all.
    pub(crate) fn filter_by(&mut self, at: Option<usize>, filter: Filter) {
        let filters = self.pick.filters.get_or_insert_default();
        match at.and_then(|at| filters.get_mut(at)) {
            Some(stands) => *stands = filter,
            None => filters.push(filter),
        }
    }

    pub(crate) fn drop_filter(&mut self, at: usize) {
        let filters = self.pick.filters.take().unwrap_or_default();
        let kept = filters.into_iter().enumerate();
        let kept: Vec<Filter> = kept
            .filter(|(place, _)| *place != at)
            .map(|(_, filter)| filter)
            .collect();
        self.pick.filters = (!kept.is_empty()).then_some(kept);
    }

    /// The columns that are shown, of the ones the table has.
    pub(crate) fn shown<'c>(&self, columns: &'c [Column]) -> Vec<&'c Column> {
        if self.columns.is_empty() {
            return columns.iter().collect();
        }
        let of = |number: &u32| columns.iter().find(|column| column.column == *number);
        self.columns.iter().filter_map(of).collect()
    }

    pub(crate) fn hide(&mut self, column: u32, columns: &[Column]) {
        let shown = self.shown(columns);
        let left = shown.iter().map(|column| column.column);
        self.columns = left.filter(|number| *number != column).collect();
    }

    /// Shows a hidden column again, right after the nearest shown one that the table has before it. The
    /// others stay in the order they are shown in, which is the view's own.
    pub(crate) fn show(&mut self, column: u32, columns: &[Column]) {
        let all: Vec<u32> = columns.iter().map(|of| of.column).collect();
        let shown = self.shown(columns).into_iter().map(|of| of.column);
        let mut shown: Vec<u32> = shown.filter(|of| *of != column).collect();
        let before = all.split(|of| *of == column).next().unwrap_or_default();
        let place = |of: &u32| shown.iter().position(|one| one == of);
        let after = before.iter().rev().find_map(place);
        shown.insert(after.map_or(0, |at| at + 1), column);
        self.columns = match shown == all {
            true => Vec::new(),
            false => shown,
        };
    }
}

fn tidy(pick: Pick) -> Pick {
    let sorts = pick.sorts.map(|sorts| {
        let said = |sort: Sort| Sort {
            down: Some(sort.down.unwrap_or_default()),
            ..sort
        };
        sorts.into_iter().map(said).collect::<Vec<_>>()
    });
    Pick {
        filters: pick.filters.filter(|filters| !filters.is_empty()),
        sorts: sorts.filter(|sorts| !sorts.is_empty()),
        ..pick
    }
}

impl Asks {
    pub(crate) fn opens(&mut self, view: Option<u64>) {
        if view == self.view {
            return;
        }
        *self = Asks {
            view,
            search: self.search.clone(),
            ..Asks::default()
        };
    }

    /// Follows what is saved until the reader asks for something else.
    pub(crate) fn settles(&mut self, table: &Table) {
        let saved = Way::saved(table, self.view);
        if !self.differs() {
            self.now = saved.clone();
        }
        self.saved = Some(saved);
    }

    /// Whether it is no longer what the saved view says.
    pub(crate) fn differs(&self) -> bool {
        self.saved.as_ref().is_some_and(|saved| *saved != self.now)
    }

    pub(crate) fn puts_back(&mut self) {
        self.now = self.saved.clone().unwrap_or_default();
    }

    /// Lets every row pass, also those the saved view leaves out.
    pub(crate) fn lets_all_pass(&mut self) {
        self.now.pick.filters = None;
        self.search = TextField::default();
    }

    /// Whether the rows are drawn in another way than the saved view says.
    pub(crate) fn draws_otherwise(&self) -> bool {
        (self.saved.as_ref()).is_none_or(|saved| saved.drawn != self.now.drawn)
    }

    /// Once it is saved, before the table says so.
    pub(crate) fn is_saved_as(&mut self, view: u64) {
        self.view = Some(view);
        self.saved = Some(self.now.clone());
    }

    pub(crate) fn toggles(&mut self, head: &str) {
        let was_closed = self.folded.remove(head);
        if !was_closed {
            self.folded.insert(head.to_owned());
        }
    }
}
