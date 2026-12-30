//! Rows written as an Excel or a CSV file.
use std::fmt::Write as _;

use crate::xml::kept;
use crate::zip::packed;

/// How a column's cells are drawn there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wears {
    Plain,
    /// With as many digits after the point as each has, or this many.
    Number(Option<u8>),
    Percent(Option<u8>),
    /// A currency by its three letters, and the digits after the point.
    Money(String, u8),
    Day,
    DayAndTime,
    Time,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub wears: Wears,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Holds {
    #[default]
    Nothing,
    Text(String),
    /// In plain digits.
    Number(String),
    /// A day from 1900 on, before which Excel has none, and the second of it.
    Day(i32, Option<u32>),
    Time(u32),
    Yes(bool),
}

/// A cell to write: what it holds, and the formula it comes from. `{#3}` in that is the third column
/// written, of the same row.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    pub holds: Holds,
    pub formula: Option<String>,
}

const SPREADSHEET: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RELATED: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PACKAGE: &str = "http://schemas.openxmlformats.org/package/2006";
const TYPE: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml";
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
/// 1 January 1970, as Excel counts days.
const FIRST_DAY: i64 = 25_569;
/// 1 March 1900 there. Before it a day counts one less, since Excel has a 29 February in that year.
const A_DAY_TOO_MANY: i64 = 61;
/// Formats below this number are Excel's own.
const OUR_FORMATS: usize = 164;
const LONGEST_NAME: usize = 31;
/// How many letters wide a column is at least, and at most.
const WIDE: (usize, usize) = (9, 48);
/// How many digits after the point a plain number is given room for.
const PLAIN_PLACES: usize = 8;

fn letters(mut column: usize) -> String {
    let mut out = Vec::new();
    while column > 0 {
        column -= 1;
        out.push(b'A' + (column % 26) as u8);
        column /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

fn digits(places: Option<u8>) -> String {
    match places {
        None => String::new(),
        Some(0) => "0".to_owned(),
        Some(places) => format!("0.{}", "0".repeat(usize::from(places))),
    }
}

fn code(wears: &Wears) -> String {
    match wears {
        Wears::Plain | Wears::Number(None) => "General".to_owned(),
        Wears::Number(places) => format!("#,##{}", digits(*places)),
        Wears::Percent(places) => format!("{}%", digits(Some(places.unwrap_or(0)))),
        Wears::Money(currency, places) => {
            format!("[${currency}] #,##{}", digits(Some(*places)))
        }
        Wears::Day => "yyyy\\-mm\\-dd".to_owned(),
        Wears::DayAndTime => "yyyy\\-mm\\-dd hh:mm".to_owned(),
        Wears::Time => "hh:mm".to_owned(),
    }
}

/// A sheet's name as Excel takes one: some letters are not for it, and it is short.
fn sheet_name(name: &str) -> String {
    let bare: String = (name.chars())
        .filter(|letter| !matches!(letter, '[' | ']' | ':' | '*' | '?' | '/' | '\\' | '\''))
        .take(LONGEST_NAME)
        .collect();
    match bare.trim().is_empty() {
        true => "Table".to_owned(),
        false => bare,
    }
}

/// How many letters wide words stand. The wide ones, as of Korean, take the room of two.
fn across(text: &str) -> usize {
    let lines = text.lines().map(|line| {
        let letters = line.chars();
        letters
            .map(|letter| 2 - usize::from(letter.is_ascii()))
            .sum()
    });
    lines.max().unwrap_or_default()
}

/// How many letters wide a cell stands as its column draws it.
fn drawn(holds: &Holds, wears: &Wears) -> usize {
    let number = match holds {
        Holds::Nothing => return 0,
        Holds::Text(text) => return across(text),
        Holds::Number(number) => number,
        Holds::Day(_, None) => return 10,
        Holds::Day(_, Some(_)) => return 16,
        Holds::Time(_) | Holds::Yes(_) => return 5,
    };
    let whole = number.split('.').next().unwrap_or_default().len();
    let has = (number.len() - whole).min(PLAIN_PLACES + 1);
    let (sign, places) = match wears {
        Wears::Money(currency, places) => (currency.len() + 1, Some(*places)),
        Wears::Number(places) => (0, *places),
        Wears::Percent(places) => (3, *places),
        _ => (0, None),
    };
    let point = places.map_or(has, |places| usize::from(places) + 1);
    sign + whole + whole / 3 + point
}

/// How wide a column stands: a number or a day without room for all of it comes out as `####`.
fn width(at: usize, column: &Column, rows: &[Vec<Said>]) -> usize {
    let cells = rows.iter().filter_map(|row| row.get(at));
    let cells = cells.map(|said| drawn(&said.holds, &column.wears));
    let widest = cells.chain([across(&column.name)]).max();
    (widest.unwrap_or_default() + 2).clamp(WIDE.0, WIDE.1)
}

/// Which row a formula stands in, put to the columns it reads.
fn over_row(formula: &str, row: usize) -> String {
    let mut out = String::new();
    let mut rest = formula;
    while let Some((before, after)) = rest.split_once("{#") {
        out.push_str(before);
        let Some((column, after)) = after.split_once('}') else {
            break;
        };
        let column = column.parse().unwrap_or_default();
        let _ = write!(out, "{}{row}", letters(column));
        rest = after;
    }
    out.push_str(rest);
    out
}

fn cell(out: &mut String, place: &str, style: usize, said: &Said, row: usize) {
    let formula = (said.formula.as_deref()).map(|formula| kept(&over_row(formula, row)));
    let formula = formula
        .map(|formula| format!("<f>{formula}</f>"))
        .unwrap_or_default();
    let day = |day: i32, at: Option<u32>| {
        let whole = i64::from(day) + FIRST_DAY;
        let whole = whole - i64::from(whole < A_DAY_TOO_MANY);
        match at {
            None => whole.to_string(),
            Some(at) => (whole as f64 + f64::from(at) / 86_400.).to_string(),
        }
    };
    let (kind, value) = match &said.holds {
        Holds::Nothing if formula.is_empty() => return,
        Holds::Nothing => ("", String::new()),
        Holds::Text(text) if formula.is_empty() => {
            let _ = write!(
                out,
                "<c r=\"{place}\" s=\"{style}\" t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
                kept(text)
            );
            return;
        }
        Holds::Text(text) => (" t=\"str\"", kept(text)),
        Holds::Number(number) => ("", number.clone()),
        Holds::Day(on, at) => ("", day(*on, *at)),
        Holds::Time(at) => ("", (f64::from(*at) / 86_400.).to_string()),
        Holds::Yes(yes) => (" t=\"b\"", u8::from(*yes).to_string()),
    };
    let _ = write!(
        out,
        "<c r=\"{place}\" s=\"{style}\"{kind}>{formula}<v>{value}</v></c>"
    );
}

/// An `.xlsx` file of one sheet, its first row the columns' names.
pub fn excel(name: &str, columns: &[Column], rows: &[Vec<Said>]) -> Vec<u8> {
    let name = kept(&sheet_name(name));
    let mut sheet = format!(
        "{HEAD}<worksheet xmlns=\"{SPREADSHEET}\"><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>"
    );
    let mut widths = String::new();
    for (at, column) in columns.iter().enumerate() {
        let (place, width) = (at + 1, width(at, column, rows));
        let _ = write!(
            widths,
            "<col min=\"{place}\" max=\"{place}\" width=\"{width}\" customWidth=\"1\"/>"
        );
    }
    if !widths.is_empty() {
        let _ = write!(sheet, "<cols>{widths}</cols>");
    }
    sheet.push_str("<sheetData><row r=\"1\">");
    for (at, column) in columns.iter().enumerate() {
        let head = Said {
            holds: Holds::Text(column.name.clone()),
            formula: None,
        };
        cell(&mut sheet, &format!("{}1", letters(at + 1)), 1, &head, 1);
    }
    sheet.push_str("</row>");
    for (at, said) in rows.iter().enumerate() {
        let row = at + 2;
        let _ = write!(sheet, "<row r=\"{row}\">");
        for (at, said) in said.iter().enumerate() {
            cell(
                &mut sheet,
                &format!("{}{row}", letters(at + 1)),
                at + 2,
                said,
                row,
            );
        }
        sheet.push_str("</row>");
    }
    let last = letters(columns.len().max(1));
    let _ = write!(
        sheet,
        "</sheetData><autoFilter ref=\"A1:{last}{}\"/></worksheet>",
        rows.len() + 1
    );
    let mut formats = String::new();
    let mut styles = String::new();
    for (at, column) in columns.iter().enumerate() {
        let id = OUR_FORMATS + at;
        let _ = write!(
            formats,
            "<numFmt numFmtId=\"{id}\" formatCode=\"{}\"/>",
            kept(&code(&column.wears))
        );
        let _ = write!(
            styles,
            "<xf numFmtId=\"{id}\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>"
        );
    }
    let count = columns.len();
    let formats = match count {
        0 => String::new(),
        _ => format!("<numFmts count=\"{count}\">{formats}</numFmts>"),
    };
    let styles = format!(
        "{HEAD}<styleSheet xmlns=\"{SPREADSHEET}\">{formats}<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"{}\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>{styles}</cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>",
        count + 2
    );
    let named = |id: &str, kind: &str, target: &str| {
        format!("<Relationship Id=\"{id}\" Type=\"{RELATED}/{kind}\" Target=\"{target}\"/>")
    };
    let relations = |named: String| {
        format!("{HEAD}<Relationships xmlns=\"{PACKAGE}/relationships\">{named}</Relationships>")
    };
    let beside = named("rId1", "worksheet", "worksheets/sheet1.xml")
        + &named("rId2", "styles", "styles.xml");
    packed(&[
        (
            "[Content_Types].xml",
            format!(
                "{HEAD}<Types xmlns=\"{PACKAGE}/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"{TYPE}.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"{TYPE}.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"{TYPE}.styles+xml\"/></Types>"
            ),
        ),
        (
            "_rels/.rels",
            relations(named("rId1", "officeDocument", "xl/workbook.xml")),
        ),
        (
            "xl/workbook.xml",
            format!(
                "{HEAD}<workbook xmlns=\"{SPREADSHEET}\" xmlns:r=\"{RELATED}\"><sheets><sheet name=\"{name}\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
            ),
        ),
        ("xl/_rels/workbook.xml.rels", relations(beside)),
        ("xl/styles.xml", styles),
        ("xl/worksheets/sheet1.xml", sheet),
    ])
}

/// A CSV file in UTF-8, with the mark Excel knows that by.
pub fn csv(rows: impl IntoIterator<Item = Vec<String>>) -> Vec<u8> {
    let mut out = "\u{feff}".to_owned();
    for row in rows {
        for (at, word) in row.iter().enumerate() {
            if at > 0 {
                out.push(',');
            }
            match word.contains(['"', ',', '\n', '\r', ';']) {
                true => {
                    let _ = write!(out, "\"{}\"", word.replace('"', "\"\""));
                }
                false => out.push_str(word),
            }
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::{Column, Holds, Said, Wears, width};

    #[test]
    fn a_column_has_room_for_the_widest_of_its_cells_as_they_are_drawn() {
        let wide = |wears: Wears, holds: &[Holds]| {
            let column = Column {
                name: "Spent".into(),
                wears,
            };
            let row = |holds: &Holds| {
                vec![Said {
                    holds: holds.clone(),
                    formula: None,
                }]
            };
            let rows: Vec<Vec<Said>> = holds.iter().map(row).collect();
            width(0, &column, &rows)
        };
        let number = |digits: &str| Holds::Number(digits.into());
        let money = Wears::Money("NZD".into(), 2);
        assert!(wide(money, &[number("41737119.5"), Holds::Nothing]) > "NZD 41,737,119.50".len());
        assert!(wide(Wears::Day, &[Holds::Day(20_808, None)]) > "2026-12-21".len());
        let long = Holds::Text("so ".repeat(60));
        assert_eq!(wide(Wears::Plain, &[long]), 48);
        assert_eq!(wide(Wears::Plain, &[Holds::Text("서울 도매상".into())]), 13);
        assert_eq!(wide(Wears::Plain, &[]), 9);
    }
}
