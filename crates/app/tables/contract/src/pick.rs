//! Which rows somebody asks for, in which order, put together by what, and what they come to.
use std::borrow::Cow;
use std::cmp::Ordering;

use crate::day::{Date, Day, Span};
use crate::formula::{Formula, holds};
use crate::model::{
    Cell, Column, Drawn, Every, Filter, Group, Kind, Pick, Sort, Test, Total, View,
};
use crate::number::Number;
use crate::sheet::{Line, Sheet, column_of, shown_number, text};

/// The columns that names are looked up among: those that stand, and the removed ones by number.
#[derive(Clone, Copy)]
pub struct Names<'c> {
    pub columns: &'c [Column],
    pub gone: &'c [Column],
}

impl<'c> Names<'c> {
    /// A column to read, a removed one too where it is asked for by number.
    pub fn find(&self, named: &str) -> Result<&'c Column, String> {
        column_of(self.columns, self.gone, named).ok_or_else(|| self.there_is_no(named))
    }

    /// A column to write or change.
    pub fn standing(&self, named: &str) -> Result<&'c Column, String> {
        match (self.find(named)?, column_of(self.columns, &[], named)) {
            (_, Some(column)) => Ok(column),
            (gone, None) => Err(format!(
                "column {named} was removed, called {}: take_back with the change that removed it, which changes lists, brings it back",
                gone.name
            )),
        }
    }

    /// Whether a column other than `own` is found by a name already.
    pub fn is_taken(&self, name: &str, own: Option<u32>) -> bool {
        self.find(name).is_ok_and(|other| Some(other.column) != own)
    }

    fn there_is_no(&self, named: &str) -> String {
        let has: Vec<&str> = (self.columns.iter())
            .map(|column| column.name.as_str())
            .collect();
        let has = has.join(", ");
        format!("there is no column {named} in this table: it has {has}")
    }

    /// As it is kept: by the column's number, which stays when it is called otherwise.
    pub fn numbered(&self, named: &str) -> Result<String, String> {
        Ok(format!("#{}", self.find(named)?.column))
    }

    /// As people read it.
    pub fn named(&self, numbered: &str) -> String {
        let column = column_of(self.columns, &[], numbered);
        let is_plain = |column: &&Column| {
            let reads_as_a_number = crate::sheet::numbered(&column.name).is_some();
            !(reads_as_a_number | column.name.contains('}'))
        };
        match column.filter(is_plain) {
            Some(column) => column.name.clone(),
            None => numbered.to_owned(),
        }
    }

    pub fn formula_numbered(&self, written: &str) -> Result<String, String> {
        let number = |name: &str| self.find(name).ok().map(|column| column.column);
        let formula = Formula::read(written, &number)?;
        Ok(formula.written(&|number| format!("{{#{number}}}")))
    }

    pub fn formula_named(&self, numbered: &str) -> String {
        match Formula::read(numbered, &crate::sheet::numbered) {
            Ok(formula) => formula.written(&|number| {
                let numbered = format!("#{number}");
                format!("{{{}}}", self.named(&numbered))
            }),
            Err(_) => numbered.to_owned(),
        }
    }

    pub fn pick_numbered(&self, pick: &Pick) -> Result<Pick, String> {
        let filter = |filter: &Filter| {
            Ok(Filter {
                column: self.numbered(&filter.column)?,
                ..filter.clone()
            })
        };
        let sort = |sort: &Sort| {
            Ok(Sort {
                column: self.numbered(&sort.column)?,
                down: sort.down,
            })
        };
        Ok(Pick {
            filters: each(&pick.filters, filter)?,
            formula: filled(&pick.formula)
                .map(|formula| self.formula_numbered(formula))
                .transpose()?,
            search: filled(&pick.search).map(str::to_owned),
            sorts: each(&pick.sorts, sort)?,
        })
    }

    pub fn pick_named(&self, pick: &Pick) -> Pick {
        let filters = pick.filters.iter().flatten().map(|filter| Filter {
            column: self.named(&filter.column),
            ..filter.clone()
        });
        let sorts = pick.sorts.iter().flatten().map(|sort| Sort {
            column: self.named(&sort.column),
            down: sort.down,
        });
        Pick {
            filters: some(filters.collect()),
            formula: (pick.formula.as_deref()).map(|formula| self.formula_named(formula)),
            search: pick.search.clone(),
            sorts: some(sorts.collect()),
        }
    }

    pub fn drawn_numbered(&self, drawn: Drawn) -> Result<Drawn, String> {
        Ok(match drawn {
            Drawn::Calendar { by } => Drawn::Calendar {
                by: self.numbered(&by)?,
            },
            drawn => drawn,
        })
    }

    pub fn view_named(&self, view: &View) -> View {
        let drawn = match view.drawn.read() {
            Some(Drawn::Calendar { by }) => Drawn::Calendar {
                by: self.named(&by),
            }
            .into(),
            _ => view.drawn.clone(),
        };
        View {
            pick: self.pick_named(&view.pick),
            group: view.group.as_ref().map(|group| Group {
                column: self.named(&group.column),
                every: group.every,
            }),
            columns: view.columns.iter().map(|one| self.named(one)).collect(),
            drawn,
            ..view.clone()
        }
    }

    pub fn kind_named(&self, kind: &Kind) -> Kind {
        match kind {
            Kind::Calculates { formula, shown } => Kind::Calculates {
                formula: self.formula_named(formula),
                shown: shown.clone(),
            },
            kind => kind.clone(),
        }
    }
}

fn some<T>(rows: Vec<T>) -> Option<Vec<T>> {
    (!rows.is_empty()).then_some(rows)
}

fn each<T>(
    asked: &Option<Vec<T>>,
    one: impl Fn(&T) -> Result<T, String>,
) -> Result<Option<Vec<T>>, String> {
    let turned: Result<Vec<T>, String> = asked.iter().flatten().map(one).collect();
    Ok(some(turned?))
}

fn filled(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.trim().is_empty())
}

enum Wanted {
    Cell(Cell),
    Span(Span),
}

struct Tested {
    column: u32,
    test: Test,
    wanted: Vec<Wanted>,
    words: Vec<String>,
}

/// A pick whose names were looked up, for one sheet.
#[derive(Default)]
pub struct Picked {
    tests: Vec<Tested>,
    formulas: Vec<Formula>,
    words: Vec<String>,
    /// The columns words are looked for in.
    among: Vec<u32>,
    pub sorts: Vec<(u32, bool)>,
}

impl Sheet<'_> {
    /// Rows have to pass each of `picks`. The sorts of the first that has any count.
    pub fn picked(&self, names: Names, picks: &[&Pick]) -> Result<Picked, String> {
        let mut picked = Picked {
            among: names.columns.iter().map(|column| column.column).collect(),
            ..Picked::default()
        };
        for pick in picks {
            for filter in pick.filters.iter().flatten() {
                picked.tests.push(self.tested(names, filter)?);
            }
            if let Some(formula) = filled(&pick.formula) {
                let number = |name: &str| names.find(name).ok().map(|column| column.column);
                picked.formulas.push(Formula::read(formula, &number)?);
            }
            picked
                .words
                .extend(filled(&pick.search).map(str::to_lowercase));
            if picked.sorts.is_empty() {
                for sort in pick.sorts.iter().flatten() {
                    let column = names.find(&sort.column)?.column;
                    picked.sorts.push((column, sort.down.unwrap_or(false)));
                }
            }
        }
        Ok(picked)
    }

    fn tested(&self, names: Names, filter: &Filter) -> Result<Tested, String> {
        let column = names.find(&filter.column)?;
        let values = filter.values.as_deref().unwrap_or_default();
        let needs_a_value = !matches!(
            filter.test,
            Test::Empty | Test::Filled | Test::Unread | Test::NotFound
        );
        let lacks_one = needs_a_value & values.is_empty();
        if lacks_one {
            return Err(format!(
                "the filter on {} says no value to compare with: values lists them",
                column.name
            ));
        }
        let wanted = values.iter().map(|value| {
            let span = match &column.kind {
                Kind::Date { order } => {
                    Span::read(value, order.unwrap_or_default(), Some(self.today))
                }
                _ => None,
            };
            match span {
                Some(span) => Wanted::Span(span),
                None => Wanted::Cell(self.compared_with(column, value)),
            }
        });
        Ok(Tested {
            column: column.column,
            test: filter.test,
            wanted: wanted.collect(),
            words: values.iter().map(|value| value.to_lowercase()).collect(),
        })
    }

    fn compared_with(&self, column: &Column, value: &str) -> Cell {
        if !matches!(column.kind, Kind::Calculates { .. }) {
            return (self.rulebook).compared_with(column, value, Some(self.today));
        }
        let order = crate::day::DayOrder::DayFirst;
        let number = || crate::sheet::shown_as_number(column, value).map(Cell::Number);
        let day = || Day::read(value, order, Some(self.today)).map(Cell::Day);
        let yes = || match value.to_lowercase().as_str() {
            "yes" => Some(Cell::Yes(true)),
            "no" => Some(Cell::Yes(false)),
            _ => None,
        };
        let read = number().or_else(day).or_else(yes);
        read.unwrap_or_else(|| match value.is_empty() {
            true => Cell::Empty,
            false => Cell::Text(value.to_owned()),
        })
    }

    /// Whether a row is among those asked for.
    pub fn takes(&self, picked: &Picked, line: &Line) -> bool {
        let passes = picked.tests.iter().all(|test| self.passes(test, line));
        if !passes {
            return false;
        }
        let holds = (picked.formulas.iter()).all(|formula| line.holds(formula));
        if !holds {
            return false;
        }
        (picked.words.iter()).all(|words| {
            let mut said = picked.among.iter().map(|column| line.text(*column));
            said.any(|said| said.to_lowercase().contains(words))
        })
    }

    fn passes(&self, tested: &Tested, line: &Line) -> bool {
        let Some(column) = self.column(tested.column) else {
            return false;
        };
        let cell = line.settled(tested.column);
        let is_empty = is_empty(&cell);
        let is_not_found = matches!(cell.as_ref(), Cell::Missing(_));
        let has = || {
            let said = text(column, &cell).to_lowercase();
            tested.words.iter().any(|word| said.contains(word))
        };
        let any = |holds: &dyn Fn(Ordering) -> bool| {
            !is_empty
                & (tested.wanted.iter()).any(|wanted| match self.beside(column, &cell, wanted) {
                    Some(order) => holds(order),
                    None => false,
                })
        };
        let is = || {
            let wants_nothing =
                (tested.wanted.iter()).any(|wanted| matches!(wanted, Wanted::Cell(Cell::Empty)));
            (is_empty & wants_nothing) | any(&|order| order == Ordering::Equal)
        };
        match tested.test {
            Test::Is => is(),
            Test::IsNot => !is(),
            Test::Has => has(),
            Test::HasNot => !has(),
            Test::Below => any(&|order| order == Ordering::Less),
            Test::AtMost => any(&|order| order != Ordering::Greater),
            Test::Above => any(&|order| order == Ordering::Greater),
            Test::AtLeast => any(&|order| order != Ordering::Less),
            Test::Empty => is_empty & !is_not_found,
            Test::NotFound => is_not_found,
            Test::Filled => !is_empty,
            Test::Unread => self.rulebook.is_unread(column, &cell),
        }
    }

    /// How a cell stands beside what a filter names. None where the two are of different kinds.
    fn beside(&self, column: &Column, cell: &Cell, wanted: &Wanted) -> Option<Ordering> {
        match (wanted, cell) {
            (Wanted::Span(span), Cell::Day(day)) => Some(match span.holds(day.day) {
                true => Ordering::Equal,
                false => day.day.cmp(&span.first),
            }),
            (Wanted::Span(_), _) => None,
            (Wanted::Cell(Cell::Day(wanted)), Cell::Day(day)) => Some(day.cmp(wanted)),
            (Wanted::Cell(wanted), cell) => {
                let is_same_kind = rank(cell) == rank(wanted);
                is_same_kind.then(|| self.order(column, cell, wanted))
            }
        }
    }

    /// The order two cells of one column stand in, empty ones left out of account.
    fn order(&self, column: &Column, left: &Cell, right: &Cell) -> Ordering {
        let place =
            |number: &u32| (column.choices.iter()).position(|choice| choice.choice == *number);
        match (left, right) {
            (Cell::Text(left), Cell::Text(right)) | (Cell::Link(left), Cell::Link(right)) => {
                left.trim().to_lowercase().cmp(&right.trim().to_lowercase())
            }
            (Cell::Number(left), Cell::Number(right)) => left.cmp(right),
            (Cell::Day(left), Cell::Day(right)) => left.cmp(right),
            (Cell::Time(left), Cell::Time(right)) => left.cmp(right),
            (Cell::Yes(left), Cell::Yes(right)) => left.cmp(right),
            (Cell::Choice(left), Cell::Choice(right)) => place(left).cmp(&place(right)),
            (Cell::Person(left), Cell::Person(right)) => left.cmp(right),
            _ => rank(left).cmp(&rank(right)),
        }
    }

    /// The cells a row is sorted by, a long text by its beginning.
    pub fn keys(&self, picked: &Picked, line: &Line) -> Vec<Cell> {
        let key = |(column, _): &(u32, bool)| match line.settled(*column).into_owned() {
            Cell::Text(text) => Cell::Text(first_letters(text)),
            Cell::Link(link) => Cell::Link(first_letters(link)),
            cell => cell,
        };
        picked.sorts.iter().map(key).collect()
    }

    /// The order of two rows by their keys, or of two groups by theirs, each a cell for one of
    /// `sorts`. What is equal stays as it came.
    pub fn sorted(&self, sorts: &[(u32, bool)], left: &[Cell], right: &[Cell]) -> Ordering {
        for ((column, down), (left, right)) in sorts.iter().zip(left.iter().zip(right)) {
            let Some(column) = self.column(*column) else {
                continue;
            };
            let order = match (is_empty(left), is_empty(right)) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => match down {
                    true => self.order(column, left, right).reverse(),
                    false => self.order(column, left, right),
                },
            };
            if order != Ordering::Equal {
                return order;
            }
        }
        Ordering::Equal
    }

    /// What a row says in the column rows are put together by: its cell, and for a span of days the
    /// first of them.
    pub fn under(&self, column: u32, every: Option<Every>, line: &Line) -> Cell {
        let cell = line.settled(column).into_owned();
        match (cell, self.column(column)) {
            (Cell::Day(day), _) => Cell::Day(first_of(every, day.day).into()),
            (Cell::Missing(_), _) => Cell::Empty,
            (Cell::Text(said), Some(column)) => match said.trim().is_empty() {
                true => Cell::Empty,
                false => same_words(column, said),
            },
            (cell, _) => cell,
        }
    }

    /// The order groups stand in, the one with nothing last.
    pub fn groups_order(&self, column: u32, left: &Cell, right: &Cell) -> Ordering {
        let (left, right) = (std::slice::from_ref(left), std::slice::from_ref(right));
        self.sorted(&[(column, false)], left, right)
    }

    /// What `total` comes to over the cells of a column. Nothing where no cell counts.
    pub fn total<'c>(
        &self,
        column: u32,
        total: Total,
        cells: impl Iterator<Item = Cow<'c, Cell>>,
    ) -> Cell {
        let Some(column) = self.column(column) else {
            return Cell::Empty;
        };
        let filled = cells.filter(|cell| !is_empty(cell));
        match total {
            Total::None => Cell::Empty,
            Total::Filled => Cell::Number((filled.count() as i64).into()),
            Total::Different => {
                let said = filled.map(|cell| text(column, &cell).trim().to_lowercase());
                let different: std::collections::BTreeSet<String> = said.collect();
                Cell::Number((different.len() as i64).into())
            }
            Total::Sum | Total::Average => {
                let mut sum = Number::NOUGHT;
                let mut count = 0;
                for cell in filled {
                    let Cell::Number(number) = cell.as_ref() else {
                        continue;
                    };
                    let Some(more) = sum.plus(*number) else {
                        return Cell::Empty;
                    };
                    sum = more;
                    count += 1;
                }
                let average = match total {
                    Total::Average => sum.over(Number::from(count)),
                    _ => (count > 0).then_some(sum),
                };
                average.map(Cell::Number).unwrap_or_default()
            }
            Total::Lowest | Total::Highest => {
                let read = filled.filter(|cell| !self.rulebook.is_unread(column, cell));
                let order = |left: &Cow<Cell>, right: &Cow<Cell>| self.order(column, left, right);
                let end = match total {
                    Total::Lowest => read.min_by(order),
                    _ => read.max_by(order),
                };
                end.map(Cow::into_owned).unwrap_or_default()
            }
        }
    }

    /// A total as its column shows it.
    pub fn total_shown(&self, column: u32, total: Total, comes_to: &Cell) -> String {
        let Some(column) = self.column(column) else {
            return String::new();
        };
        let counts = matches!(total, Total::Filled | Total::Different);
        match (comes_to, counts) {
            (Cell::Number(number), true) => number.shown(None, ","),
            (Cell::Number(number), false) => shown_number(&column.kind, *number),
            (cell, _) => text(column, cell),
        }
    }
}

/// How many letters of a text a sort goes by.
const SORTED_BY: usize = 200;

fn first_letters(text: String) -> String {
    match text.char_indices().nth(SORTED_BY) {
        Some((end, _)) => text[..end].to_owned(),
        None => text,
    }
}

fn same_words(column: &Column, said: String) -> Cell {
    match column.kind {
        Kind::Text => Cell::Text(said.trim().to_owned()),
        _ => Cell::Text(said),
    }
}

/// The first day of the span a day is in.
pub fn first_of(every: Option<Every>, day: i32) -> i32 {
    let Date { year, month, .. } = Date::of(day);
    let span = match every {
        None | Some(Every::Day) => None,
        Some(Every::Week) => Some(Span::week(day)),
        Some(Every::Month) => Span::month(year, month),
        Some(Every::Quarter) => Span::quarter(year, (month - 1) / 3),
        Some(Every::Year) => Span::year(year),
    };
    span.map_or(day, |span| span.first)
}

/// What a group is called: `2026-08` for a month, `2026-Q3` for a quarter.
pub fn group_said(column: &Column, every: Option<Every>, is: &Cell) -> String {
    let (Cell::Day(day), Some(every)) = (is, every) else {
        return text(column, is);
    };
    let Date { year, month, .. } = Date::of(day.day);
    match every {
        Every::Day | Every::Week => day.to_string(),
        Every::Month => format!("{year:04}-{month:02}"),
        Every::Quarter => format!("{year:04}-Q{}", (month - 1) / 3 + 1),
        Every::Year => format!("{year:04}"),
    }
}

/// What a group is called in the words the table shows its cells in: an amount with its sign, digits in
/// threes. A day stays as a program writes one, since how it is read is the reader's own.
pub fn group_shown(column: &Column, every: Option<Every>, is: &Cell) -> String {
    match is {
        Cell::Number(number) => shown_number(&column.kind, *number),
        is => group_said(column, every, is),
    }
}

/// Whether a cell has nothing in it, looked for or not.
pub fn is_empty(cell: &Cell) -> bool {
    match cell {
        Cell::Empty | Cell::Missing(_) => true,
        Cell::Text(text) => text.is_empty(),
        _ => false,
    }
}

fn rank(cell: &Cell) -> u8 {
    match cell {
        Cell::Number(_) => 0,
        Cell::Day(_) => 1,
        Cell::Time(_) => 2,
        Cell::Yes(_) => 3,
        Cell::Choice(_) => 4,
        Cell::Person(_) => 5,
        Cell::Link(_) => 6,
        Cell::Text(_) => 7,
        Cell::Empty | Cell::Missing(_) => 8,
    }
}

impl Line<'_, '_> {
    fn holds(&self, formula: &Formula) -> bool {
        let comes_to = self.comes_to(formula);
        comes_to.is_ok_and(|cell| holds(&cell))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Choice;

    fn column(number: u32, name: &str, kind: Kind) -> Column {
        Column {
            column: number,
            name: name.into(),
            kind,
            ..Column::default()
        }
    }

    fn columns() -> Vec<Column> {
        let choices = ["Lead", "Regular", "Quiet"].into_iter().zip(1..);
        let choices = choices.map(|(name, choice)| Choice {
            choice,
            name: name.into(),
            ..Choice::default()
        });
        let money = Kind::Money {
            currency: "NZD".into(),
        };
        vec![
            column(1, "Name", Kind::Text),
            Column {
                choices: choices.collect(),
                ..column(2, "Stage", Kind::Choice)
            },
            column(3, "Spent", money),
            column(4, "Last order", Kind::Date { order: None }),
        ]
    }

    const ROWS: [[&str; 4]; 6] = [
        ["Northside Dental", "Quiet", "18240", "2026-08-28"],
        ["Kaitaia Cafe", "Regular", "3120.50", "2026-12-21"],
        ["Bay Bikes", "Lead", "", ""],
        ["Harbour Gym", "Quiet", "960", "2026-09-30"],
        ["north road Deli", "Regular", "ask", "soon"],
        ["Old Mill", "quiet", "3120.5", "2025-12-21"],
    ];

    fn today() -> i32 {
        let day = Day::read("2026-12-30", crate::day::DayOrder::DayFirst, None);
        day.unwrap().day
    }

    fn with<T>(
        picks: &[&Pick],
        ask: impl Fn(&Sheet, &Picked, &[Vec<Cell>]) -> T,
    ) -> Result<T, String> {
        let columns = columns();
        let names = Names {
            columns: &columns,
            gone: &[],
        };
        let sheet = Sheet::of(&columns, today());
        let read =
            |typed: &str, column: &Column| (sheet.rulebook).read(column, typed, Some(today()));
        let rows: [Vec<Cell>; 6] = ROWS.map(|row| {
            let cells = row.iter().zip(&columns);
            cells.map(|(typed, column)| read(typed, column)).collect()
        });
        Ok(ask(&sheet, &sheet.picked(names, picks)?, &rows))
    }

    fn found(picks: &[&Pick]) -> Vec<usize> {
        let ask = |sheet: &Sheet, picked: &Picked, rows: &[Vec<Cell>]| {
            let mut found = Vec::new();
            for (at, cells) in rows.iter().enumerate() {
                let line = sheet.line(cells);
                if sheet.takes(picked, &line) {
                    found.push((sheet.keys(picked, &line), at + 1));
                }
            }
            found.sort_by(|(left, _), (right, _)| sheet.sorted(&picked.sorts, left, right));
            found.into_iter().map(|(_, at)| at).collect()
        };
        with(picks, ask).unwrap()
    }

    fn filter(column: &str, test: Test, values: &[&str]) -> Pick {
        let values = values.iter().map(|value| (*value).to_owned()).collect();
        Pick {
            filters: Some(vec![Filter {
                column: column.into(),
                test,
                values: some(values),
            }]),
            ..Pick::default()
        }
    }

    #[test]
    fn a_filter_takes_the_rows_whose_cell_passes_it() {
        for (column, test, values, takes) in [
            ("Stage", Test::Is, &["quiet"][..], &[1, 4, 6][..]),
            ("Stage", Test::Is, &["Lead", "Regular"], &[2, 3, 5]),
            ("Stage", Test::IsNot, &["Quiet"], &[2, 3, 5]),
            ("Name", Test::Has, &["north"], &[1, 5]),
            ("Name", Test::HasNot, &["north", "bay"], &[2, 4, 6]),
            ("Name", Test::Is, &["old mill"], &[6]),
            ("Spent", Test::Is, &["$3,120.50"], &[2, 6]),
            ("Spent", Test::Above, &["960"], &[1, 2, 6]),
            ("Spent", Test::AtMost, &["960"], &[4]),
            ("Spent", Test::Empty, &[], &[3]),
            ("Spent", Test::NotFound, &[], &[]),
            ("Spent", Test::Unread, &[], &[5]),
            ("Last order", Test::Unread, &[], &[5]),
            ("Last order", Test::Below, &["today-90"], &[1, 4, 6]),
            ("Last order", Test::Is, &["month"], &[2]),
            ("Last order", Test::Is, &["2026"], &[1, 2, 4]),
            ("Last order", Test::AtLeast, &["2026-09"], &[2, 4]),
            ("Last order", Test::Above, &["2026-09"], &[2]),
            ("Last order", Test::Is, &["soon"], &[5]),
        ] {
            let pick = filter(column, test, values);
            assert_eq!(found(&[&pick]), takes, "{column} {test:?} {values:?}");
        }
    }

    #[test]
    fn a_cell_somebody_looked_up_in_vain_is_not_found_and_neither_empty_nor_filled() {
        let columns = columns();
        let sheet = Sheet::of(&columns, today());
        let names = Names {
            columns: &columns,
            gone: &[],
        };
        let takes = |test: Test, cell: Cell| {
            let picked = sheet.picked(names, &[&filter("Name", test, &[])]);
            sheet.takes(&picked.unwrap(), &sheet.line(&[cell]))
        };
        let not_found = || Cell::Missing("Not found".into());
        for (test, of_not_found, of_nothing) in [
            (Test::Empty, false, true),
            (Test::NotFound, true, false),
            (Test::Filled, false, false),
        ] {
            assert_eq!(takes(test, not_found()), of_not_found, "{test:?}");
            assert_eq!(takes(test, Cell::Empty), of_nothing, "{test:?}");
        }
    }

    #[test]
    fn two_picks_a_formula_and_a_search_all_hold_together() {
        let quiet = filter("Stage", Test::Is, &["Quiet"]);
        let formula = Pick {
            formula: Some("{Spent} > 1000".into()),
            ..Pick::default()
        };
        let search = Pick {
            search: Some("NORTH".into()),
            ..Pick::default()
        };
        assert_eq!(found(&[&quiet, &formula]), [1, 6]);
        assert_eq!(found(&[&search]), [1, 5]);
        assert_eq!(found(&[&quiet, &formula, &search]), [1]);
    }

    #[test]
    fn rows_sort_by_what_a_cell_is_with_the_empty_ones_last_both_ways() {
        let by = |sorts: &[(&str, bool)]| Pick {
            sorts: some(
                (sorts.iter())
                    .map(|(column, down)| Sort {
                        column: (*column).into(),
                        down: Some(*down),
                    })
                    .collect(),
            ),
            ..Pick::default()
        };
        assert_eq!(found(&[&by(&[("Spent", false)])]), [4, 2, 6, 1, 5, 3]);
        assert_eq!(found(&[&by(&[("Spent", true)])]), [5, 1, 2, 6, 4, 3]);
        assert_eq!(found(&[&by(&[("Name", false)])]), [3, 4, 2, 5, 1, 6]);
        let stage_then_spent = by(&[("Stage", false), ("Spent", true)]);
        assert_eq!(found(&[&stage_then_spent]), [3, 5, 2, 1, 6, 4]);
    }

    #[test]
    fn what_a_pick_names_wrong_is_said_with_what_there_is() {
        let why = |pick: &Pick| with(&[pick], |_, _, _| ()).unwrap_err();
        assert_eq!(
            why(&filter("Stages", Test::Is, &["Quiet"])),
            "there is no column Stages in this table: it has Name, Stage, Spent, Last order"
        );
        assert!(why(&filter("Stage", Test::Is, &[])).contains("values lists them"));
    }

    #[test]
    fn totals_and_groups_count_what_reads_and_leave_the_rest() {
        let ask = |sheet: &Sheet, _: &Picked, rows: &[Vec<Cell>]| {
            let total = |column: u32, total: Total| {
                let cells = rows
                    .iter()
                    .map(|cells| sheet.line(cells).settled(column).into_owned());
                let comes_to = sheet.total(column, total, cells.map(Cow::Owned));
                sheet.total_shown(column, total, &comes_to)
            };
            assert_eq!(total(3, Total::Sum), "$25,441.00");
            assert_eq!(total(3, Total::Average), "$6,360.25");
            assert_eq!(total(3, Total::Filled), "5");
            assert_eq!(total(3, Total::Different), "4");
            assert_eq!(total(4, Total::Highest), "2026-12-21");
            assert_eq!(total(4, Total::Lowest), "2025-12-21");
            assert_eq!(total(1, Total::Sum), "");
            let under = |row: usize, every| sheet.under(4, every, &sheet.line(&rows[row]));
            let said = |row: usize, every| {
                group_said(
                    sheet.column(4).unwrap(),
                    Some(every),
                    &under(row, Some(every)),
                )
            };
            assert_eq!(said(0, Every::Month), "2026-08");
            assert_eq!(said(0, Every::Quarter), "2026-Q3");
            assert_eq!(said(0, Every::Week), "2026-08-24");
            assert_eq!(said(0, Every::Year), "2026");
            assert_eq!(under(2, None), Cell::Empty);
            let (quiet, lead) = (Cell::Choice(3), Cell::Choice(1));
            assert_eq!(sheet.groups_order(2, &lead, &quiet), Ordering::Less);
            assert_eq!(
                sheet.groups_order(2, &Cell::Empty, &quiet),
                Ordering::Greater
            );
        };
        with(&[], ask).unwrap();
    }

    #[test]
    fn a_saved_pick_goes_on_through_a_new_name_of_its_column() {
        let mut columns = columns();
        let pick = Pick {
            formula: Some("Spent>1".into()),
            ..filter("stage", Test::Is, &["Quiet"])
        };
        let names = Names {
            columns: &columns,
            gone: &[],
        };
        let kept = names.pick_numbered(&pick).unwrap();
        assert_eq!(kept.formula.as_deref(), Some("{#3} > 1"));
        columns[1].name = "How it goes".into();
        columns[2].name = "Total spent".into();
        let names = Names {
            columns: &columns,
            gone: &[],
        };
        let said = names.pick_named(&kept);
        assert_eq!(said.filters.unwrap()[0].column, "How it goes");
        assert_eq!(said.formula.as_deref(), Some("{Total spent} > 1"));
    }
}
