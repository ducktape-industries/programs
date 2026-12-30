//! An `.xlsx` file: which sheets it has, the words they share, and each cell as what its format says.
use std::collections::BTreeMap;

use crate::format::{Format, formats};
use crate::xml::{Element, Part, parts, words};
use crate::zip::Folder;
use crate::{Cell, Is, Row, Sheet, Wears, own_row};

/// 1 January 1970, counted as Excel does from the turn of 1900.
const FIRST_DAY: i64 = 25_569;
/// How much later the count starts in a file made on an old Mac.
const FROM_1904: i64 = 1_462;
/// Excel has a 29 February in 1900, which no calendar has: days before it are one off.
const A_DAY_TOO_MANY: i64 = 60;
const A_DAY: f64 = 86_400.;

struct Book {
    shared: Vec<String>,
    formats: Vec<Format>,
    from: i64,
}

pub(crate) fn read(bytes: &[u8]) -> Option<Vec<Sheet>> {
    let folder = Folder::read(bytes)?;
    let start = related(&folder.words("_rels/.rels").unwrap_or_default(), "");
    let book = (start.values())
        .find(|path| path.ends_with("workbook.xml"))
        .cloned()
        .unwrap_or_else(|| "xl/workbook.xml".to_owned());
    let home = book
        .rsplit_once('/')
        .map_or("", |(home, _)| home)
        .to_owned();
    let name = book.rsplit('/').next()?;
    let words_of_book = folder.words(&book)?;
    let related = related(
        &folder.words(&in_folder(&home, &format!("_rels/{name}.rels")))?,
        &home,
    );
    let beside = |end: &str| {
        let path = related.values().find(|path| path.ends_with(end))?;
        folder.words(path)
    };
    let mut named = Vec::new();
    let mut from = FIRST_DAY;
    for part in parts(&words_of_book) {
        let Part::Opens(element) = part else { continue };
        match element.name {
            "workbookPr" if element.is_on("date1904") => from = FIRST_DAY - FROM_1904,
            "sheet" => {
                let is_shown = element.said("state").is_none_or(|state| state == "visible");
                let path = element.said("id").and_then(|id| related.get(&id));
                if let Some(path) = path.filter(|_| is_shown) {
                    named.push((element.said("name").unwrap_or_default(), path));
                }
            }
            _ => {}
        }
    }
    let shared = beside("sharedStrings.xml").map(|text| shared(&text));
    let read = Book {
        shared: shared.unwrap_or_default(),
        formats: beside("styles.xml")
            .map(|text| formats(&text))
            .unwrap_or_default(),
        from,
    };
    let sheets = named.into_iter().filter(|(_, path)| path.contains("sheet"));
    let sheets = sheets.map(|(name, path)| {
        let rows = read.rows(&folder.words(path)?);
        Some(Sheet { name, rows })
    });
    sheets.collect()
}

fn in_folder(home: &str, path: &str) -> String {
    let mut steps: Vec<&str> = home.split('/').filter(|step| !step.is_empty()).collect();
    if let Some(whole) = path.strip_prefix('/') {
        return whole.to_owned();
    }
    for step in path.split('/') {
        match step {
            ".." => {
                steps.pop();
            }
            "." | "" => {}
            step => steps.push(step),
        }
    }
    steps.join("/")
}

/// The files another one names, by the ids it gives them.
fn related(text: &str, home: &str) -> BTreeMap<String, String> {
    let named = parts(text).filter_map(|part| {
        let Part::Opens(element) = part else {
            return None;
        };
        let target = element.said("Target")?;
        Some((element.said("Id")?, in_folder(home, &target)))
    });
    named.collect()
}

/// The words cells share, which they name by number. What is drawn in several styles is one word, and
/// how a Japanese one is read aloud is none of it.
fn shared(text: &str) -> Vec<String> {
    let mut all = Vec::new();
    let mut one = String::new();
    let (mut is_word, mut is_aloud) = (false, false);
    for part in parts(text) {
        match part {
            Part::Opens(element) => match element.name {
                "si" => one.clear(),
                "t" => is_word = true,
                "rPh" => is_aloud = true,
                _ => {}
            },
            Part::Words(said) if is_word & !is_aloud => one.push_str(&words(said)),
            Part::Words(_) => {}
            Part::Ends("t") => is_word = false,
            Part::Ends("rPh") => is_aloud = false,
            Part::Ends("si") => all.push(std::mem::take(&mut one)),
            Part::Ends(_) => {}
        }
    }
    all
}

/// What is read of a cell until it ends.
#[derive(Default)]
struct Open {
    column: u32,
    kind: String,
    format: Option<usize>,
    value: String,
    formula: String,
    /// The number of a formula several cells share, written at the first of them alone.
    shares: Option<u32>,
}

/// Which words are read now.
enum Within {
    Value,
    Formula,
}

impl Book {
    fn rows(&self, text: &str) -> Vec<Row> {
        let mut rows = Vec::new();
        let mut row = Row::default();
        let mut open: Option<Open> = None;
        let mut within = None;
        let mut shared: BTreeMap<u32, (u32, Option<String>)> = BTreeMap::new();
        for part in parts(text) {
            match part {
                Part::Opens(element) => match element.name {
                    "row" => row.at = element.number("r").unwrap_or(row.at + 1),
                    "c" => open = Some(opened(&element, &row)),
                    "v" | "t" => within = Some(Within::Value),
                    "f" => {
                        within = Some(Within::Formula);
                        let is_shared = element.said("t").as_deref() == Some("shared");
                        if let Some(open) = open.as_mut().filter(|_| is_shared) {
                            open.shares = element.number("si");
                        }
                    }
                    _ => {}
                },
                Part::Words(said) => match (&within, &mut open) {
                    (Some(Within::Value), Some(open)) => open.value.push_str(&words(said)),
                    (Some(Within::Formula), Some(open)) => open.formula.push_str(&words(said)),
                    _ => {}
                },
                Part::Ends("v" | "t" | "f") => within = None,
                Part::Ends("c") => {
                    let Some(open) = open.take() else { continue };
                    let formula = match (open.shares, open.formula.is_empty()) {
                        (None, true) => None,
                        (None, false) => own_row::of(&open.formula, row.at),
                        (Some(number), false) => {
                            let formula = own_row::of(&open.formula, row.at);
                            shared.insert(number, (open.column, formula.clone()));
                            formula
                        }
                        (Some(number), true) => (shared.get(&number))
                            .filter(|(column, _)| *column == open.column)
                            .and_then(|(_, formula)| formula.clone()),
                    };
                    let place = (open.column.max(1) - 1) as usize;
                    if row.cells.len() <= place {
                        row.cells.resize_with(place + 1, Cell::default);
                    }
                    let (is, wears) = self.said(&open);
                    row.cells[place] = Cell { is, wears, formula };
                }
                Part::Ends("row") => {
                    let at = row.at;
                    let cells = std::mem::take(&mut row.cells);
                    let holds_something = cells.iter().any(|cell| !cell.is.is_nothing());
                    if holds_something {
                        rows.push(Row { at, cells });
                    }
                }
                Part::Ends("sheetData") => break,
                Part::Ends(_) => {}
            }
        }
        rows
    }

    fn said(&self, open: &Open) -> (Is, Wears) {
        let text = || match open.value.trim().is_empty() {
            true => Is::Nothing,
            false => Is::Text(open.value.clone()),
        };
        let is = match open.kind.as_str() {
            "s" => {
                let number: Option<usize> = open.value.trim().parse().ok();
                let shared = number.and_then(|number| self.shared.get(number));
                match shared.filter(|text| !text.trim().is_empty()) {
                    Some(text) => Is::Text(text.clone()),
                    None => Is::Nothing,
                }
            }
            "b" => Is::Yes(open.value.trim() == "1"),
            "e" => Is::Fault(open.value.clone()),
            "str" | "inlineStr" => text(),
            "d" => iso(open.value.trim()).unwrap_or_else(text),
            _ => return self.counted(open).unwrap_or_else(|| (text(), Wears::Plain)),
        };
        (is, Wears::Plain)
    }

    fn counted(&self, open: &Open) -> Option<(Is, Wears)> {
        let number: f64 = open.value.trim().parse().ok()?;
        let format = open.format.and_then(|at| self.formats.get(at));
        let plain = Is::Number(plain(number)?);
        Some(match format {
            Some(Format::Day) if number >= 0. => (self.day(number), Wears::Plain),
            Some(Format::Time) if (0. ..1.).contains(&number) => {
                let second = (number * A_DAY).round() as u32;
                (Is::Time(second.min(86_399)), Wears::Plain)
            }
            Some(Format::Number(wears)) => (plain, wears.clone()),
            _ => (plain, Wears::Plain),
        })
    }

    fn day(&self, number: f64) -> Is {
        let seconds = (number * A_DAY).round() as i64;
        let (day, second) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
        let counts_from_1900 = self.from == FIRST_DAY;
        let is_before = counts_from_1900 & (day < A_DAY_TOO_MANY);
        let day = day - self.from + i64::from(is_before);
        let at = (second > 0).then_some(second as u32);
        match i32::try_from(day) {
            Ok(day) => Is::Day(day, at),
            Err(_) => Is::Nothing,
        }
    }
}

fn opened(element: &Element, row: &Row) -> Open {
    let named = element.said("r");
    let place = named.as_deref().and_then(own_row::place);
    Open {
        column: place.map_or(row.cells.len() as u32 + 1, |(column, _)| column),
        kind: element.said("t").unwrap_or_default(),
        format: element.number("s"),
        ..Open::default()
    }
}

/// `2026-08-28T10:30:00`, as a few programs write a day.
fn iso(said: &str) -> Option<Is> {
    let (day, time) = match said.split_once('T') {
        Some((day, time)) => (day, Some(time)),
        None => (said, None),
    };
    let mut numbers = day.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (numbers.next()??, numbers.next()??, numbers.next()??);
    let at = time.and_then(|time| {
        let mut parts = time.trim_end_matches('Z').split(':');
        let mut next = || parts.next().and_then(|part| part.parse::<f64>().ok());
        let (hour, minute) = (next()?, next()?);
        Some((hour * 3600. + minute * 60. + next().unwrap_or(0.)) as u32)
    });
    let day = i32::try_from(days(year, month, day)).ok()?;
    Some(Is::Day(day, at.filter(|at| *at > 0)))
}

/// Days from 1 January 1970, by the calendar with March as its first month.
fn days(year: i64, month: i64, day: i64) -> i64 {
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// A number with the fifteen digits Excel keeps, and no power of ten.
fn plain(number: f64) -> Option<String> {
    if !number.is_finite() {
        return None;
    }
    let written = format!("{number:.14e}");
    let (digits, power) = written.split_once('e')?;
    let power: i32 = power.parse().ok()?;
    let is_less = digits.starts_with('-');
    let digits: String = digits.chars().filter(char::is_ascii_digit).collect();
    let digits = digits.trim_end_matches('0');
    if digits.is_empty() {
        return Some("0".to_owned());
    }
    let point = power + 1;
    let whole = match usize::try_from(point) {
        Ok(point) if point >= digits.len() => {
            format!("{digits}{}", "0".repeat(point - digits.len()))
        }
        Ok(point) if point > 0 => format!("{}.{}", &digits[..point], &digits[point..]),
        _ => format!("0.{}{digits}", "0".repeat(point.unsigned_abs() as usize)),
    };
    let minus = if is_less { "-" } else { "" };
    Some(format!("{minus}{whole}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_the_digits_the_file_shows() {
        for (number, is) in [
            (3_120.499_999_999_999_5, "3120.5"),
            (0.1 + 0.2, "0.3"),
            (1240., "1240"),
            (-0.005, "-0.005"),
            (1.2e-7, "0.00000012"),
            (6.02e20, "602000000000000000000"),
            (0., "0"),
        ] {
            assert_eq!(plain(number).as_deref(), Some(is));
        }
        assert_eq!(plain(f64::NAN), None);
    }

    #[test]
    fn a_path_is_found_from_the_file_that_names_it() {
        assert_eq!(
            in_folder("xl", "worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(in_folder("xl", "/xl/styles.xml"), "xl/styles.xml");
        assert_eq!(
            in_folder("xl/worksheets", "../media/a.png"),
            "xl/media/a.png"
        );
    }
}
