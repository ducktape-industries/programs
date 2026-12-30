//! The table that is open, held on the reader's device: what its head says, every row of it, what was
//! typed and is still on its way, and what all of that comes to on the screen. The rows are read once,
//! and then only the ones that changed.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use tables_contract::pick::Names;
use tables_contract::sheet;
use tables_contract::{Cell, Column, Kind, PageRequest, PageRows, Row, Table, ask};
use tables_contract::{Change, News, Read};
use view::host::Error;
use view::prelude::*;

use crate::Tables;
use crate::arranged::{Arranged, Asked, Line, arranged};
use crate::asks::Asks;
use crate::at::At;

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
    #[serde(skip)]
    pub(crate) arranged: Arranged,
    #[serde(skip)]
    is_behind: bool,
    #[serde(skip)]
    pub(crate) at: Option<At>,
    /// The line and the cell of it that the arrows are on where no cell is being written.
    #[serde(skip)]
    pub(crate) lit: (usize, usize),
    #[serde(skip)]
    pub(crate) scroll: UniformListScrollHandle,
    #[serde(skip)]
    pub(crate) side: Option<Side>,
    /// A width that is being dragged.
    #[serde(skip)]
    pub(crate) dragged: Option<(u32, f32)>,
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

    /// What a row's elements are named by, the same before and after it got its number.
    pub(crate) fn named_by(&self, row: u64) -> u64 {
        self.begun_as.get(&row).copied().unwrap_or(row)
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
        let cell = sheet::read(of, &to, Some(today));
        let typed = Typed {
            to,
            cell,
            landed: None,
        };
        self.typed.insert((row, column), typed);
    }

    /// What was typed there landed in `change`, or changed nothing, unless something else was typed since.
    pub(crate) fn landed(&mut self, row: u64, column: u32, to: &str, change: u64) {
        let row = self.numbered(row);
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

    fn numbered(&self, row: u64) -> u64 {
        let named = self.begun_as.iter().find(|(_, draft)| **draft == row);
        named.map_or(row, |(row, _)| *row)
    }

    /// A row begun here got its number.
    pub(crate) fn row_is(&mut self, draft: u64, row: u64) {
        self.begun_as.insert(row, draft);
        let columns: Vec<u32> = (self.typed.range((draft, 0)..=(draft, u32::MAX)))
            .map(|((_, column), _)| *column)
            .collect();
        for column in columns {
            if let Some(typed) = self.typed.remove(&(draft, column)) {
                self.typed.insert((row, column), typed);
            }
        }
        for of in &mut self.drafts {
            if *of == draft {
                *of = row;
            }
        }
        let mut lines = self.arranged.lines.iter_mut();
        let begun = lines.find_map(|line| match line {
            Line::Row { row: of, .. } => Some(of).filter(|of| **of == draft),
            _ => None,
        });
        if let Some(of) = begun {
            *of = row;
        }
        if let Some(at) = self.at.as_mut().filter(|at| at.row == draft) {
            at.row = row;
        }
    }

    /// The last line is the row that is begun on it now, over another empty one: the rows may keep their
    /// places until whoever writes in it has left it.
    pub(crate) fn begins(&mut self, draft: u64) {
        self.drafts.push(draft);
        self.arranged.found += 1;
        let n = self.arranged.found;
        self.arranged.lines.pop();
        self.arranged.lines.push(Line::Row { row: draft, n });
        self.arranged.lines.push(Line::New);
    }

    pub(crate) fn drops_draft(&mut self, draft: u64) {
        self.drafts.retain(|of| *of != draft);
        self.typed.retain(|(row, _), _| *row != draft);
    }

    fn news(&mut self, news: News) {
        for (row, kept) in news.rows {
            match kept.and_then(|kept| kept.read()) {
                Some(kept) => {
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
        self.lit.0 = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub(crate) fn arrange(&mut self, today: i32) {
        self.is_behind = false;
        let folded = &self.asks.folded;
        let asked = Asked {
            columns: &self.columns,
            gone: &self.gone,
            shown: &self.shown(),
            pick: &self.asks.now.pick,
            search: &self.asks.search.text(),
            group: self.asks.now.group.as_ref(),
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
        arranged.found += self.drafts.len();
        arranged.lines.push(Line::New);
        self.lit.0 = self.lit.0.min(arranged.lines.len() - 1);
        self.arranged = arranged;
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
        self.open.asks.settles(&head);
        self.read_rows(cx);
        self.rearrange(cx);
    }

    /// Reads the rows that are not here yet: every one of them at first, and then those that changed.
    pub(crate) fn read_rows(&mut self, cx: &mut Context<Self>) {
        let table = self.open.table().filter(|_| self.card.is_a_page());
        let Some(newest) = table.map(|table| table.change) else {
            return;
        };
        if self.open.reading.out.is_some() {
            return;
        }
        match self.open.reading.through {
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
        self.open.news(news);
        if let Some(next) = next {
            return self.ask_for_news(since, Some(next), cx);
        }
        self.open.is_through(through);
        self.rearrange(cx);
        self.read_rows(cx);
    }

    /// Puts the rows in order anew, or once whoever writes in one has left it: a row that moves as it
    /// is typed takes the cell away from under them.
    pub(crate) fn rearrange(&mut self, cx: &mut Context<Self>) {
        match self.open.at.is_some() {
            true => self.open.is_behind = true,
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
        }
        self.open.asks.opens(view);
        self.open.at = None;
        if self.open.side.is_some_and(|side| side.row.is_some()) {
            self.open.side = None;
        }
        if let Some(head) = self.open.table().cloned() {
            self.open.asks.settles(&head);
        }
        self.rearrange(cx);
    }

    pub(crate) fn shows_row(&mut self, row: u64, cx: &mut Context<Self>) {
        let is_open = self.open.side.is_some_and(|side| side.row == Some(row));
        if !is_open {
            let shows = Shows::Fields;
            let row = Some(row);
            self.shows(Some(Side { row, shows }), cx);
        }
        self.leaves_cell(cx);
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
