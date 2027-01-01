//! The table that is open, held on the reader's device: what its head says, every row of it, what was
//! typed and is still on its way, and what all of that comes to on the screen. The rows are read once,
//! and then only the ones that changed.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use serde::{Deserialize, Serialize};
use tables_contract::pick::Names;
use tables_contract::sheet::{Rulebook, Sheet};
use tables_contract::{Cell, Column, Kind, PageRequest, PageRows, Row, Table, ask};
use tables_contract::{Change, News, Read};
use view::host::Error;
use view::prelude::*;

use crate::Tables;
use crate::across::Across;
use crate::arranged::{Arranged, Asked, Line, arranged};
use crate::asks::{Asks, Drawing};
use crate::at::At;
use crate::board::{Stack, stacks};
use crate::carry::Carry;
use crate::fresh::Fresh;
use crate::present::Present;
use crate::sends::renumber;
use crate::tabs::Tabs;

/// How many rows one answer brings.
const ROWS_AT_ONCE: u64 = 1_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Shows {
    #[default]
    Fields,
    Talk,
    Past,
}

/// What stands beside the rows: something of one row, or of the whole table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Side {
    pub(crate) row: Option<u64>,
    pub(crate) shows: Shows,
}

/// A change with what it wrote over in the row that is open.
#[derive(Clone, PartialEq)]
pub(crate) struct Done {
    pub(crate) change: Change,
    pub(crate) was: Vec<(u32, String)>,
}

/// Where to begin once the rows arrive. A new filter starts at the top even beside an open row.
enum Start {
    Top,
    Row,
}

/// How far the rows were read.
#[derive(Default)]
struct Reading {
    /// The table's newest change when the first page was asked for: what is newer comes after.
    began: Option<u64>,
    /// The change the rows stand as of, once every page came.
    through: Option<u64>,
    out: Option<Task<()>>,
}

/// A cell typed here, shown before it has landed.
pub(crate) struct Typed {
    pub(crate) to: String,
    cell: Cell,
    /// The change it landed in, after which the row itself says it.
    landed: Option<u64>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Open {
    #[serde(skip)]
    pub(crate) head: Reread<Option<Table>>,
    /// The columns as they are worked with, their formulas by number.
    #[serde(skip)]
    pub(crate) columns: Vec<Column>,
    #[serde(skip)]
    pub(crate) gone: Vec<Column>,
    #[serde(skip)]
    pub(crate) rulebook: Rulebook,
    #[serde(skip)]
    pub(crate) rows: BTreeMap<u64, Row>,
    #[serde(skip)]
    reading: Reading,
    #[serde(skip)]
    pub(crate) refused: Option<Error>,
    #[serde(skip)]
    typed: BTreeMap<(u64, u32), Typed>,
    /// Rows begun here that have no number of the table's yet, by the one each goes by until then.
    #[serde(skip)]
    pub(crate) drafts: Vec<u64>,
    /// The number a row was begun under here, by the one it got: its cells go on being the same ones.
    #[serde(skip)]
    begun_as: BTreeMap<u64, u64>,
    pub(crate) asks: Asks,
    /// The field to search in stands open, also with nothing in it.
    #[serde(skip)]
    pub(crate) is_searching: bool,
    #[serde(skip)]
    pub(crate) tabs: Tabs,
    #[serde(skip)]
    pub(crate) arranged: Arranged,
    /// The columns of a board.
    #[serde(skip)]
    pub(crate) stacks: Vec<Stack>,
    /// Those of them that are drawn. None where it was not heard yet how many there is room for.
    #[serde(skip)]
    pub(crate) in_sight: Range<usize>,
    /// A day of the month a calendar was turned to. This month's where it was turned to none.
    #[serde(skip)]
    pub(crate) turned_to: Option<i32>,
    #[serde(skip)]
    pub(crate) carry: Carry,
    /// Where to start looking depends on the open row, view and day. They may not be read yet.
    #[serde(skip)]
    start: Option<Start>,
    #[serde(skip)]
    is_behind: bool,
    #[serde(skip)]
    pub(crate) at: Option<At>,
    /// It was made here just now, so the keyboard goes into its first cell once that is there.
    #[serde(skip)]
    pub(crate) begins_in_a_cell: bool,
    /// The line and the cell of it that the arrows are on where no cell is being written.
    #[serde(skip)]
    pub(crate) lit: (usize, usize),
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) across: Across,
    /// The lines that are drawn of the list.
    #[serde(skip)]
    pub(crate) seen: Range<usize>,
    #[serde(skip)]
    pub(crate) fresh: Fresh,
    #[serde(skip)]
    pub(crate) present: Present,
    #[serde(skip)]
    pub(crate) side: Option<Side>,
    /// A width that is being dragged.
    #[serde(skip)]
    pub(crate) dragged: Option<(u32, f32)>,
    /// What the view that is open draws in place of the rows.
    #[serde(skip)]
    pub(crate) screen: Reread<Option<String>>,
    #[serde(skip)]
    pub(crate) source: Reread<Option<Read>>,
    #[serde(skip)]
    pub(crate) past: Option<view::Paged<Done, Tables>>,
}

impl Open {
    pub(crate) fn table(&self) -> Option<&Table> {
        self.head.ready().and_then(Option::as_ref)
    }

    pub(crate) fn column(&self, number: u32) -> Option<&Column> {
        self.columns.iter().find(|column| column.column == number)
    }

    pub(crate) fn shown(&self) -> Vec<&Column> {
        self.asks.now.shown(&self.columns)
    }

    pub(crate) fn hidden(&self) -> Vec<&Column> {
        let shown: BTreeSet<u32> = self.shown().into_iter().map(|of| of.column).collect();
        let columns = self.columns.iter();
        columns.filter(|of| !shown.contains(&of.column)).collect()
    }

    /// Whether a row is open beside the others.
    pub(crate) fn is_beside(&self, row: u64) -> bool {
        self.side.is_some_and(|side| side.row == Some(row))
    }

    /// What a row's elements are named by, the same before and after it got its number.
    pub(crate) fn named_by(&self, row: u64) -> u64 {
        self.begun_as.get(&row).copied().unwrap_or(row)
    }

    /// The change of the table that the rows stand as of, once every one of them is here.
    pub(crate) fn as_of(&self) -> Option<u64> {
        self.reading.through
    }

    /// Whether every row is here.
    pub(crate) fn is_whole(&self) -> bool {
        self.reading.through.is_some()
    }

    pub(crate) fn cells(&self, row: u64) -> Cow<'_, [Cell]> {
        let kept = self.rows.get(&row).map(|row| row.cells.as_slice());
        let kept = kept.unwrap_or_default();
        let mut typed = self.typed.range((row, 0)..=(row, u32::MAX)).peekable();
        if typed.peek().is_none() {
            return Cow::Borrowed(kept);
        }
        let mut cells = kept.to_vec();
        for ((_, column), typed) in typed {
            let at = *column as usize - 1;
            if cells.len() <= at {
                cells.resize(at + 1, Cell::Empty);
            }
            cells[at] = typed.cell.clone();
        }
        Cow::Owned(cells)
    }

    pub(crate) fn cell(&self, row: u64, column: u32) -> Cell {
        let cells = self.cells(row);
        cells.get(column as usize - 1).cloned().unwrap_or_default()
    }

    /// What was typed there and has not landed yet.
    pub(crate) fn on_its_way(&self, row: u64, column: u32) -> Option<&Typed> {
        self.typed.get(&(row, column))
    }

    pub(crate) fn has_a_source(&self, row: u64, column: u32) -> bool {
        let kept = self.rows.get(&row);
        kept.is_some_and(|row| row.noted.contains(&column))
    }

    pub(crate) fn types(&mut self, row: u64, column: u32, to: String, today: i32) {
        let Some(of) = self.column(column) else {
            return;
        };
        let cell = self.rulebook.read(of, &to, Some(today));
        let typed = Typed {
            to,
            cell,
            landed: None,
        };
        self.typed.insert((row, column), typed);
    }

    /// Reads what was typed by the columns as they are now: a choice may have come that it says.
    fn reads_what_was_typed(&mut self, today: i32) {
        let columns = &self.columns;
        for ((_, column), typed) in &mut self.typed {
            if let Some(of) = columns.iter().find(|of| of.column == *column) {
                typed.cell = self.rulebook.read(of, &typed.to, Some(today));
            }
        }
    }

    /// What was typed there landed in `change`, or changed nothing, unless something else was typed since.
    pub(crate) fn landed(&mut self, row: u64, column: u32, to: &str, change: u64) {
        let Some(typed) = self.typed.get_mut(&(row, column)) else {
            return;
        };
        if typed.to != to {
            return;
        }
        let is_here = self.reading.through >= Some(change);
        match is_here {
            true => {
                self.typed.remove(&(row, column));
            }
            false => typed.landed = Some(change),
        }
    }

    /// What was typed there did not go through.
    pub(crate) fn forgets(&mut self, row: u64, column: u32, to: &str) {
        let is_it = |typed: &&Typed| typed.to == to;
        if self.typed.get(&(row, column)).filter(is_it).is_some() {
            self.typed.remove(&(row, column));
        }
    }

    pub(crate) fn forgets_what_was_typed(&mut self) {
        self.typed.clear();
        self.drafts.clear();
        self.at = None;
        self.asks.search = TextField::default();
    }

    /// Rows begun here got their numbers.
    pub(crate) fn rows_are(&mut self, numbers: &BTreeMap<u64, u64>) {
        let named = numbers.iter().map(|(draft, row)| (*row, *draft));
        self.begun_as.extend(named);
        renumber(&mut self.typed, numbers);
        let lines = self.arranged.lines.iter_mut();
        let in_lines = lines.filter_map(|line| match line {
            Line::Row { row, .. } => Some(row),
            Line::Head(_) | Line::New => None,
        });
        let written = self.at.as_mut().map(|at| &mut at.row);
        let in_order = self.arranged.order.iter_mut();
        let named = self.drafts.iter_mut().chain(in_lines).chain(in_order);
        for row in named.chain(written) {
            *row = numbers.get(row).copied().unwrap_or(*row);
        }
    }

    /// The last line is the row that is begun on it now, over another empty one: the rows may keep their
    /// places until whoever writes in it has left it.
    pub(crate) fn begins(&mut self, draft: u64) {
        self.drafts.push(draft);
        self.arranged.order.push(draft);
        self.arranged.found += 1;
        let n = self.arranged.found;
        self.arranged.lines.pop();
        self.arranged.lines.push(Line::Row { row: draft, n });
        self.arranged.lines.push(Line::New);
    }

    pub(crate) fn drops_drafts(&mut self, drafts: &BTreeSet<u64>) {
        self.drafts.retain(|of| !drafts.contains(of));
        self.typed.retain(|(row, _), _| !drafts.contains(row));
    }

    /// The list draws these of its lines. It asks for its first line alone besides, to measure it.
    pub(crate) fn sees(&mut self, lines: &Range<usize>) {
        if lines.len() > 1 {
            self.seen = lines.clone();
        }
    }

    /// Takes in the rows that changed, and hears of those that somebody other than `me` wrote.
    fn news(&mut self, news: News, me: Option<u64>) {
        let by: BTreeMap<u64, u64> = news.by.into_iter().collect();
        for (row, kept) in news.rows {
            match kept.and_then(|kept| kept.read()) {
                Some(kept) => {
                    let writer = by.get(&kept.changed).filter(|by| Some(**by) != me);
                    if let Some(by) = writer {
                        self.hears_of(row, &kept, *by);
                    }
                    self.rows.insert(row, kept);
                }
                None => {
                    self.rows.remove(&row);
                }
            }
        }
    }

    /// The rows stand as of `through`, so what was typed before it is theirs to say.
    fn is_through(&mut self, through: u64) {
        self.reading.through = Some(through);
        (self.typed).retain(|_, typed| typed.landed.is_none_or(|landed| landed > through));
        let rows = &self.rows;
        self.drafts.retain(|row| !rows.contains_key(row));
    }

    pub(crate) fn starts_at_the_top(&mut self) {
        self.start = Some(Start::Top);
    }

    /// The line a list begins at: a calendar that stands as one at the day it is or the next that has
    /// any, and at the last there was where none is to come.
    fn first_line(&self, today: i32) -> usize {
        let Drawing::Calendar(_) = self.asks.now.drawn else {
            return 0;
        };
        let day = |line: &Line| match line {
            Line::Head(head) => self.arranged.heads.get(*head)?.day(),
            Line::Row { .. } | Line::New => None,
        };
        let lines = self.arranged.lines.iter().enumerate();
        let days: Vec<(usize, i32)> = lines
            .filter_map(|(at, line)| Some((at, day(line)?)))
            .collect();
        let to_come = days.iter().find(|(_, day)| *day >= today);
        to_come.or(days.last()).map_or(0, |(at, _)| *at)
    }

    /// The card of a row, for the arrows to go on from and for its reader to see where it went.
    pub(crate) fn lights_card(&mut self, row: u64) {
        let Some(at) = self.arranged.order.iter().position(|of| *of == row) else {
            return;
        };
        if let Some(stack) = (self.stacks.iter_mut()).find(|stack| stack.of.contains(&at)) {
            stack.lit = at - stack.of.start;
            (stack.scroll).scroll_to_item(stack.lit, ScrollStrategy::Nearest);
        }
    }

    /// The row of a card, by the column of the board it is in and its place there.
    pub(crate) fn card(&self, stack: usize, at: usize) -> Option<u64> {
        let stack = self.stacks.get(stack)?;
        self.arranged.order[stack.of.clone()].get(at).copied()
    }

    pub(crate) fn arrange(&mut self, today: i32) {
        self.is_behind = false;
        let folded = &self.asks.folded;
        let (pick, heads) = (self.asks.now.picks(), self.asks.now.heads());
        let asked = Asked {
            columns: &self.columns,
            gone: &self.gone,
            pick: &pick,
            search: &self.asks.search.text(),
            group: heads.as_ref(),
            folded,
            today,
        };
        let rows = self.rows.keys().map(|row| (*row, self.cells(*row)));
        let mut arranged = arranged(&asked, rows);
        let drafts = self.drafts.iter().enumerate();
        arranged.lines.extend(drafts.map(|(at, row)| Line::Row {
            row: *row,
            n: arranged.found + at + 1,
        }));
        arranged.order.extend(&self.drafts);
        arranged.found += self.drafts.len();
        arranged.lines.push(Line::New);
        self.lit.0 = self.lit.0.min(arranged.lines.len() - 1);
        self.arranged = arranged;
        self.adds_up(today);
        self.stack();
        self.starts(today);
    }

    /// An opened row comes into sight once. Moving through its fields leaves the grid where it is.
    fn starts(&mut self, today: i32) {
        match self.start.take() {
            None => return,
            Some(Start::Row) => return self.starts_at_row(),
            Some(Start::Top) => {}
        }
        let line = self.first_line(today);
        self.lit.0 = line;
        self.scroll.scroll_to_item(line, ScrollStrategy::Top);
        let waits_for_its_day = matches!(self.asks.now.drawn, Drawing::Calendar(_));
        let is_known = self.table().is_some();
        if !is_known | (waits_for_its_day & !self.is_whole()) {
            self.starts_at_the_top();
        }
    }

    fn starts_at_row(&mut self) {
        let Some(row) = self.side.and_then(|side| side.row) else {
            return;
        };
        if !self.rows.contains_key(&row) & !self.is_whole() {
            self.start = Some(Start::Row);
            return;
        }
        if let Some(line) = self.arranged.line_of(row) {
            self.lit.0 = line;
            self.scroll.scroll_to_item(line, ScrollStrategy::Nearest);
        }
    }

    /// Works out anew what the columns come to, over the rows where they stand.
    fn adds_up(&mut self, today: i32) {
        let mut arranged = std::mem::take(&mut self.arranged);
        let sheet = Sheet::of(self.columns.iter().chain(&self.gone), today);
        let cells: Vec<Cow<[Cell]>> = arranged.order.iter().map(|row| self.cells(*row)).collect();
        arranged.adds_up(&sheet, &self.shown(), &cells);
        self.arranged = arranged;
    }

    fn stack(&mut self) {
        let stood = std::mem::take(&mut self.stacks);
        let by = self.asks.now.grouped_by();
        let Some((number, every)) = by.filter(|_| self.asks.now.drawn == Drawing::Board) else {
            return;
        };
        let stands = self.column(number);
        let gone = || self.gone.iter().find(|column| column.column == number);
        if let Some(column) = stands.or_else(gone) {
            let of = (column, every);
            self.stacks = stacks(&self.rulebook, of, stands.is_some(), &self.arranged, stood);
        }
    }
}

fn numbered(names: Names, column: &Column) -> Column {
    let kind = match &column.kind {
        Kind::Calculates { formula, shown } => Kind::Calculates {
            formula: names
                .formula_numbered(formula)
                .unwrap_or_else(|_| formula.clone()),
            shown: shown.clone(),
        },
        kind => kind.clone(),
    };
    Column {
        kind,
        ..column.clone()
    }
}

impl Tables {
    pub(crate) fn read_table(&mut self, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.head,
            ask::Table { table },
            |table| table.and_then(|table| table.read()),
            Self::took_head,
        );
    }

    pub(crate) fn read_table_again(&mut self, cx: &mut Context<Self>) {
        self.open.refused = None;
        self.open.head = Reread::default();
        self.read_table(cx);
        self.read_rows(cx);
        cx.notify();
    }

    fn took_head(&mut self, cx: &mut Context<Self>) {
        let Some(head) = self.open.table().cloned() else {
            return;
        };
        if let Some(past) = &mut self.open.past {
            past.reread(cx);
        }
        let names = Names {
            columns: &head.columns,
            gone: &head.gone,
        };
        let work = |columns: &[Column]| -> Vec<Column> {
            columns.iter().map(|of| numbered(names, of)).collect()
        };
        self.open.columns = work(&head.columns);
        self.open.gone = work(&head.gone);
        self.open.rulebook = Rulebook::of(self.open.columns.iter().chain(&self.open.gone));
        self.open.reads_what_was_typed(self.today);
        self.open.asks.settles(&head);
        self.read_screen(cx);
        self.read_rows(cx);
        self.rearrange(cx);
    }

    pub(crate) fn read_screen_again(&mut self, cx: &mut Context<Self>) {
        self.open.screen.try_anew();
        self.read_screen(cx);
        cx.notify();
    }

    fn read_screen(&mut self, cx: &mut Context<Self>) {
        let is_one = !self.open.asks.now.lists_rows();
        let view = self.open.asks.view.filter(|_| is_one);
        let (Some(table), Some(view)) = (self.route.table(), view) else {
            self.open.screen = Reread::default();
            return;
        };
        cx.stand(
            self,
            |view| &mut view.open.screen,
            ask::Screen { table, view },
            |screen| screen,
            |_, cx| cx.notify(),
        );
    }

    /// Reads the rows that are not here yet: every one of them at first, and then those that changed.
    pub(crate) fn read_rows(&mut self, cx: &mut Context<Self>) {
        let table = self.open.table().filter(|_| self.card.is_a_page());
        let Some((newest, rows)) = table.map(|table| (table.change, table.rows)) else {
            return;
        };
        if self.open.reading.out.is_some() {
            return;
        }
        let empty_at_start = rows == 0 && self.open.reading.began.is_none();
        match self.open.reading.through {
            None if empty_at_start => self.open.is_through(newest),
            None => {
                self.open.reading.began.get_or_insert(newest);
                self.ask_for_rows(None, cx);
            }
            Some(through) if through < newest => self.ask_for_news(through, None, cx),
            Some(_) => {}
        }
    }

    fn ask_for_rows(&mut self, after: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let page = PageRequest::resume(after, ROWS_AT_ONCE);
        let rows = cx.host().query(ask::Whole { table, page });
        self.open.reading.out = Some(cx.land(rows, |view, rows, cx| {
            view.open.reading.out = None;
            match rows {
                Ok(rows) => view.took_rows(rows, cx),
                Err(refused) => view.open.refused = Some(refused),
            }
            cx.notify();
        }));
    }

    fn took_rows(&mut self, rows: PageRows<(u64, abi::open::Open<Row>)>, cx: &mut Context<Self>) {
        let is_the_first = self.open.rows.is_empty();
        let read = rows.items.into_iter();
        let read = read.filter_map(|(row, kept)| Some((row, kept.read()?)));
        self.open.rows.extend(read);
        if let Some(next) = rows.next {
            self.ask_for_rows(Some(next), cx);
            if is_the_first {
                self.rearrange(cx);
            }
            return;
        }
        let began = self.open.reading.began.unwrap_or_default();
        self.open.is_through(began);
        self.rearrange(cx);
        self.read_rows(cx);
    }

    fn ask_for_news(&mut self, since: u64, after: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let Some(table) = self.route.table() else {
            return;
        };
        let page = PageRequest::resume(after, ROWS_AT_ONCE);
        let news = cx.host().query(ask::Since { table, since, page });
        self.open.reading.out = Some(cx.land(news, move |view, news, cx| {
            view.open.reading.out = None;
            match news.map(|news| news.read()) {
                Ok(Some(news)) => view.took_news(since, news, cx),
                Ok(None) => {}
                Err(refused) => view.open.refused = Some(refused),
            }
            cx.notify();
        }));
    }

    fn took_news(&mut self, since: u64, news: News, cx: &mut Context<Self>) {
        let (next, through) = (news.next.clone(), news.through);
        self.open.news(news, self.account);
        if let Some(next) = next {
            return self.ask_for_news(since, Some(next), cx);
        }
        self.open.is_through(through);
        self.hears_anew();
        self.rearrange(cx);
        self.open.lights(cx);
        self.read_rows(cx);
    }

    /// Puts the rows in order anew, or once whoever writes in one has left it: a row that moves as it
    /// is typed takes the cell away from under them. What the columns come to is worked out at once.
    pub(crate) fn rearrange(&mut self, cx: &mut Context<Self>) {
        match self.open.at.is_some() {
            true => {
                self.open.is_behind = true;
                self.open.adds_up(self.today);
            }
            false => self.open.arrange(self.today),
        }
        cx.notify();
    }

    pub(crate) fn catches_up(&mut self) {
        if self.open.is_behind {
            self.open.arrange(self.today);
        }
    }

    pub(crate) fn shows_view(&mut self, view: Option<u64>, cx: &mut Context<Self>) {
        if self.open.asks.view != view {
            self.open.starts_at_the_top();
            self.open.screen = Reread::default();
        }
        self.open.asks.opens(view);
        self.open.at = None;
        if self.open.side.is_some_and(|side| side.row.is_some()) {
            self.open.side = None;
        }
        if let Some(head) = self.open.table().cloned() {
            self.open.asks.settles(&head);
        }
        self.read_screen(cx);
        self.rearrange(cx);
    }

    pub(crate) fn shows_row(&mut self, row: u64, cx: &mut Context<Self>) {
        let is_open = self.open.is_beside(row);
        self.leaves_cell(cx);
        if !is_open {
            let shows = Shows::Fields;
            let row = Some(row);
            self.shows(Some(Side { row, shows }), cx);
            self.open.start = Some(Start::Row);
            self.open.starts(self.today);
        }
    }

    pub(crate) fn shows(&mut self, side: Option<Side>, cx: &mut Context<Self>) {
        self.open.side = side;
        self.open.past = None;
        self.open.at = None;
        let (Some(side), Some(table)) = (side, self.route.table()) else {
            return cx.notify();
        };
        if side.shows == Shows::Past {
            self.open.past = Some(self.past(table, side.row, cx));
        }
        cx.notify();
    }

    fn past(
        &self,
        table: u64,
        row: Option<u64>,
        cx: &mut Context<Self>,
    ) -> view::Paged<Done, Tables> {
        view::Paged::new(
            move |reading, after| {
                let page = PageRequest::resume(after, crate::PAGE);
                let host = reading.host();
                async move {
                    let Some(row) = row else {
                        let asked = None;
                        let changes = host.query(ask::Changes { table, asked, page }).await?;
                        let read = changes.items.iter().filter_map(|change| change.read());
                        let read = read.map(|change| Done {
                            change,
                            was: Vec::new(),
                        });
                        return Ok((read.collect(), changes.next));
                    };
                    let changes = host.query(ask::RowChanges { table, row, page }).await?;
                    let read = changes.items.iter().filter_map(|of| {
                        let of = of.read()?;
                        let change = of.change.read()?;
                        Some(Done {
                            change,
                            was: of.was,
                        })
                    });
                    Ok((read.collect(), changes.next))
                }
            },
            |view| view.open.past.as_mut(),
            cx,
        )
    }
}
