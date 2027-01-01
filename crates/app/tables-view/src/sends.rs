//! What a person did, sent as ops one after another in the order it was done. Cells typed while an op is
//! out join the write that waits, so typing down a column makes few ops, and two writes to one cell never
//! land in the wrong order. An op whose answer was lost is out until it is known what became of it.
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use tables_contract::day::Day;
use tables_contract::{
    Cell, Column, Contract, Kind, Landed, NewColumn, Op, PROGRAM, Put, PutRow, Test,
};
use view::host::Ended;
use view::methods::Submit;
use view::prelude::*;
use view::sentence::in_english;

use crate::asks::{Drawing, hash};
use crate::at::Among;
use crate::month::Month;
use crate::pasted::Paste;
use crate::{Route, Tables};

/// Words for cells, by their row and their column.
pub(crate) type Cells = BTreeMap<(u64, u32), String>;

enum Act {
    Write {
        table: u64,
        cells: Cells,
    },
    /// A row begun here, under the number it goes by until it has one.
    Begin {
        table: u64,
        draft: u64,
        cells: Vec<(u32, String)>,
    },
    Paste(Paste),
    Op {
        op: Box<Op>,
        then: Then,
    },
}

/// Where a person asked to add a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RowButton {
    First,
    New,
    Stack(u32, Cell),
    Day,
}

/// What follows once an op went through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Then {
    Nothing,
    /// Says so, with a way to undo it.
    Says(String),
    /// Says that a change is undone, with a way to do it again.
    Undid,
    /// Says that what was undone is done again, with a way to undo it.
    Redid,
    OpensTable,
    /// The row it added.
    OpensRow(RowButton),
    /// The view it saved is the one that is open.
    OpensView,
    /// The column it added is scrolled to.
    ShowsColumn,
    /// The table is gone, and the list is where it was opened from.
    OpensList(String),
}

#[derive(Default)]
pub(crate) struct Sends {
    waiting: VecDeque<Act>,
    out: Option<Out>,
    /// How many rows were begun here, whichever table was open. Each goes by a number of its own until
    /// it has one, and none is used again, since its op outlives the table's page.
    begun: u64,
}

struct Out {
    act: Act,
    _answer: Task<()>,
}

impl Act {
    fn op(&self, today: Option<String>) -> Op {
        match self {
            Act::Op { op, .. } => Op::clone(op),
            Act::Begin { table, cells, .. } => Op::Add {
                table: *table,
                columns: cells.iter().map(|(column, _)| hash(*column)).collect(),
                rows: vec![cells.iter().map(|(_, to)| to.clone()).collect()],
                today,
                from: None,
            },
            Act::Paste(paste) => paste.op(today),
            Act::Write { table, cells } => Op::Write {
                table: *table,
                rows: put_rows(cells),
                since: None,
                today,
                from: None,
            },
        }
    }

    /// The cells it writes of rows that are there, or will be once it is its turn.
    fn over(&mut self) -> impl Iterator<Item = &mut Cells> {
        let (written, pasted) = match self {
            Act::Write { cells, .. } => (Some(cells), None),
            Act::Paste(paste) => (None, Some(paste.over())),
            Act::Begin { .. } | Act::Op { .. } => (None, None),
        };
        written.into_iter().chain(pasted.into_iter().flatten())
    }

    /// Lets go of what it would write into rows that are never begun, and says whether anything is left
    /// to do.
    fn drops_drafts(&mut self, drafts: &BTreeSet<u64>) -> bool {
        match self {
            Act::Write { cells, .. } => {
                cells.retain(|(row, _), _| !drafts.contains(row));
                !cells.is_empty()
            }
            Act::Paste(paste) => paste.drops_drafts(drafts),
            Act::Begin { .. } | Act::Op { .. } => true,
        }
    }
}

/// The cells as an op writes them, row by row.
pub(crate) fn put_rows(cells: &Cells) -> Vec<PutRow> {
    let mut rows: Vec<PutRow> = Vec::new();
    for ((row, column), to) in cells {
        let put = Put {
            column: hash(*column),
            to: to.clone(),
            ..Put::default()
        };
        match rows.last_mut() {
            Some(of) if of.row == *row => of.cells.push(put),
            _ => rows.push(PutRow {
                row: *row,
                cells: vec![put],
            }),
        }
    }
    rows
}

/// Puts what stands by rows begun here under the numbers the rows got. Until then they go by the
/// highest numbers there are.
pub(crate) fn renumber<T>(cells: &mut BTreeMap<(u64, u32), T>, numbers: &BTreeMap<u64, u64>) {
    let Some((first, _)) = numbers.first_key_value() else {
        return;
    };
    let begun = cells.split_off(&(*first, 0));
    cells.extend(begun.into_iter().map(|((row, column), of)| {
        let row = numbers.get(&row).copied().unwrap_or(row);
        ((row, column), of)
    }));
}

/// Sends an op and tells how it ended.
pub(crate) async fn ended(host: Host, op: Op) -> Ended {
    let answer = host.ask::<Submit<Contract>>(op).await;
    host.ended(PROGRAM, answer).await
}

pub(crate) fn landed(ended: &Ended) -> Option<Landed> {
    match ended {
        Ended::Applied(output) => abi::open::read(output),
        _ => None,
    }
}

fn put<K: PartialEq>(cells: &mut Vec<(K, String)>, at: K, to: String) {
    match cells.iter_mut().find(|(of, _)| *of == at) {
        Some((_, said)) => *said = to,
        None => cells.push((at, to)),
    }
}

impl Sends {
    /// The number the next row begun here goes by until it has one.
    pub(crate) fn draft(&self) -> u64 {
        u64::MAX - self.begun
    }

    pub(crate) fn begins_a_row(&mut self) -> u64 {
        let draft = self.draft();
        self.begun += 1;
        draft
    }

    fn writes(&mut self, table: u64, (row, column): (u64, u32), to: String) {
        let begun = self.waiting.iter_mut().find_map(|act| match act {
            Act::Begin { draft, cells, .. } if *draft == row => Some(cells),
            _ => None,
        });
        if let Some(cells) = begun {
            return put(cells, column, to);
        }
        match self.waiting.back_mut() {
            Some(Act::Write { table: of, cells }) if *of == table => {
                cells.insert((row, column), to);
            }
            _ => {
                let cells = Cells::from([((row, column), to)]);
                self.waiting.push_back(Act::Write { table, cells });
            }
        }
    }

    /// What was pasted goes on with its next lot, before anything done since.
    pub(crate) fn goes_on(&mut self, paste: Paste) {
        self.waiting.push_front(Act::Paste(paste));
    }

    /// Rows begun here got their numbers, which what waits for them is written to.
    pub(crate) fn rows_are(&mut self, numbers: &BTreeMap<u64, u64>) {
        for cells in self.waiting.iter_mut().flat_map(Act::over) {
            renumber(cells, numbers);
        }
    }

    pub(crate) fn drops_drafts(&mut self, drafts: &BTreeSet<u64>) {
        self.waiting.retain_mut(|act| act.drops_drafts(drafts));
    }

    fn outgoing(&self) -> Option<(&Op, &Then)> {
        match &self.out.as_ref()?.act {
            Act::Op { op, then } => Some((op, then)),
            _ => None,
        }
    }

    pub(crate) fn creating(&self) -> bool {
        matches!(self.outgoing(), Some((_, Then::OpensTable)))
    }

    pub(crate) fn restoring(&self, number: u64, removal: u64) -> bool {
        let Some((Op::TakeBack { table, changes, .. }, _)) = self.outgoing() else {
            return false;
        };
        *table == number && changes.as_slice() == [removal]
    }

    pub(crate) fn is_out(&self) -> bool {
        self.out.is_some()
    }
}

impl Tables {
    pub(crate) fn adding_from(&self, button: RowButton) -> bool {
        let Some((Op::Add { table, .. }, Then::OpensRow(from))) = self.sends.outgoing() else {
            return false;
        };
        Some(*table) == self.route.table() && *from == button
    }

    pub(crate) fn saving_view(&self, open: u64) -> bool {
        let Some((Op::SaveView { table, view, .. }, _)) = self.sends.outgoing() else {
            return false;
        };
        Some(*table) == self.route.table() && *view == Some(open)
    }

    pub(crate) fn act(&mut self, op: Op, then: Then, cx: &mut Context<Self>) {
        let op = Box::new(op);
        self.sends.waiting.push_back(Act::Op { op, then });
        self.send_next(cx);
    }

    /// Writes words into a cell: at once here, and as an op of its own or with others that wait.
    pub(crate) fn write(&mut self, row: u64, column: u32, to: String, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        self.said = None;
        self.open.types(row, column, to.clone(), self.today);
        self.sends.writes(table, (row, column), to);
        self.send_next(cx);
        self.rearrange(cx);
    }

    pub(crate) fn sends_paste(&mut self, paste: Paste, cx: &mut Context<Self>) {
        self.sends.waiting.push_back(Act::Paste(paste));
        self.send_next(cx);
    }

    /// Begins a row with words in one of its cells, and what the filters say every row here has in it.
    pub(crate) fn begin_row(&mut self, column: u32, to: String, cx: &mut Context<Self>) -> u64 {
        let draft = self.sends.begins_a_row();
        let Some(table) = self.route.table() else {
            return draft;
        };
        self.open.begins(draft);
        self.said = None;
        let mut cells = self.words_every_row_has();
        put(&mut cells, column, to);
        for (column, to) in &cells {
            self.open.types(draft, *column, to.clone(), self.today);
        }
        self.sends.waiting.push_back(Act::Begin {
            table,
            draft,
            cells,
        });
        self.send_next(cx);
        self.rearrange(cx);
        draft
    }

    /// Adds a row with nothing in it but what the filters say, and opens it to be written in.
    /// `with` is a cell it begins with, such as the stage of the column of a board it is added in.
    pub(crate) fn adds_a_row(
        &mut self,
        button: RowButton,
        with: Option<(u32, String)>,
        cx: &mut Context<Self>,
    ) {
        let Some(table) = self.route.table() else {
            return;
        };
        let takes_words = |column: &&Column| !matches!(column.kind, Kind::Calculates { .. });
        let first = self.open.columns.iter().find(takes_words);
        let first = first.map(|column| (column.column, String::new()));
        let mut cells = self.words_every_row_has();
        if let Some((column, to)) = with {
            put(&mut cells, column, to);
        }
        if cells.is_empty() {
            cells.extend(first);
        }
        let op = Op::Add {
            table,
            columns: cells.iter().map(|(column, _)| hash(*column)).collect(),
            rows: vec![cells.into_iter().map(|(_, to)| to).collect()],
            today: self.date_here(),
            from: None,
        };
        self.act(op, Then::OpensRow(button), cx);
    }

    /// Adds a row that shows where the reader is: on a calendar on the day it is, or on the first of the
    /// month that it was turned to.
    pub(crate) fn adds_a_row_here(&mut self, button: RowButton, cx: &mut Context<Self>) {
        let Drawing::Calendar(by) = self.open.asks.now.drawn else {
            return self.adds_a_row(button, None, cx);
        };
        let month = Month::of(self.day_shown());
        let day = match month.holds(self.today) {
            true => self.today,
            false => month.first(),
        };
        self.adds_a_row_on(button, by, day, cx);
    }

    /// The same where rows stand in columns: there one more is typed right under the last of them.
    pub(crate) fn begins_a_row_here(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let first = self.open.shown().first().map(|column| column.column);
        let is_a_list = self.open.asks.now.drawn == Drawing::Rows;
        match first.filter(|_| is_a_list) {
            Some(first) => {
                let cell = (self.sends.draft(), first);
                self.enter(cell, Among::Rows, true, window, cx);
            }
            None => self.adds_a_row_here(RowButton::New, cx),
        }
    }

    pub(crate) fn adds_a_row_on(
        &mut self,
        button: RowButton,
        by: u32,
        day: i32,
        cx: &mut Context<Self>,
    ) {
        let with = self
            .carries_cards()
            .then(|| (by, Day::from(day).to_string()));
        self.adds_a_row(button, with, cx);
    }

    /// Makes a table with a column to begin with.
    pub(crate) fn makes_a_table(&mut self, cx: &mut Context<Self>) {
        let column = |name: &str| NewColumn {
            name: name.to_owned(),
            ..NewColumn::default()
        };
        let op = Op::Create {
            name: in_english(|| say!(new_table).to_owned()),
            columns: in_english(|| vec![column(say!(name)), column(say!(notes))]),
            from: None,
        };
        self.act(op, Then::OpensTable, cx);
    }

    /// The columns a filter here lets one value pass in, with it: a row without it would be gone as
    /// soon as it was begun.
    pub(crate) fn words_every_row_has(&self) -> Vec<(u32, String)> {
        let filters = self.open.asks.now.filters().iter();
        let one = filters.filter_map(|filter| {
            let is_one = filter.test == Test::Is;
            let [value] = filter.values.as_deref()? else {
                return None;
            };
            let column = crate::asks::number_of(&filter.column)?;
            let calculates = (self.open.column(column))
                .is_none_or(|column| matches!(column.kind, Kind::Calculates { .. }));
            (is_one & !calculates).then(|| (column, value.clone()))
        });
        one.collect()
    }

    pub(crate) fn send_next(&mut self, cx: &mut Context<Self>) {
        if self.sends.out.is_some() {
            return;
        }
        let Some(act) = self.sends.waiting.pop_front() else {
            return;
        };
        let sent = ended(cx.host(), act.op(self.date_here()));
        let answer = cx.hear(sent, |view, ended, cx| {
            let Some(out) = view.sends.out.take() else {
                return;
            };
            view.answered(out.act, &ended, cx);
            view.send_next(cx);
            cx.notify();
        });
        self.sends.out = Some(Out {
            act,
            _answer: answer,
        });
        cx.notify();
    }

    fn answered(&mut self, act: Act, ended: &Ended, cx: &mut Context<Self>) {
        match (act, landed(ended)) {
            (Act::Write { table, cells }, Some(landed)) => {
                if self.route.table() == Some(table) {
                    for ((row, column), to) in &cells {
                        self.open.landed(*row, *column, to, landed.change);
                    }
                }
            }
            (Act::Paste(paste), Some(landed)) => self.paste_landed(paste, &landed),
            (act @ (Act::Write { .. } | Act::Paste(_)), None) if *ended == Ended::Lost => {
                self.sends.waiting.push_front(act);
            }
            (Act::Write { table, cells }, None) => {
                if self.route.table() == Some(table) {
                    for ((row, column), to) in &cells {
                        self.open.forgets(*row, *column, to);
                    }
                }
                self.did_not_go_through(ended);
                self.rearrange(cx);
            }
            (Act::Paste(paste), None) => self.paste_refused(paste, ended, cx),
            (
                Act::Begin {
                    table,
                    draft,
                    cells,
                },
                Some(landed),
            ) => {
                let row = landed.made.unwrap_or(draft);
                let numbers = BTreeMap::from([(draft, row)]);
                self.sends.rows_are(&numbers);
                if self.route.table() == Some(table) {
                    self.open.rows_are(&numbers);
                    for (column, to) in &cells {
                        self.open.landed(row, *column, to, landed.change);
                    }
                }
            }
            (Act::Begin { table, draft, .. }, None) => {
                let drafts = BTreeSet::from([draft]);
                self.sends.drops_drafts(&drafts);
                if self.route.table() == Some(table) {
                    self.open.drops_drafts(&drafts);
                }
                self.did_not_go_through(ended);
                self.rearrange(cx);
            }
            (Act::Op { then, .. }, Some(landed)) => self.went_through(then, &landed, cx),
            (Act::Op { .. }, None) => {
                self.over = self.over.take().map(crate::offers::Over::sent_back);
                self.did_not_go_through(ended);
            }
        }
    }

    fn did_not_go_through(&mut self, ended: &Ended) {
        if let Some(why) = design::ended(ended) {
            self.refuses(why);
        }
    }

    fn went_through(&mut self, then: Then, landed: &Landed, cx: &mut Context<Self>) {
        if self.over.as_ref().is_some_and(crate::offers::Over::is_busy) {
            self.over = None;
        }
        let is_still_there = self.route.table() == Some(landed.table);
        let back = Some((landed.table, landed.change)).filter(|(_, change)| *change != 0);
        match then {
            Then::Nothing => {}
            Then::Undid => self.says_what_stays(landed, true),
            Then::Redid => self.says_what_stays(landed, false),
            Then::Says(words) => self.says(words, back),
            Then::OpensTable => {
                self.go(Route::Table(landed.table), cx);
                self.open.begins_in_a_cell = true;
            }
            Then::OpensRow(_) if is_still_there => {
                if let Some(row) = landed.made {
                    self.open.rows.entry(row).or_default();
                    self.go(Route::Row(landed.table, row), cx);
                }
            }
            Then::OpensView if is_still_there => {
                if let Some(view) = landed.made {
                    self.open.asks.is_saved_as(view);
                    self.go(Route::View(landed.table, view), cx);
                }
            }
            Then::ShowsColumn if is_still_there => {
                let made = landed.made.map(u32::try_from);
                self.open.across.comes = made.and_then(Result::ok);
                self.shows_what_came(cx);
            }
            Then::OpensRow(_) | Then::OpensView | Then::ShowsColumn => {}
            Then::OpensList(words) => {
                if is_still_there {
                    self.go(Route::List, cx);
                }
                self.says(words, back);
            }
        }
    }

    /// Cells that somebody wrote after what was taken back stay as they are, and which ones is said.
    fn says_what_stays(&mut self, landed: &Landed, redoes: bool) {
        let words = match (landed.kept, redoes) {
            (0, true) => say!(change_undone).to_owned(),
            (0, false) => say!(change_redone).to_owned(),
            (kept, _) => say!(taken_back_but, cells = kept),
        };
        let back = Some((landed.table, landed.change)).filter(|(_, change)| *change != 0);
        self.says(words, back);
        if let Some(said) = &mut self.said {
            said.redoes = redoes;
        }
    }
}
