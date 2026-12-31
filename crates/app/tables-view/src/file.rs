//! A spreadsheet on its way in: read on the reader's own device, looked over column by column, and then
//! added a few thousand rows at a time, each lot once it is known what became of the one before it.
use std::collections::{BTreeMap, BTreeSet};

use identity_role::{Reference, ask as identity};
use table_files::{Cell as Said, Is, Sheet, Unread, Wears};
use tables_contract::day::{Day, DayOrder};
use tables_contract::pick::{Names, is_empty};
use tables_contract::sheet::{self, Rulebook};
use tables_contract::{Choice, Column, Kind, NewColumn, Op, Shown, Total};
use view::host::Ended;
use view::methods::Pick as Choosing;
use view::prelude::*;
use view::sentence::in_english;

use crate::against::Against;
use crate::arranged;
use crate::form::KindIs;
use crate::sends::{ended, landed};
use crate::{Route, Tables};

/// How many rows one op adds.
pub(crate) const ROWS_AT_ONCE: usize = 2_000;
/// How many different words a column of choices may hold.
const CHOICES: usize = 30;
const SAMPLES: usize = 3;

pub(crate) struct Coming {
    pub(crate) file: String,
    pub(crate) name: TextField,
    pub(crate) sheets: Vec<Sheet>,
    pub(crate) sheet: usize,
    /// The first row whose cells are nearly all there, which may be the one that names the columns.
    head: Option<usize>,
    /// Whether that row is taken for the columns' names.
    pub(crate) is_named: bool,
    /// The first row that is added: the one under the names, or the first of all.
    first: usize,
    own: &'static str,
    /// The day it is for whoever brings it, which a date without its year goes by.
    today: i32,
    pub(crate) columns: Vec<Reads>,
    /// The column whose cells that don't fit are listed.
    pub(crate) unfolded: Option<usize>,
    /// What it says of the table it came to, where one is open.
    pub(crate) against: Option<Against>,
    /// Whether it goes into that table, once somebody has said so or not.
    pub(crate) goes_into: Option<bool>,
    pub(crate) is_out: bool,
}

/// What is said beside a column of a file, of what is in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Note {
    #[default]
    Nothing,
    NoTwoTheSame,
    Different(u64),
    AllHere(u64),
    In(String),
    Typed(DayOrder),
    Calculates(String),
}

/// A column of a file and what it is read as.
pub(crate) struct Reads {
    /// The column's place in the file.
    at: usize,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    choices: Vec<String>,
    pub(crate) samples: Vec<String>,
    pub(crate) note: Note,
    /// The cells that hold words the kind can't take.
    pub(crate) odd: Vec<Odd>,
    formula: Option<String>,
}

/// A cell by its row's number in the file, and what is typed there.
#[derive(Clone)]
pub(crate) struct Odd {
    pub(crate) row: u32,
    pub(crate) typed: String,
}

/// Rows on their way into a table.
pub(crate) struct Going {
    pub(crate) table: u64,
    columns: Vec<String>,
    rows: Vec<Vec<String>>,
    pub(crate) landed: usize,
    /// How many the lot that is out holds.
    out: usize,
    pub(crate) refused: Option<String>,
    _answer: Option<Task<()>>,
}

impl Going {
    pub(crate) fn of(&self) -> usize {
        self.rows.len()
    }
}

/// How many of a column's cells could be each kind.
#[derive(Default)]
struct Counts {
    /// The money a bare sign stands for.
    own: &'static str,
    filled: usize,
    numbers: usize,
    percents: usize,
    days: usize,
    month_first: usize,
    times: usize,
    yes: usize,
    links: usize,
    faults: usize,
    money: BTreeMap<String, usize>,
    formulas: BTreeMap<String, usize>,
    different: BTreeMap<String, usize>,
    longest: usize,
}

fn mostly(some: usize, of: usize) -> bool {
    (of > 0) & (some * 4 >= of * 3)
}

/// Whether digits name something rather than count: they start with a nought, or are a telephone's.
fn names_something(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let begins_with_nought = text.starts_with('0') & (digits > 1) & !text.contains(['.', ',']);
    let is_a_telephone = text.starts_with('+') | ((digits >= 7) & text.contains([' ', '-']));
    begins_with_nought | is_a_telephone
}

/// The money an amount is written in, by its sign or its three letters.
fn money_in(text: &str, own: &'static str) -> Option<&'static str> {
    let signs = [
        ("NZ$", "NZD"),
        ("A$", "AUD"),
        ("US$", "USD"),
        ("\u{20ac}", "EUR"),
        ("\u{a3}", "GBP"),
        ("\u{20a9}", "KRW"),
        ("\u{a5}", "JPY"),
        (
            "$",
            if sheet::currency(own).0 == "$" {
                own
            } else {
                "USD"
            },
        ),
    ];
    let bare = text.trim().trim_start_matches('-');
    let sign = signs.iter().find(|(sign, _)| bare.starts_with(sign));
    sign.map(|(_, code)| *code)
}

impl Counts {
    fn of<'c>(cells: impl Iterator<Item = &'c Said>, own: &'static str) -> Counts {
        let mut counts = Counts {
            own,
            ..Counts::default()
        };
        for cell in cells {
            counts.take(cell);
        }
        counts
    }

    fn take(&mut self, cell: &Said) {
        if cell.is.is_nothing() {
            return;
        }
        self.filled += 1;
        if let Some(formula) = &cell.formula {
            *self.formulas.entry(formula.clone()).or_default() += 1;
        }
        let text = words_of(cell, false);
        self.longest = self.longest.max(text.chars().count());
        *self.different.entry(text.clone()).or_default() += 1;
        match &cell.is {
            Is::Nothing => {}
            Is::Number(_) => {
                self.numbers += 1;
                match &cell.wears {
                    Wears::Plain => {}
                    Wears::Percent => self.percents += 1,
                    Wears::Money(code) => {
                        let code = currency_of(code, self.own);
                        *self.money.entry(code).or_default() += 1;
                    }
                }
            }
            Is::Day(..) => {
                self.days += 1;
                self.month_first += 1;
            }
            Is::Time(_) => self.times += 1,
            Is::Yes(_) => self.yes += 1,
            Is::Fault(_) => self.faults += 1,
            Is::Text(text) => self.take_words(text),
        }
    }

    fn take_words(&mut self, text: &str) {
        let bare = text.trim();
        let reads = |kind: Kind| {
            let column = Column {
                kind,
                ..Column::default()
            };
            let plain = Rulebook::default();
            !plain.is_unread(&column, &plain.read(&column, bare, None))
        };
        if names_something(bare) {
            return;
        }
        if reads(Kind::Number { places: None }) {
            self.numbers += 1;
        } else if let Some(code) = money_in(bare, self.own) {
            let currency = code.to_owned();
            if reads(Kind::Money { currency }) {
                self.numbers += 1;
                *self.money.entry(code.to_owned()).or_default() += 1;
            }
        }
        let is_a_percent = bare.ends_with('%') & reads(Kind::Percent { places: None });
        if is_a_percent {
            self.numbers += 1;
            self.percents += 1;
        }
        let has_a_digit = bare.contains(|letter: char| letter.is_ascii_digit());
        if !has_a_digit {
            let is_yes_or_no = ["yes", "no", "true", "false"].contains(&&*bare.to_lowercase());
            self.yes += usize::from(is_yes_or_no);
            self.links += usize::from(reads(Kind::Link));
            return;
        }
        self.days += usize::from(Day::read(bare, DayOrder::DayFirst, None).is_some());
        self.month_first += usize::from(Day::read(bare, DayOrder::MonthFirst, None).is_some());
        let is_a_time = bare.contains(':') & tables_contract::day::time(bare).is_some();
        self.times += usize::from(is_a_time);
        self.links += usize::from(reads(Kind::Link));
    }

    /// The kind most of the cells are.
    fn kind(&self) -> Kind {
        let of = self.filled;
        if mostly(self.days.max(self.month_first), of) {
            let order = match self.month_first > self.days {
                true => DayOrder::MonthFirst,
                false => DayOrder::DayFirst,
            };
            return Kind::Date { order: Some(order) };
        }
        if mostly(self.times, of) {
            return Kind::Time;
        }
        if mostly(self.yes, of) {
            return Kind::YesNo;
        }
        if mostly(self.numbers, of) {
            let money = self.money.iter().max_by_key(|(_, count)| **count);
            if let Some((currency, _)) = money.filter(|(_, count)| mostly(**count, self.numbers)) {
                let currency = currency.clone();
                return Kind::Money { currency };
            }
            let places = None;
            return match mostly(self.percents, self.numbers) {
                true => Kind::Percent { places },
                false => Kind::Number { places },
            };
        }
        if mostly(self.links, of) {
            return Kind::Link;
        }
        let is_a_few = (2..=CHOICES).contains(&self.different.len()) & (self.longest <= 40);
        let come_again = self.different.len() * 2 <= of;
        match is_a_few & come_again {
            true => Kind::Choice,
            false => Kind::Text,
        }
    }

    fn formula(&self) -> Option<&str> {
        let (formula, count) = self.formulas.iter().max_by_key(|(_, count)| **count)?;
        mostly(*count, self.filled).then_some(formula)
    }
}

fn currency_of(code: &str, own: &'static str) -> String {
    let is_a_code = (code.len() == 3) & code.chars().all(|letter| letter.is_ascii_uppercase());
    match is_a_code {
        true => code.to_owned(),
        false => money_in(code, own).unwrap_or(own).to_owned(),
    }
}

/// A cell of a file as somebody would type it into a table. A share of a hundred is typed with its sign.
fn words_of(cell: &Said, is_percent: bool) -> String {
    use tables_contract::number::Number;
    match &cell.is {
        Is::Nothing => String::new(),
        Is::Text(text) | Is::Fault(text) => text.clone(),
        Is::Number(number) => {
            let hundred = Number::read(number)
                .filter(|_| is_percent)
                .and_then(|number| number.times(Number::from(100)));
            match hundred {
                Some(hundred) => format!("{hundred}%"),
                None => number.clone(),
            }
        }
        Is::Day(day, at) => Day { day: *day, at: *at }.to_string(),
        Is::Time(at) => tables_contract::day::clock(*at),
        Is::Yes(yes) => if *yes { "yes" } else { "no" }.to_owned(),
    }
}

fn first_whole_row(sheet: &Sheet) -> Option<usize> {
    let widest = sheet.rows.iter().map(filled).max()?;
    let is_nearly_whole = |row: &table_files::Row| filled(row) * 5 >= widest * 3;
    sheet.rows.iter().position(is_nearly_whole)
}

fn is_a_year(text: &str) -> bool {
    let year = text.trim().parse();
    year.is_ok_and(|year: u32| (1900..2100).contains(&year))
}

/// Whether a row is all names: words, and years beside them, with no amount, day or time.
fn holds_names(row: &table_files::Row) -> bool {
    let cells = row.cells.iter().filter(|cell| match &cell.is {
        Is::Nothing => false,
        Is::Text(text) | Is::Number(text) => !is_a_year(text),
        _ => true,
    });
    let cells: Vec<&Said> = cells.collect();
    let is_a_word = |cell: &&Said| matches!(&cell.is, Is::Text(text) if !names_something(text));
    let all_words = !cells.is_empty() & cells.iter().all(is_a_word);
    let counts = Counts::of(cells.into_iter(), "USD");
    let values = counts.numbers + counts.days + counts.month_first + counts.times;
    all_words & (values == 0)
}

fn filled(row: &table_files::Row) -> usize {
    let cells = row.cells.iter();
    cells.filter(|cell| !cell.is.is_nothing()).count()
}

impl Coming {
    pub(crate) fn of(file: &str, sheets: Vec<Sheet>, own: &'static str, today: i32) -> Coming {
        let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
        let mut coming = Coming {
            file: file.to_owned(),
            name: TextField::new(name),
            sheets,
            sheet: 0,
            head: None,
            is_named: false,
            first: 0,
            own,
            today,
            columns: Vec::new(),
            unfolded: None,
            against: None,
            goes_into: None,
            is_out: false,
        };
        coming.looks_at(0);
        coming
    }

    fn looks_at(&mut self, sheet: usize) {
        self.sheet = sheet;
        let Some(of) = self.sheets.get(sheet) else {
            return;
        };
        self.head = first_whole_row(of);
        let names = self.head.and_then(|head| of.rows.get(head));
        self.is_named = names.is_some_and(holds_names);
        self.reads_columns();
    }

    /// The number in the file of the row that names the columns, or could, and how many stand over it.
    pub(crate) fn names_in(&self) -> Option<(u64, u64)> {
        let row = self.sheets.get(self.sheet)?.rows.get(self.head?)?;
        Some((u64::from(row.at), self.head? as u64))
    }

    fn reads_columns(&mut self) {
        let Some(of) = self.sheets.get(self.sheet) else {
            return;
        };
        self.against = None;
        self.unfolded = None;
        let head = self.head.filter(|_| self.is_named);
        self.first = head.map_or(0, |head| head + 1);
        let named = head.and_then(|head| of.rows.get(head));
        let wide = of.rows.iter().map(|row| row.cells.len()).max();
        let mut names = BTreeSet::new();
        let mut columns = Vec::new();
        for at in 0..wide.unwrap_or_default() {
            let rows = self.rows();
            let cells = rows.iter().filter_map(|row| row.cells.get(at));
            let counts = Counts::of(cells, self.own);
            let name = named.and_then(|row| row.cells.get(at));
            let name = name.map(|cell| words_of(cell, false)).unwrap_or_default();
            let is_nothing = name.trim().is_empty() & (counts.filled == 0);
            if is_nothing {
                continue;
            }
            let name = name_apart(name.trim(), at, &mut names);
            columns.push((at, name, counts));
        }
        let places: BTreeMap<usize, String> = (columns.iter())
            .map(|(at, name, _)| (*at, name.clone()))
            .collect();
        self.columns = columns
            .into_iter()
            .map(|(at, name, counts)| {
                let written = counts.formula().and_then(|of| by_name(of, &places));
                let kind = counts.kind();
                let kind = match &written {
                    Some(formula) => calculates(formula.clone(), &kind),
                    None => kind,
                };
                Reads {
                    at,
                    name,
                    choices: Vec::new(),
                    samples: samples(&counts),
                    note: Note::Nothing,
                    odd: Vec::new(),
                    formula: written,
                    kind,
                }
            })
            .collect();
        self.checks_formulas();
        for column in 0..self.columns.len() {
            self.weighs(column);
        }
    }

    /// The rows under the names, those with nothing in them left out.
    pub(crate) fn rows(&self) -> Vec<&table_files::Row> {
        let rows = self.sheets.get(self.sheet).map(|sheet| sheet.rows.iter());
        let rows = rows.into_iter().flatten().skip(self.first);
        rows.filter(|row| filled(row) > 0).collect()
    }

    pub(crate) fn count(&self) -> usize {
        self.rows().len()
    }

    /// What a cell says as somebody would type it. None where there is nothing in it, or a formula that
    /// came to nothing.
    pub(crate) fn says(&self, row: &table_files::Row, column: usize) -> Option<String> {
        let reads = self.columns.get(column)?;
        let cell = row.cells.get(reads.at)?;
        let is_nothing = matches!(cell.is, Is::Nothing | Is::Fault(_));
        let wears_percent = cell.wears == Wears::Percent;
        let is_percent = wears_percent | matches!(reads.kind, Kind::Percent { .. });
        let words = words_of(cell, is_percent).trim().to_owned();
        (!is_nothing & !words.is_empty()).then_some(words)
    }

    /// A formula is kept only where the table's own rules read it, by columns that come along.
    fn checks_formulas(&mut self) {
        let made: Vec<Column> = (self.columns.iter().zip(1..))
            .map(|(reads, column)| Column {
                column,
                name: reads.name.clone(),
                kind: reads.kind.clone(),
                ..Column::default()
            })
            .collect();
        let names = Names {
            columns: &made,
            gone: &[],
        };
        for reads in &mut self.columns {
            let Kind::Calculates { formula, .. } = &reads.kind else {
                continue;
            };
            if names.formula_numbered(formula).is_err() {
                reads.formula = None;
                reads.kind = Kind::Number { places: None };
            }
        }
    }

    /// What a column's cells come to as the kind it is read as: what is said beside it, and which don't
    /// fit.
    fn weighs(&mut self, column: usize) {
        let Some(reads) = self.columns.get(column) else {
            return;
        };
        let (at, kind) = (reads.at, reads.kind.clone());
        let is_percent = matches!(kind, Kind::Percent { .. });
        let mut different = Vec::new();
        let mut seen = BTreeSet::new();
        let (mut odd, mut comes_again) = (Vec::new(), false);
        let of = Column {
            kind: kind.clone(),
            ..Column::default()
        };
        let plain = Rulebook::default();
        for row in self.rows() {
            let Some(cell) = row.cells.get(at).filter(|cell| !cell.is.is_nothing()) else {
                continue;
            };
            let typed = words_of(cell, is_percent);
            let is_new = seen.insert(typed.trim().to_lowercase());
            comes_again |= !is_new;
            if is_new {
                different.push(typed.trim().to_owned());
            }
            let reads_itself = matches!(kind, Kind::Choice | Kind::Person);
            let read = plain.read(&of, &typed, Some(self.today));
            let is_odd = !reads_itself & plain.is_unread(&of, &read);
            if is_odd & !is_empty(&read) {
                odd.push(Odd { row: row.at, typed });
            }
        }
        let written = self.columns[column].formula.clone();
        let count = different.len() as u64;
        let note = match &kind {
            Kind::Text if !comes_again & (count > 1) => Note::NoTwoTheSame,
            Kind::Choice => Note::Different(count),
            Kind::Money { currency } => Note::In(currency.clone()),
            Kind::Date { order } => Note::Typed(order.unwrap_or_default()),
            Kind::Calculates { .. } => Note::Calculates(written.unwrap_or_default()),
            _ => Note::Nothing,
        };
        let reads = &mut self.columns[column];
        reads.note = note;
        reads.odd = odd;
        reads.choices = match kind {
            Kind::Choice => different,
            _ => Vec::new(),
        };
    }

    fn reads_as(&mut self, column: usize, kind: KindIs) {
        let Some(reads) = self.columns.get_mut(column) else {
            return;
        };
        reads.kind = match kind {
            KindIs::Text => Kind::Text,
            KindIs::Number => Kind::Number { places: None },
            KindIs::Percent => Kind::Percent { places: None },
            KindIs::Money => Kind::Money {
                currency: self.own.to_owned(),
            },
            KindIs::Date => Kind::Date {
                order: Some(DayOrder::DayFirst),
            },
            KindIs::Time => Kind::Time,
            KindIs::YesNo => Kind::YesNo,
            KindIs::Choice => Kind::Choice,
            KindIs::Person => Kind::Person,
            KindIs::File => Kind::File,
            KindIs::Link => Kind::Link,
            KindIs::Calculates => match &reads.formula {
                Some(formula) => calculates(formula.clone(), &Kind::Number { places: None }),
                None => return,
            },
        };
        self.weighs(column);
    }

    pub(crate) fn has_a_formula(&self, column: usize) -> bool {
        let reads = self.columns.get(column);
        reads.is_some_and(|reads| reads.formula.is_some())
    }

    fn made(&self) -> Vec<NewColumn> {
        let columns = self.columns.iter().map(|reads| {
            let sums = matches!(reads.kind, Kind::Money { .. });
            let choices = matches!(reads.kind, Kind::Choice).then(|| reads.choices.clone());
            NewColumn {
                name: reads.name.clone(),
                kind: Some(reads.kind.clone()),
                choices,
                total: sums.then_some(Total::Sum),
            }
        });
        columns.collect()
    }

    /// The names of the columns that are filled, and each row's words for them.
    fn filled(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let filled: Vec<&Reads> = (self.columns.iter())
            .filter(|reads| !matches!(reads.kind, Kind::Calculates { .. }))
            .collect();
        let names = filled.iter().map(|reads| reads.name.clone()).collect();
        let words = |row: &table_files::Row| {
            let cells = filled.iter().map(|reads| {
                let is_percent = matches!(reads.kind, Kind::Percent { .. });
                let cell = row.cells.get(reads.at);
                cell.map(|cell| words_of(cell, is_percent))
                    .unwrap_or_default()
            });
            cells.collect()
        };
        (names, self.rows().into_iter().map(words).collect())
    }
}

fn samples(counts: &Counts) -> Vec<String> {
    let mut often: Vec<(&String, &usize)> = counts.different.iter().collect();
    often.sort_by(|left, right| right.1.cmp(left.1));
    let said = often.into_iter().take(SAMPLES);
    said.map(|(words, _)| words.clone()).collect()
}

/// A column's name, told apart from the ones before it.
fn name_apart(name: &str, at: usize, names: &mut BTreeSet<String>) -> String {
    let bare = match name.is_empty() {
        true => in_english(|| say!(column_at, at = (at + 1) as u64)),
        false => name.replace(['\n', '\r'], " "),
    };
    let mut apart = bare.clone();
    let mut times = 2;
    while !names.insert(apart.to_lowercase()) {
        apart = format!("{bare} {times}");
        times += 1;
    }
    apart
}

/// A formula that names the columns of a file by their places, by their names.
fn by_name(formula: &str, places: &BTreeMap<usize, String>) -> Option<String> {
    use tables_contract::formula::Formula;
    let read = Formula::read(formula, &sheet::numbered).ok()?;
    let mut seen = Vec::new();
    read.reads(&mut seen);
    let place = |number: &u32| places.contains_key(&(*number as usize - 1));
    let has_them_all = seen.iter().all(place);
    has_them_all.then(|| read.written(&|number| format!("{{{}}}", places[&(number as usize - 1)])))
}

fn calculates(formula: String, looks_like: &Kind) -> Kind {
    let shown = match looks_like {
        Kind::Money { currency } => Some(Shown::Money {
            currency: currency.clone(),
        }),
        Kind::Percent { places } => Some(Shown::Percent { places: *places }),
        _ => None,
    };
    Kind::Calculates { formula, shown }
}

impl Tables {
    pub(crate) fn picks_a_file(&mut self, window: &Window, cx: &mut Context<Self>) {
        let own = sheet::money_of(&window.locale());
        self.said = None;
        let host = cx.host();
        let picked = host.ask::<FilePick>(Choosing { multiple: false });
        cx.land(picked, move |view, picked, cx| match picked {
            Ok(files) => view.takes_files(files, own, cx),
            Err(refused) => {
                view.refuses(design::sentence(&refused));
                cx.notify();
            }
        })
        .detach();
    }

    /// Reads the first of the files that were chosen or dropped here.
    pub(crate) fn takes_files(
        &mut self,
        files: Vec<Picked>,
        own: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(file) = files.into_iter().next() else {
            return;
        };
        self.said = None;
        let host = cx.host();
        let ask = ReadFile {
            file: file.file,
            offset: 0,
            len: file.size,
        };
        let read = async move {
            let bytes = host.ask::<FileRead>(ask).await;
            host.notify::<FileRelease>(vec![file.file]);
            bytes.map(|bytes| (file.name, bytes))
        };
        cx.land(read, move |view, read, cx| {
            match read {
                Ok((name, bytes)) => view.looks_over(&name, &bytes, own, cx),
                Err(refused) => view.refuses(design::sentence(&refused)),
            }
            cx.notify();
        })
        .detach();
    }

    fn looks_over(&mut self, file: &str, bytes: &[u8], own: &'static str, cx: &mut Context<Self>) {
        let refused = match table_files::read(bytes) {
            Ok(sheets) => {
                self.coming = Some(Coming::of(file, sheets, own, self.today));
                return self.asks_who_they_are(cx);
            }
            Err(Unread::OldOrLocked) => say!(old_or_locked_file, file = file.to_owned()),
            Err(Unread::Broken) => say!(file_does_not_read, file = file.to_owned()),
            Err(Unread::Empty) => say!(file_is_empty, file = file.to_owned()),
        };
        self.refuses(refused);
    }

    pub(crate) fn takes_sheet(&mut self, sheet: usize, cx: &mut Context<Self>) {
        if let Some(coming) = &mut self.coming {
            coming.looks_at(sheet);
        }
        self.asks_who_they_are(cx);
        cx.notify();
    }

    /// Takes the first whole row for the columns' names, or for a row like the others.
    pub(crate) fn takes_names(&mut self, cx: &mut Context<Self>) {
        if let Some(coming) = &mut self.coming {
            coming.is_named = !coming.is_named;
            coming.reads_columns();
        }
        self.asks_who_they_are(cx);
        cx.notify();
    }

    /// Lists the cells of a column that don't fit, or puts them away.
    pub(crate) fn unfolds_what_does_not_fit(&mut self, column: usize, cx: &mut Context<Self>) {
        if let Some(coming) = &mut self.coming {
            coming.unfolded = Some(column).filter(|_| coming.unfolded != Some(column));
        }
        cx.notify();
    }

    pub(crate) fn reads_as(&mut self, column: usize, kind: KindIs, cx: &mut Context<Self>) {
        if let Some(coming) = &mut self.coming {
            coming.reads_as(column, kind);
        }
        cx.notify();
    }

    /// A column whose few different words are all names of somebody here holds people.
    fn asks_who_they_are(&mut self, cx: &mut Context<Self>) {
        let Some(coming) = &self.coming else {
            return;
        };
        let of = coming.sheet;
        let choices = coming.columns.iter().enumerate();
        let choices: Vec<(usize, Vec<String>)> = choices
            .filter(|(_, reads)| reads.kind == Kind::Choice)
            .map(|(at, reads)| (at, reads.choices.clone()))
            .collect();
        for (column, names) in choices {
            let count = names.len() as u64;
            let are = names.into_iter().map(Reference::Name).collect();
            let who = cx.host().query(identity::Who { are });
            cx.land(who, move |view, who, cx| {
                let all_are_here = who.is_ok_and(|who| who.iter().all(Option::is_some));
                let Some(coming) = view.coming.as_mut().filter(|coming| coming.sheet == of) else {
                    return;
                };
                let is_as_it_was = coming.columns.get(column).map(|reads| &reads.kind);
                if all_are_here & (is_as_it_was == Some(&Kind::Choice)) {
                    let reads = &mut coming.columns[column];
                    reads.kind = Kind::Person;
                    reads.note = Note::AllHere(count);
                    cx.notify();
                }
            })
            .detach();
        }
    }

    /// Makes the table and sets its rows on their way into it.
    pub(crate) fn adds_the_file(&mut self, cx: &mut Context<Self>) {
        let Some(coming) = self.coming.as_mut().filter(|coming| !coming.is_out) else {
            return;
        };
        coming.is_out = true;
        let typed = coming.name.text().trim().to_owned();
        let name = match typed.is_empty() {
            true => coming.file.clone(),
            false => typed,
        };
        let op = Op::Create {
            name,
            columns: coming.made(),
            from: None,
        };
        cx.hear(ended(cx.host(), op), |view, made, cx| {
            let landed = landed(&made);
            let Some(coming) = &mut view.coming else {
                return;
            };
            coming.is_out = false;
            let Some(landed) = landed else {
                view.refuses(design::ended(&made).unwrap_or_default());
                return cx.notify();
            };
            let (columns, rows) = coming.filled();
            view.going = Some(Going {
                table: landed.table,
                columns,
                rows,
                landed: 0,
                out: 0,
                refused: None,
                _answer: None,
            });
            view.go(Route::Table(landed.table), cx);
            view.adds_more(cx);
        })
        .detach();
        cx.notify();
    }

    /// Adds the next rows of the file, or is done.
    pub(crate) fn adds_more(&mut self, cx: &mut Context<Self>) {
        let today = self.date_here();
        let Some(going) = &mut self.going else {
            return;
        };
        going.refused = None;
        let left = &going.rows[going.landed..];
        let lot: Vec<Vec<String>> = left.iter().take(ROWS_AT_ONCE).cloned().collect();
        going.out = lot.len();
        if lot.is_empty() {
            self.going = None;
            return cx.notify();
        }
        let op = Op::Add {
            table: going.table,
            columns: going.columns.clone(),
            rows: lot,
            today,
            from: None,
        };
        going._answer = Some(cx.hear(ended(cx.host(), op), |view, added, cx| {
            let Some(going) = &mut view.going else {
                return;
            };
            if landed(&added).is_some() {
                going.landed += going.out;
                return view.adds_more(cx);
            }
            let rows = going.out as u64;
            going.refused = Some(match added {
                Ended::Unknown => say!(rows_in_doubt, rows),
                added => design::ended(&added).unwrap_or_default(),
            });
            cx.notify();
        }));
        cx.notify();
    }
}

/// The sample a reader sees of a cell, as the kind it is read as shows it.
pub(crate) fn sample(reads: &Reads, typed: &str, today: i32) -> String {
    let column = Column {
        kind: reads.kind.clone(),
        choices: vec![Choice::default()].into(),
        ..Column::default()
    };
    let plain = Rulebook::default();
    match arranged::answered(&plain, &column, typed, Some(today)) {
        tables_contract::Cell::Text(words) => words,
        cell => arranged::said(&plain, &column, &cell),
    }
}
