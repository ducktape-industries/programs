//! A file held against the table that is open, such as next month's export of the same customers: which of
//! its rows the table has already, by one column that tells them apart, and what it says of them now. What
//! is taken goes in as a paste does, so one press takes all of it back.
use std::collections::{BTreeMap, BTreeSet};

use table_files::Row as FileRow;
use tables_contract::day::{Day, DayOrder};
use tables_contract::pick::is_empty;
use tables_contract::{Cell, Column, Kind, sheet};
use view::prelude::*;

use crate::Tables;
use crate::file::Coming;
use crate::pasted::Brought;
use crate::ui::{in_words, row_name};

/// How many of a hundred cells that are filled say something no other says, in a column that tells rows
/// apart.
const ONE_OF_A_KIND: usize = 95;
/// How many rows of a kind the page lists.
pub(crate) const LISTED: usize = 200;
/// How many cells of a row name it where no column tells rows apart.
const NAMED_BY: usize = 3;

/// What the file and the table say of a row between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Of {
    New,
    Changed,
    Same,
    /// In the table and not in the file.
    Gone,
}

/// A column that is in the file and in the table.
struct Both {
    /// Its place among those the file is read as.
    place: usize,
    column: u32,
    /// How words that are a day are read.
    order: DayOrder,
}

struct Changed {
    row: u64,
    to: Vec<(u32, String)>,
}

/// The rows of the file, by what the table has of each.
#[derive(Default)]
pub(crate) struct Met {
    /// What each new row says, in the order of the columns that are in both.
    new: Vec<Vec<String>>,
    changed: Vec<Changed>,
    pub(crate) same: usize,
    gone: Vec<u64>,
    /// Rows of the file that say nothing in the column that tells them apart, or what another says too.
    pub(crate) unclear: usize,
    /// What a column of choices is to offer beside what it does.
    pub(crate) choices: BTreeMap<u32, Vec<String>>,
}

pub(crate) struct Against {
    both: Vec<Both>,
    /// The columns that tell rows apart, the one that finds most of them in the table first.
    pub(crate) keys: Vec<u32>,
    pub(crate) by: Option<u32>,
    /// The columns of the file the table has none for.
    pub(crate) left_out: Vec<String>,
    /// Whether most of the file's columns are the table's, so that it is more of the same.
    is_alike: bool,
    /// The change of the table it was held against. None before every row was here.
    as_of: Option<u64>,
    /// People in the table whose names are still to come.
    unnamed: BTreeSet<u64>,
    pub(crate) met: Met,
    pub(crate) unfolded: Option<Of>,
}

/// One row of a list that says what is taken: what it is called, and what of it changes.
pub(crate) struct Listed {
    pub(crate) name: String,
    /// The column, what it says now and what it is to say.
    pub(crate) changes: Vec<(String, String, String)>,
}

fn alike(words: &str) -> String {
    let words: Vec<&str> = words.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// Whether rows may be told apart by a column of the kind: by what somebody is called or numbered, never
/// by what they spent.
fn names_rows(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Text | Kind::Number { .. } | Kind::Choice | Kind::Person | Kind::Link
    )
}

impl Met {
    pub(crate) fn count(&self, of: Of) -> usize {
        match of {
            Of::New => self.new.len(),
            Of::Changed => self.changed.len(),
            Of::Same => self.same,
            Of::Gone => self.gone.len(),
        }
    }

    /// How many rows are written if the file is taken.
    pub(crate) fn to_take(&self) -> usize {
        self.new.len() + self.changed.len()
    }
}

impl Against {
    pub(crate) fn has_columns(&self) -> bool {
        !self.both.is_empty()
    }

    pub(crate) fn is_worked_out(&self) -> bool {
        self.as_of.is_some()
    }
}

impl Coming {
    /// What it says of the table that is open, where that is where it goes.
    pub(crate) fn for_the_table(&self) -> Option<&Against> {
        let against = self.against.as_ref().filter(|of| of.has_columns())?;
        let goes_into = self.goes_into.unwrap_or(against.is_alike);
        goes_into.then_some(against)
    }

    /// How the words of a column of days are read: as the table's column has it, unless the file's own say
    /// otherwise.
    fn order(&self, place: usize, column: &Column) -> DayOrder {
        let of = |kind: &Kind| match kind {
            Kind::Date { order } => *order,
            _ => None,
        };
        let theirs = of(&column.kind).unwrap_or_default();
        let own = self.columns.get(place).and_then(|reads| of(&reads.kind));
        let own = own.unwrap_or(theirs);
        let rows = self.rows();
        let mut words = rows.iter().filter_map(|row| self.says(row, place));
        let reads = |words: &str, order| Day::read(words, order, None).is_some();
        let fits = words.all(|words| reads(&words, theirs) | !reads(&words, own));
        if fits { theirs } else { own }
    }

    /// What a cell of the file is typed as into a column of the table.
    fn typed(&self, row: &FileRow, both: &Both, column: &Column, today: i32) -> Option<String> {
        let words = self.says(row, both.place)?;
        let is_a_day = matches!(column.kind, Kind::Date { .. });
        let day = is_a_day.then(|| Day::read(&words, both.order, Some(today)));
        Some(day.flatten().map_or(words, |day| day.to_string()))
    }
}

impl Tables {
    /// Holds the file against the rows of the table that is open, and again each time these move.
    pub(crate) fn holds_the_file_against_the_rows(&mut self, cx: &mut Context<Self>) {
        let is_open = self.open.table().is_some();
        let Some(coming) = self.coming.as_ref().filter(|_| is_open) else {
            return;
        };
        let faces = self.accounts.faces();
        let stands = coming.against.as_ref().is_some_and(|against| {
            let is_named = |account: &u64| faces.name(*account).is_some();
            (against.as_of == self.open.as_of()) & !against.unnamed.iter().any(is_named)
        });
        if stands {
            return;
        }
        let against = self.held_against(coming);
        if let Some(coming) = &mut self.coming {
            coming.against = Some(against);
        }
        cx.notify();
    }

    fn held_against(&self, coming: &Coming) -> Against {
        let columns = &self.open.columns;
        let (mut both, mut left_out, mut worked_out) = (Vec::new(), Vec::new(), 0);
        for (place, reads) in coming.columns.iter().enumerate() {
            let name = alike(&reads.name);
            match columns.iter().find(|column| alike(&column.name) == name) {
                Some(column) if matches!(column.kind, Kind::Calculates { .. }) => worked_out += 1,
                Some(column) => both.push(Both {
                    place,
                    column: column.column,
                    order: coming.order(place, column),
                }),
                None => left_out.push(reads.name.clone()),
            }
        }
        let is_alike = (both.len() + worked_out) * 2 >= coming.columns.len();
        let was = coming.against.as_ref();
        let mut against = Against {
            both,
            keys: Vec::new(),
            by: was.and_then(|was| was.by),
            left_out,
            is_alike,
            as_of: self.open.as_of(),
            unnamed: BTreeSet::new(),
            met: Met::default(),
            unfolded: was.and_then(|was| was.unfolded),
        };
        if against.is_worked_out() {
            against.unnamed = self.unnamed(&against.both);
            against.keys = self.keys(coming, &against.both);
            let still = against.by.filter(|by| against.keys.contains(by));
            against.by = still.or(against.keys.first().copied());
            against.met = self.meets(coming, &against.both, against.by);
        }
        against
    }

    fn unnamed(&self, both: &[Both]) -> BTreeSet<u64> {
        let faces = self.accounts.faces();
        let mut unnamed = BTreeSet::new();
        for both in both {
            let of = self.open.column(both.column);
            if of.is_none_or(|of| of.kind != Kind::Person) {
                continue;
            }
            for row in self.open.rows.keys() {
                if let Cell::Person(account) = self.open.cell(*row, both.column) {
                    unnamed.insert(account);
                }
            }
        }
        unnamed.retain(|account| faces.name(*account).is_none());
        unnamed
    }

    /// What a cell says where rows are told apart by its column.
    fn tells(&self, column: &Column, cell: &Cell) -> Option<String> {
        if is_empty(cell) {
            return None;
        }
        let said = match cell {
            Cell::Person(account) => self.named(*account),
            cell => sheet::text(column, cell),
        };
        Some(alike(&said)).filter(|said| !said.is_empty())
    }

    /// What the table takes words of the file as.
    fn reads(&self, column: &Column, typed: &str) -> Cell {
        self.open.rulebook.read(column, typed, Some(self.today))
    }

    fn told_in_the_file(
        &self,
        coming: &Coming,
        both: &Both,
        column: &Column,
    ) -> Vec<Option<String>> {
        let rows = coming.rows().into_iter();
        let told = rows.map(|row| {
            let typed = coming.typed(row, both, column, self.today)?;
            self.tells(column, &self.reads(column, &typed))
        });
        told.collect()
    }

    /// The table's rows by what they say in a column.
    fn told_here(&self, column: &Column) -> BTreeMap<String, Vec<u64>> {
        let mut told: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for row in self.open.rows.keys() {
            if let Some(said) = self.tells(column, &self.open.cell(*row, column.column)) {
                told.entry(said).or_default().push(*row);
            }
        }
        told
    }

    fn keys(&self, coming: &Coming, both: &[Both]) -> Vec<u32> {
        let mut keys = Vec::new();
        for both in both {
            let column = self.open.column(both.column);
            let Some(column) = column.filter(|column| names_rows(&column.kind)) else {
                continue;
            };
            let told = self.told_in_the_file(coming, both, column);
            let rows = told.len();
            let filled: Vec<String> = told.into_iter().flatten().collect();
            let count = filled.len();
            let different: BTreeSet<String> = filled.into_iter().collect();
            let mostly = |some: usize, of: usize| some * 100 >= of * ONE_OF_A_KIND;
            if (count > 0) & mostly(count, rows) & mostly(different.len(), count) {
                let here = self.told_here(column);
                let found = different.iter().filter(|said| here.contains_key(*said));
                keys.push((found.count(), both.column));
            }
        }
        keys.sort_by_key(|(found, _)| std::cmp::Reverse(*found));
        keys.into_iter().map(|(_, column)| column).collect()
    }

    fn meets(&self, coming: &Coming, both: &[Both], by: Option<u32>) -> Met {
        let key = by.and_then(|by| both.iter().find(|both| both.column == by));
        let key = key.and_then(|both| Some((both, self.open.column(both.column)?)));
        let told = key.map(|(both, column)| self.told_in_the_file(coming, both, column));
        let here = key.map(|(_, column)| self.told_here(column));
        let mut times: BTreeMap<&str, usize> = BTreeMap::new();
        for said in told.iter().flatten().flatten() {
            *times.entry(said).or_default() += 1;
        }
        let beside: Vec<&Both> = (both.iter())
            .filter(|both| Some(both.column) != by)
            .collect();
        let mut met = Met::default();
        for (at, row) in coming.rows().into_iter().enumerate() {
            let (Some(told), Some(here)) = (&told, &here) else {
                self.adds(&mut met, coming, row, both);
                continue;
            };
            let said = told[at].as_deref();
            let said = said.filter(|said| times.get(said) == Some(&1));
            match said.map(|said| here.get(said).map(Vec::as_slice)) {
                Some(None) => self.adds(&mut met, coming, row, both),
                Some(Some([one])) => self.weighs(&mut met, coming, row, (&beside, *one)),
                Some(Some(_)) | None => met.unclear += 1,
            }
        }
        let gone = here.iter().flatten();
        let gone = gone.filter(|(said, _)| !times.contains_key(said.as_str()));
        met.gone = gone.flat_map(|(_, rows)| rows.iter().copied()).collect();
        met.gone.sort_unstable();
        met
    }

    fn adds(&self, met: &mut Met, coming: &Coming, row: &FileRow, both: &[Both]) {
        let words = both.iter().map(|both| {
            let column = self.open.column(both.column)?;
            let typed = coming.typed(row, both, column, self.today)?;
            self.offers_anew(met, column, &typed);
            Some(typed)
        });
        let words: Vec<String> = words.map(Option::unwrap_or_default).collect();
        if words.iter().any(|words| !words.is_empty()) {
            met.new.push(words);
        }
    }

    /// What the file says of a row the table has, beside what it is called: an empty cell says nothing.
    fn weighs(
        &self,
        met: &mut Met,
        coming: &Coming,
        row: &FileRow,
        (beside, here): (&[&Both], u64),
    ) {
        let cells = self.open.cells(here);
        let mut to = Vec::new();
        for both in beside {
            let Some(column) = self.open.column(both.column) else {
                continue;
            };
            let Some(typed) = coming.typed(row, both, column, self.today) else {
                continue;
            };
            let cell = cells.get(column.column as usize - 1);
            if !self.is_said(column, &typed, cell.unwrap_or(&Cell::Empty)) {
                self.offers_anew(met, column, &typed);
                to.push((both.column, typed));
            }
        }
        match to.is_empty() {
            true => met.same += 1,
            false => met.changed.push(Changed { row: here, to }),
        }
    }

    /// Whether a cell says already what would be typed into it. No tick is as good as a no.
    fn is_said(&self, column: &Column, typed: &str, cell: &Cell) -> bool {
        match (self.reads(column, typed), cell) {
            (Cell::Person(typed), Cell::Person(account)) => typed == *account,
            (_, Cell::Person(account)) => alike(&self.named(*account)) == alike(typed),
            (Cell::Text(typed), Cell::Text(kept)) => typed.trim() == kept.trim(),
            (Cell::Yes(false), Cell::Empty) => true,
            (typed, cell) => typed == *cell,
        }
    }

    fn offers_anew(&self, met: &mut Met, column: &Column, typed: &str) {
        if column.kind != Kind::Choice {
            return;
        }
        if let Cell::Text(words) = self.reads(column, typed) {
            let offered = met.choices.entry(column.column).or_default();
            if offered.iter().all(|of| alike(of) != alike(&words)) {
                offered.push(words);
            }
        }
    }

    /// The first rows of a kind, as the page lists them.
    pub(crate) fn listed(&self, against: &Against, of: Of) -> Vec<Listed> {
        let met = &against.met;
        let named = |name| Listed {
            name,
            changes: Vec::new(),
        };
        match of {
            Of::New => (met.new.iter().take(LISTED))
                .map(|words| named(new_name(against, words)))
                .collect(),
            Of::Changed => (met.changed.iter().take(LISTED))
                .map(|changed| self.changes(changed))
                .collect(),
            Of::Same => Vec::new(),
            Of::Gone => (met.gone.iter().take(LISTED))
                .map(|row| named(row_name(self, *row)))
                .collect(),
        }
    }

    fn changes(&self, changed: &Changed) -> Listed {
        let changes = changed.to.iter().filter_map(|(number, to)| {
            let column = self.open.column(*number)?;
            let was = self.open.cell(changed.row, *number);
            let to = self.reads(column, to);
            let words = |cell| in_words(self, column, cell);
            Some((column.name.clone(), words(&was), words(&to)))
        });
        Listed {
            name: row_name(self, changed.row),
            changes: changes.collect(),
        }
    }

    pub(crate) fn goes_into_the_table(&mut self, goes_into: bool, cx: &mut Context<Self>) {
        if let Some(coming) = &mut self.coming {
            coming.goes_into = Some(goes_into);
        }
        cx.notify();
    }

    /// Rows are told apart by another column from now on.
    pub(crate) fn matches_by(&mut self, column: u32, cx: &mut Context<Self>) {
        if let Some(against) = self.against() {
            against.by = Some(column);
            against.as_of = None;
        }
        cx.notify();
    }

    pub(crate) fn unfolds(&mut self, of: Of, cx: &mut Context<Self>) {
        if let Some(against) = self.against() {
            against.unfolded = Some(of).filter(|of| against.unfolded != Some(*of));
        }
        cx.notify();
    }

    fn against(&mut self) -> Option<&mut Against> {
        self.coming.as_mut()?.against.as_mut()
    }

    /// Writes what the file says otherwise and adds the rows it has more of.
    pub(crate) fn takes_what_the_file_says(&mut self, cx: &mut Context<Self>) {
        let Some(Coming {
            against: Some(against),
            ..
        }) = self.coming.take()
        else {
            return;
        };
        let changed = against.met.changed.into_iter();
        let brought = Brought {
            choices: against.met.choices,
            over: changed.map(|changed| (changed.row, changed.to)).collect(),
            columns: against.both.iter().map(|both| both.column).collect(),
            new: against.met.new,
        };
        self.brings(brought, cx);
    }
}

/// What a new row is called: by the column that tells rows apart, else by its first words.
fn new_name(against: &Against, words: &[String]) -> String {
    let by = against.by;
    let key = against.both.iter().position(|both| Some(both.column) == by);
    let own = key.and_then(|key| words.get(key)).cloned();
    own.unwrap_or_else(|| {
        let first = words.iter().filter(|words| !words.is_empty());
        let first: Vec<&str> = first.take(NAMED_BY).map(String::as_str).collect();
        first.join(" · ")
    })
}
