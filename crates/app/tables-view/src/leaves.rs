//! A table on its way out, as a file on the reader's own device: the rows that are shown or all of them,
//! as a spreadsheet whose formulas still work, or as plain values.
use std::borrow::Cow;

use table_files::{Holds, Said, Shows as Wears};
use tables_contract::formula::Formula;
use tables_contract::sheet::{self, Line, Sheet};
use tables_contract::{Cell, Column, Kind, Shown};
use view::methods::{FileSaveBytes, SaveBytes};
use view::prelude::*;

use crate::Tables;
use crate::arranged::places;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum As {
    /// The rows and columns that are shown.
    Excel,
    ExcelWhole,
    Csv,
}

/// 1 January 1900, counted from 1970. A day before it is words there.
const FIRST_OF_EXCEL: i32 = -25_567;

/// How a column is drawn there: as its kind says, and one of days or of a formula by what most of it holds.
fn wears(kind: &Kind, held: &[&Holds]) -> Wears {
    let many = |is: fn(&Holds) -> bool| held.iter().filter(|holds| is(holds)).count();
    let days = match many(|holds| matches!(holds, Holds::Day(_, Some(_)))) {
        0 => Wears::Day,
        _ => Wears::DayAndTime,
    };
    let numbers = many(|holds| matches!(holds, Holds::Number(_)));
    let has_days = many(|holds| matches!(holds, Holds::Day(..))) > numbers;
    let has_times = many(|holds| matches!(holds, Holds::Time(_))) > numbers;
    let money = |code: &str| Wears::Money(code.to_owned(), sheet::currency(code).1);
    match kind {
        Kind::Number { places } => Wears::Number(*places),
        Kind::Percent { places } => Wears::Percent(*places),
        Kind::Money { currency } => money(currency),
        Kind::Calculates { shown, .. } => match shown {
            Some(Shown::Number { places }) => Wears::Number(*places),
            Some(Shown::Percent { places }) => Wears::Percent(*places),
            Some(Shown::Money { currency }) => money(currency),
            None if has_days => days,
            None if has_times => Wears::Time,
            None => Wears::Number(places(kind)),
        },
        Kind::Date { .. } => days,
        Kind::Time => Wears::Time,
        _ => Wears::Plain,
    }
}

impl Tables {
    pub(crate) fn saves_a_file(&mut self, what: As, cx: &mut Context<Self>) {
        let Some(table) = self.open.table() else {
            return;
        };
        let name = match what {
            As::Csv => format!("{}.csv", table.name),
            As::Excel | As::ExcelWhole => format!("{}.xlsx", table.name),
        };
        let bytes = self.written(what, &table.name.clone());
        let saved = cx.host().ask::<FileSaveBytes>(SaveBytes {
            name: name.clone(),
            bytes,
        });
        cx.land(saved, move |view, saved, cx| {
            match saved {
                Ok(true) => view.says(say!(name_is_saved, name), None),
                Ok(false) => {}
                Err(refused) => view.refuses(design::sentence(&refused)),
            }
            cx.notify();
        })
        .detach();
    }

    /// The bytes of a table as a file.
    pub(crate) fn written(&self, what: As, name: &str) -> Vec<u8> {
        let open = &self.open;
        let columns: Vec<&Column> = match what {
            As::ExcelWhole => open.columns.iter().collect(),
            As::Excel | As::Csv => open.shown(),
        };
        let rows: Vec<u64> = match what {
            As::ExcelWhole => open.rows.keys().copied().collect(),
            As::Excel | As::Csv => {
                let rows = open.arranged.rows();
                rows.filter(|row| open.rows.contains_key(row)).collect()
            }
        };
        let sheet = Sheet::of(open.columns.iter().chain(&open.gone), self.today);
        if what == As::Csv {
            let head = columns.iter().map(|column| column.name.clone()).collect();
            let lines = rows.into_iter().map(|row| {
                let cells = open.cells(row);
                let line = sheet.line(&cells);
                let said = columns.iter().map(|column| self.plain(column, &line));
                said.collect()
            });
            return table_files::csv(std::iter::once(head).chain(lines));
        }
        let formulas: Vec<Option<String>> = (columns.iter())
            .map(|column| formula_among(column, &columns))
            .collect();
        let rows: Vec<Vec<Said>> = (rows.into_iter())
            .map(|row| {
                let cells = open.cells(row);
                let line = sheet.line(&cells);
                let said = columns.iter().zip(&formulas).map(|(column, formula)| Said {
                    holds: self.holds(column, &line),
                    formula: formula.clone(),
                });
                said.collect()
            })
            .collect();
        let heads = columns.iter().enumerate().map(|(at, column)| {
            let held = rows.iter().filter_map(|row| row.get(at));
            let held: Vec<&Holds> = held.map(|said| &said.holds).collect();
            table_files::Column {
                name: column.name.clone(),
                wears: wears(&column.kind, &held),
            }
        });
        let heads: Vec<table_files::Column> = heads.collect();
        table_files::excel(name, &heads, &rows)
    }

    fn plain(&self, column: &Column, line: &Line) -> String {
        match line.settled(column.column).as_ref() {
            Cell::Person(account) => self.named(*account),
            _ => line.text(column.column),
        }
    }

    fn holds(&self, column: &Column, line: &Line) -> Holds {
        let cell = match line.cell(column.column) {
            Ok(cell) => cell,
            Err(fault) => Cow::Owned(Cell::Text(fault.code().to_owned())),
        };
        match cell.as_ref() {
            Cell::Empty | Cell::Missing(_) => Holds::Nothing,
            Cell::Number(number) => Holds::Number(number.to_string()),
            Cell::Day(day) if day.day < FIRST_OF_EXCEL => Holds::Text(day.to_string()),
            Cell::Day(day) => Holds::Day(day.day, day.at),
            Cell::Time(at) => Holds::Time(*at),
            Cell::Yes(yes) => Holds::Yes(*yes),
            Cell::Person(account) => Holds::Text(self.named(*account)),
            cell => Holds::Text(sheet::text(column, cell)),
        }
    }
}

/// A formula by the places of the columns that go along, and none where it reads one that doesn't.
fn formula_among(column: &Column, columns: &[&Column]) -> Option<String> {
    let Kind::Calculates { formula, .. } = &column.kind else {
        return None;
    };
    let formula = Formula::read(formula, &sheet::numbered).ok()?;
    let place = |number: u32| columns.iter().position(|of| of.column == number);
    let mut seen = Vec::new();
    formula.reads(&mut seen);
    let has_them_all = seen.iter().all(|number| place(*number).is_some());
    let written = |number| format!("{{#{}}}", place(number).unwrap_or_default() + 1);
    has_them_all.then(|| formula.written(&written))
}
