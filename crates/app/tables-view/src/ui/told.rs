//! What a row says where it stands without its columns: its name, an amount beside it and the rest of it.
use tables_contract::sheet::Line as Worked;
use tables_contract::{Column, Kind};

use super::in_words;
use crate::{Tables, words};

pub(super) struct Told {
    pub(super) name: String,
    pub(super) amount: String,
    /// What the other columns say that say anything, but for what the head over the row says already.
    pub(super) rest: Vec<String>,
}

impl Told {
    /// All of it, as it is read out.
    pub(super) fn aloud(&self) -> String {
        let said = [&self.name, &self.amount].into_iter().chain(&self.rest);
        let said: Vec<&str> = said
            .map(String::as_str)
            .filter(|said| !said.is_empty())
            .collect();
        said.join(", ")
    }
}

/// The column whose amount stands beside what a row is called.
fn amount<'c>(columns: &[&'c Column]) -> Option<&'c Column> {
    let after = columns.iter().skip(1);
    let money = after
        .clone()
        .find(|column| matches!(column.kind, Kind::Money { .. }));
    let counts = after
        .clone()
        .find(|column| words::stands_right(&column.kind));
    money.or(counts).copied()
}

pub(super) fn told(view: &Tables, row: u64, worked: &Worked) -> Told {
    let columns = view.open.shown();
    let beside = amount(&columns);
    let says = |column: &Column| in_words(view, column, &worked.settled(column.column));
    let name = columns.first().map(|column| says(column));
    let name = name.filter(|name| !name.trim().is_empty());
    let amount = beside.map(&says).unwrap_or_default();
    let rest = columns.iter().skip(1);
    let rest = rest.filter(|column| beside.is_none_or(|of| of.column != column.column));
    let head = view.open.asks.now.headed_by();
    let head = head.filter(|(_, every)| every.is_none());
    let head = head.map(|(column, _)| column);
    let is_said = |column: &Column| {
        let has_more = matches!(column.kind, Kind::Date { .. });
        (Some(column.column) == head) & !has_more
    };
    let rest = rest
        .filter(|column| !is_said(column))
        .map(|column| says(column));
    Told {
        name: name.unwrap_or_else(|| say!(row_number, row)),
        amount,
        rest: rest.filter(|said| !said.is_empty()).collect(),
    }
}
