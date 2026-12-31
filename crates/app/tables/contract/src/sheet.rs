//! Reading a table's cells by its columns: what somebody typed as what the column takes, what was kept
//! before the column took something else, and what a formula makes of a row.
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeMap;

use abi::AccountNumber;

use crate::day::{self, Day, Span};
use crate::formula::{Fault, Formula};
use crate::made::Rules;
use crate::model::{Cell, Choice, Column, Kind, Shown};
use crate::number::Number;

/// The suggestion for a new money column. In `currencies.tsv` a region is in capitals, a language
/// in small letters. Only a locale with no region goes by the language alone.
pub fn money_of(locales: &[String]) -> &'static str {
    let first = locales.first().map(String::as_str).unwrap_or_default();
    let mut parts = first.split(['-', '_']);
    let language = parts.next().unwrap_or_default();
    let region = parts.take_while(|part| part.len() > 1).find(|part| {
        (part.len() == 2) | ((part.len() == 3) & part.bytes().all(|byte| byte.is_ascii_digit()))
    });
    let key = match region {
        Some(country) => country.to_ascii_uppercase(),
        None => language.to_ascii_lowercase(),
    };
    let currency = |line: &'static str| {
        let (code, places) = line.split_once('\t')?;
        places
            .split_ascii_whitespace()
            .any(|place| place == key)
            .then_some(code)
    };
    include_str!("currencies.tsv")
        .lines()
        .find_map(currency)
        .unwrap_or("USD")
}

/// The sign a currency is written with, and how many digits it has after the point.
pub fn currency(code: &str) -> (&str, u8) {
    match code {
        "USD" | "NZD" | "AUD" | "CAD" | "SGD" | "HKD" | "MXN" | "TWD" => ("$", 2),
        "EUR" => ("\u{20ac}", 2),
        "GBP" => ("\u{a3}", 2),
        "CNY" => ("\u{a5}", 2),
        "INR" => ("\u{20b9}", 2),
        "JPY" => ("\u{a5}", 0),
        "KRW" => ("\u{20a9}", 0),
        "VND" => ("\u{20ab}", 0),
        "CLP" | "ISK" => (code, 0),
        _ => (code, 2),
    }
}

fn amount(typed: &str, code: &str) -> Option<Number> {
    let (sign, _) = currency(code);
    let bare = typed.replace(sign, "");
    let folded = bare.trim().to_uppercase();
    let folded = folded.trim_start_matches(code).trim_end_matches(code);
    let country = code.get(..2).unwrap_or_default();
    let folded = match typed.contains(sign) {
        true => folded.trim_start_matches(country),
        false => folded,
    };
    Number::read(folded)
}

fn percent(typed: &str) -> Option<Number> {
    let number = Number::read(typed.trim_end_matches('%'))?;
    number.times(Number {
        digits: 1,
        places: 2,
    })
}

fn yes(typed: &str) -> Option<bool> {
    match typed.to_lowercase().as_str() {
        "yes" | "y" | "true" | "1" | "\u{2713}" | "\u{2714}" | "\u{2611}" => Some(true),
        "no" | "n" | "false" | "0" | "\u{2610}" => Some(false),
        _ => None,
    }
}

/// The account that `<@18>` stands for. Whether there is one, and who goes by a name, identity knows.
pub fn person(typed: &str) -> Option<AccountNumber> {
    let digits = typed.strip_prefix("<@")?.strip_suffix('>')?;
    let is_plain = digits.bytes().all(|byte| byte.is_ascii_digit());
    is_plain.then(|| digits.parse().ok()).flatten()
}

fn is_a_link(typed: &str) -> bool {
    let is_one_word = !typed.contains(char::is_whitespace);
    let has_a_scheme = ["://", "mailto:", "tel:"]
        .iter()
        .any(|mark| typed.contains(mark));
    let has_a_point = typed
        .split_once('.')
        .is_some_and(|(before, after)| !before.is_empty() & !after.is_empty());
    is_one_word & (has_a_scheme | has_a_point)
}

/// The choice that goes by a name, or went by it before.
pub fn choice_named<'c>(choices: &'c [Choice], name: &str) -> Option<&'c Choice> {
    let wanted = name.trim().to_lowercase();
    let goes_by = |name: &String| name.trim().to_lowercase() == wanted;
    let now = choices.iter().filter(|choice| goes_by(&choice.name));
    let offered = now.clone().find(|choice| !choice.removed);
    let before = || {
        choices
            .iter()
            .find(|choice| choice.was.iter().any(goes_by) & !choice.removed)
    };
    offered.or_else(before).or_else(|| now.clone().next())
}

/// What the columns of a table take and show, with the rules of kinds somebody made read once for all
/// their cells.
#[derive(Clone, Debug, Default)]
pub struct Rulebook {
    rules: BTreeMap<u32, Rules>,
}

impl Rulebook {
    pub fn of<'c>(columns: impl IntoIterator<Item = &'c Column>) -> Rulebook {
        let columns = columns.into_iter();
        let rules = columns.filter_map(|column| Some((column.column, Rules::of(column)?)));
        Rulebook {
            rules: rules.collect(),
        }
    }

    fn rules(&self, column: &Column) -> Option<&Rules> {
        self.rules.get(&column.column)
    }

    /// Whether a cell holds what its column takes. One with nothing in it does.
    fn fits(&self, column: &Column, cell: &Cell) -> bool {
        match self.rules(column) {
            Some(rules) => rules.takes(cell),
            None => is_of(&column.kind, cell),
        }
    }

    /// What `typed` is in a cell of `column`. What the column can't take stays as the words that were
    /// typed. `today` is the day it is for whoever types, where they say it.
    pub fn read(&self, column: &Column, typed: &str, today: Option<i32>) -> Cell {
        let cell = self.compared_with(column, typed, today);
        match self.fits(column, &cell) {
            true => cell,
            false => Cell::Text(typed.to_owned()),
        }
    }

    /// What a cell of `column` is held against where somebody says `typed`: a kind that takes 1 to 5
    /// has cells above 0 too.
    pub(crate) fn compared_with(&self, column: &Column, typed: &str, today: Option<i32>) -> Cell {
        let offered = self.rules(column).and_then(|rules| rules.offered(typed));
        read_as_kept(column, offered.unwrap_or(typed), today)
    }

    /// Whether a cell holds words that are none of what its column takes.
    pub fn is_unread(&self, column: &Column, cell: &Cell) -> bool {
        matches!(cell, Cell::Text(_)) & !self.fits(column, cell)
    }

    /// What a cell shows in place of its value.
    pub fn shown(&self, column: &Column, cell: &Cell) -> Option<String> {
        self.rules(column)?.shown(cell)
    }

    /// The link that a press beside the value opens.
    pub fn opened(&self, column: &Column, cell: &Cell) -> Option<String> {
        self.rules(column)?.opened(cell)
    }
}

fn read_as_kept(column: &Column, typed: &str, today: Option<i32>) -> Cell {
    let bare = typed.trim();
    if bare.is_empty() {
        return Cell::Empty;
    }
    let read = match &column.kind {
        Kind::Text | Kind::Calculates { .. } | Kind::Made(_) => None,
        Kind::Number { .. } => Number::read(bare).map(Cell::Number),
        Kind::Percent { .. } => percent(bare).map(Cell::Number),
        Kind::Money { currency } => amount(bare, currency).map(Cell::Number),
        Kind::Date { order } => {
            let order = order.unwrap_or_default();
            let written = Day::read(bare, order, today);
            let said = || {
                let span = Span::read(bare, order, today)?;
                (span.first == span.last).then_some(Day::from(span.first))
            };
            written.or_else(said).map(Cell::Day)
        }
        Kind::Time => day::time(bare).map(Cell::Time),
        Kind::YesNo => yes(bare).map(Cell::Yes),
        Kind::Choice => {
            choice_named(&column.choices, bare).map(|choice| Cell::Choice(choice.choice))
        }
        Kind::Person => person(bare).map(Cell::Person),
        Kind::File => (bare.starts_with("duck://")).then(|| Cell::Link(bare.to_owned())),
        Kind::Link => is_a_link(bare).then(|| Cell::Link(bare.to_owned())),
    };
    read.unwrap_or_else(|| Cell::Text(typed.to_owned()))
}

/// What `typed` is where a formula's result is shown as an amount, a percentage or a number.
pub(crate) fn shown_as_number(column: &Column, typed: &str) -> Option<Number> {
    let Kind::Calculates { shown, .. } = &column.kind else {
        return None;
    };
    match shown {
        Some(Shown::Money { currency }) => amount(typed, currency),
        Some(Shown::Percent { .. }) => percent(typed),
        Some(Shown::Number { .. }) | None => Number::read(typed),
    }
}

/// What a cell says, as somebody would type it.
pub fn text(column: &Column, cell: &Cell) -> String {
    match cell {
        Cell::Empty | Cell::Missing(_) => String::new(),
        Cell::Text(text) | Cell::Link(text) => text.clone(),
        Cell::Number(number) => match column.kind {
            Kind::Percent { .. } => as_percent(*number, None, ""),
            _ => number.to_string(),
        },
        Cell::Day(day) => day.to_string(),
        Cell::Time(at) => day::clock(*at),
        Cell::Yes(yes) => if *yes { "yes" } else { "no" }.to_owned(),
        Cell::Choice(number) => column
            .choices
            .iter()
            .find(|choice| choice.choice == *number)
            .map(|choice| choice.name.clone())
            .unwrap_or_default(),
        Cell::Person(account) => format!("<@{account}>"),
    }
}

fn as_percent(number: Number, places: Option<u8>, between: &str) -> String {
    let hundred = Number::from(100);
    let shown = number.times(hundred).unwrap_or(number);
    format!("{}%", shown.shown(places, between))
}

/// An amount with its sign before it.
pub fn as_money(number: Number, code: &str) -> String {
    let (sign, places) = currency(code);
    let amount = number.size().shown(Some(places), ",");
    let minus = if number.digits < 0 { "-" } else { "" };
    match sign == code {
        true => format!("{minus}{code} {amount}"),
        false => format!("{minus}{sign}{amount}"),
    }
}

/// A number as a column of this kind shows it.
pub fn shown_number(kind: &Kind, number: Number) -> String {
    match kind {
        Kind::Percent { places } => as_percent(number, *places, ","),
        Kind::Money { currency } => as_money(number, currency),
        Kind::Number { places } => number.shown(*places, ","),
        Kind::Calculates { shown, .. } => match shown {
            Some(Shown::Percent { places }) => as_percent(number, *places, ","),
            Some(Shown::Money { currency }) => as_money(number, currency),
            Some(Shown::Number { places }) => number.shown(*places, ","),
            None => match number.places > 2 {
                true => number.shown(Some(2), ","),
                false => number.shown(None, ","),
            },
        },
        _ => number.to_string(),
    }
}

/// Whether a cell holds what a kind is kept as. One with nothing in it does.
pub(crate) fn is_of(kind: &Kind, cell: &Cell) -> bool {
    let holds_none = matches!(cell, Cell::Empty | Cell::Missing(_));
    let is_worked_out = matches!(kind, Kind::Calculates { .. });
    let is_what_it_takes = matches!(
        (kind, cell),
        (Kind::Text, Cell::Text(_))
            | (
                Kind::Number { .. } | Kind::Percent { .. } | Kind::Money { .. },
                Cell::Number(_)
            )
            | (Kind::Date { .. }, Cell::Day(_))
            | (Kind::Time, Cell::Time(_))
            | (Kind::YesNo, Cell::Yes(_))
            | (Kind::Choice, Cell::Choice(_))
            | (Kind::Person, Cell::Person(_))
            | (Kind::File | Kind::Link, Cell::Link(_))
    );
    holds_none | is_worked_out | is_what_it_takes
}

/// The columns of a table, ready to read its rows by.
pub struct Sheet<'t> {
    columns: BTreeMap<u32, &'t Column>,
    formulas: BTreeMap<u32, Formula>,
    pub rulebook: Rulebook,
    /// The day it is for whoever looks.
    pub today: i32,
}

/// One row, read by its columns. What a formula of it came to is worked out once.
pub struct Line<'s, 't> {
    sheet: &'s Sheet<'t>,
    cells: &'s [Cell],
    worked: RefCell<BTreeMap<u32, Result<Cell, Fault>>>,
}

/// The number that `#5` stands for.
pub fn numbered(named: &str) -> Option<u32> {
    named.strip_prefix('#')?.parse().ok()
}

/// The column a name or `#` and its number stands for. A removed one is found by number alone.
pub fn column_of<'c>(columns: &'c [Column], gone: &'c [Column], named: &str) -> Option<&'c Column> {
    let named = named.trim();
    if let Some(number) = numbered(named) {
        let mut all = columns.iter().chain(gone);
        return all.find(|column| column.column == number);
    }
    let wanted = named.to_lowercase();
    columns
        .iter()
        .find(|column| column.name.trim().to_lowercase() == wanted)
}

impl<'t> Sheet<'t> {
    pub fn of(columns: impl IntoIterator<Item = &'t Column>, today: i32) -> Sheet<'t> {
        let columns: BTreeMap<u32, &Column> = columns
            .into_iter()
            .map(|column| (column.column, column))
            .collect();
        let formulas = columns.values().filter_map(|column| {
            let Kind::Calculates { formula, .. } = &column.kind else {
                return None;
            };
            Some((column.column, Formula::read(formula, &numbered).ok()?))
        });
        Sheet {
            formulas: formulas.collect(),
            rulebook: Rulebook::of(columns.values().copied()),
            columns,
            today,
        }
    }

    pub fn column(&self, number: u32) -> Option<&'t Column> {
        self.columns.get(&number).copied()
    }

    pub fn line<'s>(&'s self, cells: &'s [Cell]) -> Line<'s, 't> {
        Line {
            sheet: self,
            cells,
            worked: RefCell::default(),
        }
    }
}

static EMPTY: Cell = Cell::Empty;

impl<'s, 't> Line<'s, 't> {
    /// What stands in the cell of a column, as the column takes it now. Words that were kept before
    /// it took dates and lean on the day they were typed stay words: that day is not today.
    pub fn cell(&self, number: u32) -> Result<Cow<'s, Cell>, Fault> {
        let column = self.sheet.column(number).ok_or(Fault::Reference)?;
        if matches!(column.kind, Kind::Calculates { .. }) {
            return self.worked(number).map(Cow::Owned);
        }
        let at = number.wrapping_sub(1) as usize;
        let cell = self.cells.get(at).unwrap_or(&EMPTY);
        let rulebook = &self.sheet.rulebook;
        let stays_as_said = is_of(&column.kind, cell) | (column.kind == Kind::Text);
        Ok(match (rulebook.fits(column, cell), stays_as_said) {
            (true, _) => Cow::Borrowed(cell),
            (false, true) => Cow::Owned(Cell::Text(text(column, cell))),
            (false, false) => Cow::Owned(rulebook.read(column, &text(column, cell), None)),
        })
    }

    /// The same, with nothing where a formula comes to nothing.
    pub fn settled(&self, number: u32) -> Cow<'s, Cell> {
        self.cell(number).unwrap_or(Cow::Borrowed(&EMPTY))
    }

    /// The empty cell a formula divided by, where somebody can fill it in.
    pub fn lacks(&self, fault: Fault) -> Option<&'t Column> {
        let Fault::DividesByEmpty(number) = fault else {
            return None;
        };
        let column = self.sheet.column(number)?;
        let calculates = matches!(column.kind, Kind::Calculates { .. });
        (!calculates).then_some(column)
    }

    fn worked(&self, number: u32) -> Result<Cell, Fault> {
        if let Some(worked) = self.worked.borrow().get(&number) {
            return worked.clone();
        }
        let reads_itself = Err(Fault::Reference);
        self.worked.borrow_mut().insert(number, reads_itself);
        let formula = self.sheet.formulas.get(&number).ok_or(Fault::Reference)?;
        let worked = self.comes_to(formula);
        self.worked.borrow_mut().insert(number, worked.clone());
        worked
    }

    pub(crate) fn comes_to(&self, formula: &Formula) -> Result<Cell, Fault> {
        formula.worked(&|number| self.given(number), self.sheet.today)
    }

    fn given(&self, number: u32) -> Result<Cell, Fault> {
        let cell = self.cell(number)?;
        match (cell.as_ref(), self.sheet.column(number)) {
            (Cell::Choice(_), Some(column)) => Ok(Cell::Text(text(column, &cell))),
            _ => Ok(cell.into_owned()),
        }
    }

    /// What the cell of a column says, as somebody would type it, and what a spreadsheet says where a
    /// formula comes to nothing.
    pub fn text(&self, number: u32) -> String {
        let Some(column) = self.sheet.column(number) else {
            return String::new();
        };
        match self.cell(number) {
            Ok(cell) => text(column, &cell),
            Err(fault) => fault.code().to_owned(),
        }
    }

    /// What the cell of a column shows: amounts with their sign, digits in threes, and what the rules
    /// of a kind somebody made say.
    pub fn shown(&self, number: u32) -> String {
        let Some(column) = self.sheet.column(number) else {
            return String::new();
        };
        let cell = match self.cell(number) {
            Ok(cell) => cell,
            Err(fault) => return fault.code().to_owned(),
        };
        let by_rule = self.sheet.rulebook.shown(column, &cell);
        by_rule.unwrap_or_else(|| match cell.as_ref() {
            Cell::Number(number) => shown_number(&column.kind, *number),
            cell => text(column, cell),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::day::DayOrder;

    fn read(column: &Column, typed: &str, today: Option<i32>) -> Cell {
        Rulebook::of([column]).read(column, typed, today)
    }

    fn is_unread(column: &Column, cell: &Cell) -> bool {
        Rulebook::of([column]).is_unread(column, cell)
    }

    fn column(number: u32, name: &str, kind: Kind) -> Column {
        Column {
            column: number,
            name: name.into(),
            kind,
            ..Column::default()
        }
    }

    fn stage() -> Column {
        let choice = |choice, name: &str, was: &[&str]| Choice {
            choice,
            name: name.into(),
            was: was.iter().map(|was| (*was).into()).collect(),
            removed: false,
        };
        Column {
            choices: vec![choice(1, "Lead", &[]), choice(2, "Asleep", &["Quiet"])].into(),
            ..column(1, "Stage", Kind::Choice)
        }
    }

    #[test]
    fn a_line_says_which_empty_column_a_formula_of_it_divides_by() {
        let lacks = |formula: &str, cells: [&str; 3]| {
            let number = || Kind::Number { places: None };
            let each = Kind::Calculates {
                formula: formula.into(),
                shown: None,
            };
            let columns = [
                column(1, "Spent", number()),
                column(2, "Orders", number()),
                column(3, "Extra", number()),
                column(4, "Each order", each),
                column(
                    5,
                    "Calculated blank",
                    Kind::Calculates {
                        formula: "IF(FALSE, 1)".into(),
                        shown: None,
                    },
                ),
            ];
            let cells = cells.map(|typed| read(&columns[0], typed, None));
            let sheet = Sheet::of(&columns, 0);
            let line = sheet.line(&cells);
            let fault = line.cell(4).err()?;
            assert_eq!(line.text(4), fault.code());
            line.lacks(fault).map(|column| column.name.clone())
        };
        let orders = Some("Orders".to_owned());
        assert_eq!(lacks("{#1} / {#2}", ["12", "4", ""]), None);
        assert_eq!(lacks("{#1} / {#2}", ["12", "", ""]), orders);
        assert_eq!(lacks("{#1} / {#2}", ["", "", ""]), orders);
        assert_eq!(lacks("{#1} / {#2} + {#3}", ["12", "0", ""]), None);
        assert_eq!(lacks("MOD({#1}, {#2})", ["", "", ""]), orders);
        assert_eq!(lacks("1 / IF(FALSE, {#3}, {#2})", ["", "0", ""]), None);
        assert_eq!(lacks("1 / IF(FALSE, {#3}, {#2})", ["", "", ""]), orders);
        assert_eq!(
            lacks("1 / IFS(FALSE, {#3}, TRUE, {#2})", ["", "", ""]),
            orders
        );
        assert_eq!(
            lacks("MOD(1, IFERROR(1 / {#3}, {#2}))", ["", "", ""]),
            orders
        );
        assert_eq!(lacks("1 / ({#2} * 0)", ["", "", ""]), None);
        assert_eq!(lacks("1 / {#5}", ["", "", ""]), None);
        assert_eq!(lacks("AVERAGE({#3})", ["", "", ""]), None);
        assert_eq!(lacks("IFERROR(1 / {#3}, 1 / 0)", ["", "", ""]), None);
        assert_eq!(lacks("IFERROR({#1} / {#3}, 0) + 1", ["12", "4", ""]), None);
        assert_eq!(
            lacks("IFERROR({#1} / {#3}, 1 / {#2})", ["12", "", ""]),
            orders
        );
        assert_eq!(
            lacks("IFERROR({#1} / {#3}, 1) + VALUE(\"x\")", ["12", "4", ""]),
            None,
            "no other fault names a column"
        );
    }

    #[test]
    fn each_kind_takes_what_people_type_and_keeps_the_rest_as_words() {
        let money = Kind::Money {
            currency: "NZD".into(),
        };
        let date = Kind::Date {
            order: Some(DayOrder::DayFirst),
        };
        for (kind, typed, says) in [
            (Kind::Text, " as it is ", " as it is "),
            (Kind::Number { places: None }, "1,200", "1200"),
            (Kind::Percent { places: None }, "15%", "15%"),
            (Kind::Percent { places: None }, "15", "15%"),
            (money.clone(), "$1,240.50", "1240.5"),
            (money.clone(), "-$3", "-3"),
            (money.clone(), "NZ$12", "12"),
            (money.clone(), "12 NZD", "12"),
            (date.clone(), "28/08/2026", "2026-08-28"),
            (date.clone(), "today", "1970-01-01"),
            (Kind::Time, "7:30 am", "07:30"),
            (Kind::YesNo, "Y", "yes"),
            (Kind::Person, "<@18>", "<@18>"),
            (Kind::Link, "northside.example", "northside.example"),
        ] {
            let column = column(1, "Any", kind);
            let cell = read(&column, typed, Some(0));
            assert!(!is_unread(&column, &cell), "{typed}");
            assert_eq!(text(&column, &cell), says, "{typed}");
            assert_eq!(read(&column, &text(&column, &cell), None), cell, "{typed}");
        }
        for (kind, typed) in [
            (Kind::Number { places: None }, "about 12"),
            (money, "\u{20ac}12"),
            (date.clone(), "soon"),
            (date.clone(), "today"),
            (date, "28 Aug"),
            (Kind::Person, "Kai"),
            (Kind::Person, "18"),
            (Kind::File, "menu.pdf"),
            (Kind::Link, "ask them"),
        ] {
            let column = column(1, "Any", kind);
            let cell = read(&column, typed, None);
            assert_eq!(cell, Cell::Text(typed.into()));
            assert!(is_unread(&column, &cell));
        }
        let unread = read(&column(1, "Any", Kind::YesNo), "  ", None);
        assert_eq!(unread, Cell::Empty);
    }

    #[test]
    fn a_choice_is_found_by_the_name_it_had_before() {
        let stage = stage();
        assert_eq!(read(&stage, "quiet", None), Cell::Choice(2));
        assert_eq!(text(&stage, &Cell::Choice(2)), "Asleep");
        assert_eq!(read(&stage, "Won", None), Cell::Text("Won".into()));
    }

    #[test]
    fn a_cell_kept_before_its_column_took_something_else_is_read_as_what_it_takes_now() {
        let as_kind = |kind: Kind, cell: Cell| {
            let column = Column { kind, ..stage() };
            let columns = [column];
            let cells = [cell];
            let sheet = Sheet::of(&columns, 0);
            sheet.line(&cells).cell(1).unwrap().into_owned()
        };
        assert_eq!(
            as_kind(Kind::Text, Cell::Choice(2)),
            Cell::Text("Asleep".into())
        );
        assert_eq!(
            as_kind(Kind::Choice, Cell::Text("lead".into())),
            Cell::Choice(1)
        );
        let number = Kind::Number { places: None };
        assert_eq!(
            as_kind(number.clone(), Cell::Text("12".into())),
            Cell::Number(12.into())
        );
        assert_eq!(
            as_kind(number, Cell::Text("a dozen".into())),
            Cell::Text("a dozen".into())
        );
        let date = Kind::Date { order: None };
        assert_eq!(
            as_kind(date.clone(), Cell::Text("28 Aug 2026".into())),
            Cell::Day(Day::read("2026-08-28", DayOrder::DayFirst, None).unwrap())
        );
        for leans_on_its_day in ["28 Aug", "today"] {
            let words = Cell::Text(leans_on_its_day.into());
            assert_eq!(as_kind(date.clone(), words.clone()), words);
        }
        let half = Cell::Number(Number::read("0.5").unwrap());
        let percent = Kind::Percent { places: None };
        assert_eq!(as_kind(percent, half.clone()), half);
    }

    #[test]
    fn a_formula_reads_the_other_cells_and_one_that_reads_itself_comes_to_nothing() {
        let calculates = |formula: &str| Kind::Calculates {
            formula: formula.into(),
            shown: Some(Shown::Money {
                currency: "NZD".into(),
            }),
        };
        let columns = [
            column(1, "Spent", Kind::Number { places: None }),
            column(2, "Orders", Kind::Number { places: None }),
            column(3, "Each", calculates("{#1} / {#2}")),
            column(4, "Twice", calculates("{#3} * 2")),
            column(5, "Round", calculates("{#6}")),
            column(6, "And round", calculates("{#5} + 1")),
            column(7, "Lost", calculates("{#99}")),
        ];
        let cells = [Cell::Number(18240.into()), Cell::Number(152.into())];
        let sheet = Sheet::of(&columns, 0);
        let line = sheet.line(&cells);
        assert_eq!((line.text(3), line.text(4)), ("120".into(), "240".into()));
        assert_eq!(line.shown(4), "$240.00");
        for lost in [5, 6, 7] {
            assert_eq!(line.text(lost), "#REF!");
        }
        let none = [];
        assert_eq!(sheet.line(&none).text(3), "#DIV/0!");
        assert_eq!(sheet.line(&none).settled(3).as_ref(), &Cell::Empty);
    }

    #[test]
    fn a_long_chain_of_formulas_that_each_read_one_twice_is_worked_out_once() {
        let doubled = |number: u32| Kind::Calculates {
            formula: format!("{{#{}}} + {{#{}}}", number - 1, number - 1),
            shown: None,
        };
        let first = column(1, "First", Kind::Number { places: None });
        let rest = (2..=60).map(|number| column(number, &number.to_string(), doubled(number)));
        let columns: Vec<Column> = std::iter::once(first).chain(rest).collect();
        let cells = [Cell::Number(1.into())];
        let sheet = Sheet::of(&columns, 0);
        assert_eq!(sheet.line(&cells).text(60), (1_u64 << 59).to_string());
    }

    #[test]
    fn a_removed_column_is_found_by_its_number_alone() {
        let live = [column(1, "Name", Kind::Text)];
        let gone = [column(2, "Phone", Kind::Text)];
        let number = |named: &str| column_of(&live, &gone, named).map(|column| column.column);
        assert_eq!(number(" name "), Some(1));
        assert_eq!(number("#1"), Some(1));
        assert_eq!(number("#2"), Some(2));
        assert_eq!(number("Phone"), None);
    }

    #[test]
    fn money_goes_by_the_first_locales_region_before_its_language() {
        for (first, currency) in [
            ("ko", "KRW"),
            ("ja", "JPY"),
            ("ko-NZ", "NZD"),
            ("ko-US", "USD"),
            ("en_KR", "KRW"),
            ("fr-CA", "CAD"),
            ("de", "EUR"),
            ("ca", "USD"),
            ("zh-Hant-TW-u-nu-latn", "TWD"),
            ("en", "USD"),
        ] {
            assert_eq!(money_of(&[first.into(), "en-GB".into()]), currency);
        }
        assert_eq!(money_of(&[]), "USD");
    }

    #[test]
    fn money_shows_its_sign_and_the_digits_its_currency_has() {
        let shown = |typed: &str, code: &str| as_money(Number::read(typed).unwrap(), code);
        assert_eq!(shown("1240.5", "NZD"), "$1,240.50");
        assert_eq!(shown("-3", "EUR"), "-\u{20ac}3.00");
        assert_eq!(shown("9900", "KRW"), "\u{20a9}9,900");
        assert_eq!(shown("12", "CHF"), "CHF 12.00");
    }
}
