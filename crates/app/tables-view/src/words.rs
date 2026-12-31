//! What the tables view says of a column, a filter and a change, beside the sentences of its `pack/`.
use tables_contract::day::{Date, DayOrder, Span};
use tables_contract::{Column, Every, Kind, Made, Test, Total, What};
use view::design;
use view::prelude::SharedString;

use crate::file::Note;
use crate::form::KindIs;

pub(crate) fn account(number: u64, name: Option<&str>) -> String {
    name.map_or_else(|| say!(account_number, number), str::to_owned)
}

pub(crate) fn kind(kind: KindIs) -> &'static str {
    match kind {
        KindIs::Text => say!(kind_text),
        KindIs::Number => say!(kind_number),
        KindIs::Percent => say!(kind_percent),
        KindIs::Money => say!(kind_money),
        KindIs::Date => say!(kind_date),
        KindIs::Time => say!(kind_time),
        KindIs::YesNo => say!(kind_yes_no),
        KindIs::Choice => say!(kind_choice),
        KindIs::Person => say!(kind_person),
        KindIs::File => say!(kind_file),
        KindIs::Link => say!(kind_link),
        KindIs::Calculates => say!(kind_calculates),
    }
}

pub(crate) fn kind_icon(kind: &KindIs) -> &'static str {
    match kind {
        KindIs::Text => "type",
        KindIs::Number => "hash",
        KindIs::Percent => "percent",
        KindIs::Money => "banknote",
        KindIs::Date => "calendar",
        KindIs::Time => "clock",
        KindIs::YesNo => "square-check",
        KindIs::Choice => "circle-chevron-down",
        KindIs::Person => "user",
        KindIs::File => "file",
        KindIs::Link => "link",
        KindIs::Calculates => "sigma",
    }
}

/// The icon of a kind somebody made: its own, or that of what its cells are kept as.
pub(crate) fn made_icon(made: &Made) -> SharedString {
    let own = made.icon.clone().filter(|icon| !icon.is_empty());
    match own {
        Some(own) => own.into(),
        None => kind_icon(&KindIs::of(&made.kind)).into(),
    }
}

pub(crate) fn column_icon(column: &Column) -> SharedString {
    match column.made() {
        Some(made) => made_icon(&made),
        None => kind_icon(&KindIs::of(&column.kind)).into(),
    }
}

/// What a kind that takes only some words could not read, as in "6 cells aren't dates".
pub(crate) fn unread(kind: &Kind, column: &str, count: u64, like: &str) -> String {
    let (column, like) = (column.to_owned(), like.to_owned());
    match KindIs::of(kind) {
        KindIs::Date => say!(cells_are_no_dates, count, column, like),
        KindIs::Time => say!(cells_are_no_times, count, column, like),
        KindIs::Person => say!(cells_are_nobody, count, column, like),
        KindIs::Link | KindIs::File => say!(cells_are_no_links, count, column, like),
        _ => say!(cells_are_no_numbers, count, column, like),
    }
}

pub(crate) fn order(order: DayOrder) -> &'static str {
    match order {
        DayOrder::DayFirst => say!(day_first),
        DayOrder::MonthFirst => say!(month_first),
    }
}

pub(crate) fn every(every: Every) -> &'static str {
    match every {
        Every::Day => say!(by_day),
        Every::Week => say!(by_week),
        Every::Month => say!(by_month),
        Every::Quarter => say!(by_quarter),
        Every::Year => say!(by_year),
    }
}

pub(crate) fn total(total: Total) -> &'static str {
    match total {
        Total::None => say!(total_none),
        Total::Sum => say!(total_sum),
        Total::Average => say!(total_average),
        Total::Lowest => say!(total_lowest),
        Total::Highest => say!(total_highest),
        Total::Filled => say!(total_filled),
        Total::Different => say!(total_different),
    }
}

fn counts(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Number { .. } | Kind::Percent { .. } | Kind::Money { .. } | Kind::Calculates { .. }
    )
}

/// Whether numbers stand under each other at the right. Those drawn as something else, such as dots, do
/// not.
pub(crate) fn stands_right(column: &Column) -> bool {
    let is_drawn_otherwise = column.made().is_some_and(|made| made.shows.is_some());
    counts(&column.kind) & !is_drawn_otherwise
}

/// Whether the first sort of a column puts the largest or the latest first.
pub(crate) fn begins_with_the_largest(kind: &Kind) -> bool {
    counts(kind) | matches!(kind, Kind::Date { .. } | Kind::YesNo)
}

/// How a column is said to be sorted, up and down.
pub(crate) fn sort_ways(kind: &Kind) -> (&'static str, &'static str) {
    match kind {
        Kind::Date { .. } | Kind::Time => (say!(oldest_first), say!(newest_first)),
        kind if counts(kind) => (say!(low_to_high), say!(high_to_low)),
        _ => (say!(a_to_z), say!(z_to_a)),
    }
}

/// How a column is sorted, as in "Spent, high to low".
pub(crate) fn sorted(column: &Column, down: bool) -> String {
    let name = &column.name;
    match (&column.kind, down) {
        (Kind::Date { .. } | Kind::Time, false) => say!(sorted_oldest_first, column = name.clone()),
        (Kind::Date { .. } | Kind::Time, true) => say!(sorted_newest_first, column = name.clone()),
        (kind, false) if counts(kind) => say!(sorted_low_to_high, column = name.clone()),
        (kind, true) if counts(kind) => say!(sorted_high_to_low, column = name.clone()),
        (_, false) => say!(sorted_a_to_z, column = name.clone()),
        (_, true) => say!(sorted_z_to_a, column = name.clone()),
    }
}

pub(crate) fn test(kind: &Kind, test: Test) -> &'static str {
    let is_a_date = matches!(kind, Kind::Date { .. });
    match (test, is_a_date) {
        (Test::Is, _) => say!(test_is),
        (Test::IsNot, _) => say!(test_is_not),
        (Test::Has, _) => say!(test_has),
        (Test::HasNot, _) => say!(test_has_not),
        (Test::Below, true) => say!(test_before),
        (Test::Below, false) => say!(test_below),
        (Test::AtMost, true) => say!(test_until),
        (Test::AtMost, false) => say!(test_at_most),
        (Test::Above, true) => say!(test_after),
        (Test::Above, false) => say!(test_above),
        (Test::AtLeast, true) => say!(test_since),
        (Test::AtLeast, false) => say!(test_at_least),
        (Test::Empty, _) => say!(test_empty),
        (Test::NotFound, _) => say!(test_not_found),
        (Test::Filled, _) => say!(test_filled),
        (Test::Unread, _) => say!(test_unread),
    }
}

/// A filter as a sentence says it: "City is Auckland".
pub(crate) fn filter(column: &Column, of: Test, values: &[String]) -> String {
    let name = column.name.clone();
    let values = any_of(values);
    let is_a_date = matches!(column.kind, Kind::Date { .. });
    match (of, is_a_date) {
        (Test::Is, _) => say!(passes_is, name, values),
        (Test::IsNot, _) => say!(passes_is_not, name, values),
        (Test::Has, _) => say!(passes_has, name, values),
        (Test::HasNot, _) => say!(passes_has_not, name, values),
        (Test::Below, true) => say!(passes_before, name, values),
        (Test::Below, false) => say!(passes_below, name, values),
        (Test::AtMost, true) => say!(passes_until, name, values),
        (Test::AtMost, false) => say!(passes_at_most, name, values),
        (Test::Above, true) => say!(passes_after, name, values),
        (Test::Above, false) => say!(passes_above, name, values),
        (Test::AtLeast, true) => say!(passes_since, name, values),
        (Test::AtLeast, false) => say!(passes_at_least, name, values),
        (Test::Empty, _) => say!(passes_empty, name),
        (Test::NotFound, _) => say!(passes_not_found, name),
        (Test::Filled, _) => say!(passes_filled, name),
        (Test::Unread, _) => say!(passes_unread, name),
    }
}

/// "Quiet, Lost or Trial": any one of them passes.
fn any_of(values: &[String]) -> String {
    match values {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => {
            let first = first.join(", ");
            say!(any_of, first, last = last.clone())
        }
    }
}

/// What is said beside a column of a file.
pub(crate) fn note(note: &Note) -> String {
    match note {
        Note::Nothing => String::new(),
        Note::NoTwoTheSame => say!(no_two_the_same).to_owned(),
        Note::Different(count) => say!(different_ones, count = *count),
        Note::AllHere(count) => say!(all_are_here, count = *count),
        Note::In(currency) => say!(in_currency, currency = currency.clone()),
        Note::Typed(order) => self::order(*order).to_owned(),
        Note::Calculates(formula) => formula.clone(),
    }
}

pub(crate) fn day(day: i32) -> String {
    let date = Date::of(day);
    design::day_of(date.year.into(), date.month.into(), date.day.into())
}

/// `February 2027`.
pub(crate) fn month(year: i32, month: u32) -> String {
    let year = year.to_string();
    match month {
        1 => say!(january_of, year),
        2 => say!(february_of, year),
        3 => say!(march_of, year),
        4 => say!(april_of, year),
        5 => say!(may_of, year),
        6 => say!(june_of, year),
        7 => say!(july_of, year),
        8 => say!(august_of, year),
        9 => say!(september_of, year),
        10 => say!(october_of, year),
        11 => say!(november_of, year),
        _ => say!(december_of, year),
    }
}

/// The days of a week over a calendar, from the Monday.
pub(crate) fn weekdays() -> [&'static str; 7] {
    [
        say!(monday),
        say!(tuesday),
        say!(wednesday),
        say!(thursday),
        say!(friday),
        say!(saturday),
        say!(sunday),
    ]
}

/// The span that rows put together by a date have in common, by its first day.
pub(crate) fn days(first: i32, every: Option<Every>) -> String {
    let Date { year, month, .. } = Date::of(first);
    match every {
        None | Some(Every::Day) => day(first),
        Some(Every::Week) => say!(week_from, day = day(first)),
        Some(Every::Month) => self::month(year, month),
        Some(Every::Quarter) => {
            let quarter = u64::from((month - 1) / 3 + 1);
            say!(quarter_of, quarter, year = year.to_string())
        }
        Some(Every::Year) => year.to_string(),
    }
}

/// The days a date of a filter stands for: `2026-08` is a month and `today-30` a day.
pub(crate) fn span(typed: &str, order: DayOrder, today: i32) -> String {
    let is_relative = ["today", "week", "month", "quarter", "year"]
        .iter()
        .any(|word| typed.trim().to_lowercase().starts_with(word));
    match Span::read(typed, order, Some(today)) {
        Some(span) if span.first == span.last && !is_relative => day(span.first),
        _ => typed.to_owned(),
    }
}

/// What a change did, after the name of whoever made it.
pub(crate) fn what(what: &What) -> String {
    match what {
        What::Made => say!(made_the_table).to_owned(),
        What::Named { name, .. } => say!(named_the_table, name = name.clone()),
        What::Added { rows, .. } => say!(added_rows, rows = *rows),
        What::Wrote { rows, cells } => say!(wrote_cells, cells = *cells, rows = *rows),
        What::Deleted { rows } => say!(deleted_rows, rows = *rows),
        What::ColumnMade { name, .. } => say!(made_column, name = name.clone()),
        What::ColumnChanged { name, .. } => say!(changed_column, name = name.clone()),
        What::ColumnRemoved { name, .. } => say!(took_column_off, name = name.clone()),
        What::ViewSaved { name, .. } => say!(saved_view, name = name.clone()),
        What::ViewRemoved { name, .. } => say!(took_view_off, name = name.clone()),
        What::TookBack { .. } => say!(took_something_back).to_owned(),
        What::Removed => say!(took_the_table_off).to_owned(),
    }
}
