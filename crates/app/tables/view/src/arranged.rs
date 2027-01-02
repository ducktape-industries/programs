//! What the rows held come to: which of them pass, in which order, under which heads, and what each
//! column totals, worked out on the reader's device so that a filter answers as it is typed.
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;

use tables_contract::pick::{Names, group_said};
use tables_contract::sheet::{self, Rulebook, Sheet, currency, shown_number};
use tables_contract::{Cell, Column, Every, Group, Kind, Pick, Shown, Total};
use view::design;

/// One line of the list, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    /// The head over the rows that say the same, by its place among the heads.
    Head(usize),
    /// A row by its number, and which one it is under its head.
    Row { row: u64, n: usize },
    /// The empty line at the foot, where a row is begun.
    New,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Head {
    pub(crate) is: Cell,
    pub(crate) said: String,
    pub(crate) rows: usize,
    pub(crate) totals: Vec<String>,
    pub(crate) is_folded: bool,
    /// Where its rows stand among all that are found.
    pub(crate) of: Range<usize>,
}

impl Head {
    /// A calendar leaves both empty cells and words that aren't dates off the month.
    pub(crate) fn day(&self) -> Option<i32> {
        match self.is {
            Cell::Day(day) => Some(day.day),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct Arranged {
    /// Every row found, those under a closed head too, and at the end those begun here.
    pub(crate) order: Vec<u64>,
    pub(crate) lines: Vec<Line>,
    pub(crate) heads: Vec<Head>,
    pub(crate) found: usize,
    /// What each column shown comes to over all of them, empty for one without a total.
    pub(crate) totals: Vec<String>,
    /// Why nothing can be picked, such as a filter whose words are none its column takes.
    pub(crate) refused: Option<String>,
}

impl Arranged {
    /// The rows found, in the order they are shown, those under a closed head left out.
    pub(crate) fn rows(&self) -> impl Iterator<Item = u64> + '_ {
        self.lines.iter().filter_map(|line| match line {
            Line::Row { row, .. } => Some(*row),
            Line::Head(_) | Line::New => None,
        })
    }

    pub(crate) fn line_of(&self, row: u64) -> Option<usize> {
        let is_it = |line: &Line| matches!(line, Line::Row { row: at, .. } if *at == row);
        self.lines.iter().position(is_it)
    }

    /// Works out what each column shown comes to over the rows as they stand, whose `cells` are given in
    /// their order.
    pub(crate) fn adds_up(&mut self, sheet: &Sheet, shown: &[&Column], cells: &[Cow<'_, [Cell]>]) {
        let lines: Vec<_> = cells.iter().map(|cells| sheet.line(cells)).collect();
        let counted = shown.iter().map(|column| {
            let counts = column.total != Total::None;
            let of_each = lines.iter().map(|line| line.settled(column.column));
            counts.then(|| of_each.collect::<Vec<Cow<Cell>>>())
        });
        let counted: Vec<Option<Vec<Cow<Cell>>>> = counted.collect();
        let over = |rows: Range<usize>| -> Vec<String> {
            let total = |(column, counted): (&&Column, &Option<Vec<Cow<Cell>>>)| {
                let Some(counted) = counted else {
                    return String::new();
                };
                let cells = counted[rows.clone()].iter();
                let cells = cells.map(|cell| Cow::Borrowed(cell.as_ref()));
                let comes_to = sheet.total(column.column, column.total, cells);
                sheet.total_shown(column.column, column.total, &comes_to)
            };
            shown.iter().zip(&counted).map(total).collect()
        };
        self.totals = over(0..lines.len());
        for head in &mut self.heads {
            head.totals = over(head.of.clone());
        }
    }
}

/// What is asked of the rows.
pub(crate) struct Asked<'a> {
    pub(crate) columns: &'a [Column],
    pub(crate) gone: &'a [Column],
    pub(crate) pick: &'a Pick,
    pub(crate) search: &'a str,
    pub(crate) group: Option<&'a Group>,
    pub(crate) folded: &'a BTreeSet<String>,
    pub(crate) today: i32,
}

struct Taken {
    row: u64,
    keys: Vec<Cell>,
    under: Cell,
}

pub(crate) fn arranged<'r>(
    asked: &Asked,
    rows: impl Iterator<Item = (u64, Cow<'r, [Cell]>)>,
) -> Arranged {
    let sheet = Sheet::of(asked.columns.iter().chain(asked.gone), asked.today);
    let names = Names {
        columns: asked.columns,
        gone: asked.gone,
    };
    let searched = Pick {
        search: Some(asked.search.to_owned()).filter(|search| !search.trim().is_empty()),
        ..Pick::default()
    };
    let grouped = asked
        .group
        .map(|group| Ok((names.find(&group.column)?, group.every)))
        .transpose();
    let picked = sheet.picked(names, &[asked.pick, &searched]);
    let (picked, grouped) = match (picked, grouped) {
        (Ok(picked), Ok(grouped)) => (picked, grouped),
        (Err(refused), _) | (_, Err(refused)) => {
            return Arranged {
                refused: Some(refused),
                ..Arranged::default()
            };
        }
    };
    let mut taken = Vec::new();
    for (row, cells) in rows {
        let line = sheet.line(&cells);
        if !sheet.takes(&picked, &line) {
            continue;
        }
        let under = grouped.map(|(column, every)| sheet.under(column.column, every, &line));
        taken.push(Taken {
            row,
            keys: sheet.keys(&picked, &line),
            under: under.unwrap_or_default(),
        });
    }
    taken.sort_by(|left, right| {
        let heads = grouped
            .map(|(column, _)| sheet.groups_order(column.column, &left.under, &right.under))
            .unwrap_or(std::cmp::Ordering::Equal);
        heads.then_with(|| sheet.sorted(&picked.sorts, &left.keys, &right.keys))
    });
    let mut arranged = Arranged {
        order: taken.iter().map(|taken| taken.row).collect(),
        found: taken.len(),
        ..Arranged::default()
    };
    let Some((column, every)) = grouped else {
        let lines = taken.iter().enumerate();
        arranged.lines = lines
            .map(|(at, taken)| Line::Row {
                row: taken.row,
                n: at + 1,
            })
            .collect();
        return arranged;
    };
    for of in runs(&taken) {
        let taken = &taken[of.clone()];
        let said = group_said(column, every, &taken[0].under);
        let is_folded = asked.folded.contains(&said);
        arranged.lines.push(Line::Head(arranged.heads.len()));
        arranged.heads.push(Head {
            is: taken[0].under.clone(),
            said,
            rows: taken.len(),
            totals: Vec::new(),
            is_folded,
            of,
        });
        if is_folded {
            continue;
        }
        let lines = taken.iter().enumerate();
        arranged.lines.extend(lines.map(|(at, taken)| Line::Row {
            row: taken.row,
            n: at + 1,
        }));
    }
    arranged
}

/// Where the rows stand that say the same.
fn runs(taken: &[Taken]) -> Vec<Range<usize>> {
    let mut runs = Vec::new();
    let mut from = 0;
    for at in 1..=taken.len() {
        let goes_on = taken.get(at).map(|next| &next.under) == Some(&taken[from].under);
        if !goes_on {
            runs.push(from..at);
            from = at;
        }
    }
    runs
}

/// A cell as a reader sees it: by the rule of a kind somebody made, a day by the reader's own calendar
/// words, and everything else as it is typed.
pub(crate) fn said(rulebook: &Rulebook, column: &Column, cell: &Cell) -> String {
    if let Some(said) = rulebook.shown(column, cell) {
        return said;
    }
    match cell {
        Cell::Day(at) => {
            let day = tables_contract::day::Date::of(at.day);
            let day = design::day_of(day.year.into(), day.month.into(), day.day.into());
            match at.at {
                Some(at) => format!("{day}, {}", tables_contract::day::clock(at)),
                None => day,
            }
        }
        Cell::Number(number) => shown_number(&column.kind, *number),
        Cell::Yes(yes) => if *yes { say!(yes) } else { say!(no) }.to_owned(),
        cell => sheet::text(column, cell),
    }
}

/// The cell an answer says in words, to be shown as the table shows it. What a formula made says no kind,
/// so it is a number or a day only where it reads back as the very same words.
pub(crate) fn answered(
    rulebook: &Rulebook,
    column: &Column,
    typed: &str,
    today: Option<i32>,
) -> Cell {
    if !matches!(column.kind, Kind::Calculates { .. }) {
        return rulebook.read(column, typed, today);
    }
    let plain = [Kind::Number { places: None }, Kind::Date { order: None }];
    let read = plain.into_iter().find_map(|kind| {
        let of = Column {
            kind,
            ..Column::default()
        };
        let bare = Rulebook::default();
        let cell = bare.read(&of, typed, None);
        let is_it = !bare.is_unread(&of, &cell) & (sheet::text(&of, &cell) == typed);
        is_it.then_some(cell)
    });
    read.unwrap_or_else(|| Cell::Text(typed.to_owned()))
}

/// The digits after the point a column shows, and its sign where it is money.
pub(crate) fn places(kind: &Kind) -> Option<u8> {
    match kind {
        Kind::Number { places } | Kind::Percent { places } => *places,
        Kind::Money { currency: code } => Some(currency(code).1),
        Kind::Calculates { shown, .. } => match shown {
            Some(Shown::Number { places } | Shown::Percent { places }) => *places,
            Some(Shown::Money { currency: code }) => Some(currency(code).1),
            None => None,
        },
        _ => None,
    }
}

pub(crate) const EVERY: [Every; 5] = [
    Every::Day,
    Every::Week,
    Every::Month,
    Every::Quarter,
    Every::Year,
];
