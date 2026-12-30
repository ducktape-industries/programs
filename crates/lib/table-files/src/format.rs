//! What an Excel file's number formats say of a number: a day, a time, a share, an amount. A cell
//! names its format, and a day is only a number until that is read.
use std::collections::BTreeMap;

use crate::Wears;
use crate::xml::{Part, parts};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Format {
    #[default]
    Plain,
    Text,
    Day,
    Time,
    Number(Wears),
}

/// The formats a file's cells name by their place.
pub(crate) fn formats(styles: &str) -> Vec<Format> {
    let mut codes: BTreeMap<u32, String> = BTreeMap::new();
    let mut formats = Vec::new();
    let mut is_of_cells = false;
    for part in parts(styles) {
        match part {
            Part::Opens(element) => match element.name {
                "numFmt" => {
                    let id = element.number("numFmtId");
                    let code = element.said("formatCode");
                    codes.extend(id.zip(code));
                }
                "cellXfs" => is_of_cells = true,
                "xf" if is_of_cells => {
                    let id = element.number("numFmtId").unwrap_or(0);
                    formats.push(match codes.get(&id) {
                        Some(code) => of_code(code),
                        None => of_number(id),
                    });
                }
                _ => {}
            },
            Part::Ends("cellXfs") => is_of_cells = false,
            Part::Ends(_) | Part::Words(_) => {}
        }
    }
    formats
}

/// The formats every Excel has without a file saying them.
fn of_number(id: u32) -> Format {
    match id {
        5..=8 | 42 | 44 => Format::Number(Wears::Money("$".into())),
        9 | 10 => Format::Number(Wears::Percent),
        14..=17 | 22 | 27..=31 | 36 | 50..=54 | 57 | 58 => Format::Day,
        18..=21 | 32..=35 | 45..=47 | 55 | 56 => Format::Time,
        49 => Format::Text,
        _ => Format::Plain,
    }
}

const SIGNS: [(&str, &str); 6] = [
    ("\u{20ac}", "EUR"),
    ("\u{a3}", "GBP"),
    ("\u{20a9}", "KRW"),
    ("\u{ffe6}", "KRW"),
    ("\u{20b9}", "INR"),
    ("\u{20ab}", "VND"),
];

/// Whose money a sign is that several countries write, by the number Windows gives a country.
const BY_COUNTRY: [(&str, &str); 9] = [
    ("409", "USD"),
    ("1409", "NZD"),
    ("c09", "AUD"),
    ("1009", "CAD"),
    ("4809", "SGD"),
    ("c04", "HKD"),
    ("404", "TWD"),
    ("411", "JPY"),
    ("804", "CNY"),
];

/// `$NZ$-1409`, `$KRW` or `$€-2`, as they stand in brackets.
fn in_brackets(said: &str) -> Option<String> {
    let said = said.strip_prefix('$')?;
    let (sign, country) = said.rsplit_once('-').unwrap_or((said, ""));
    let sign = sign.trim();
    let is_a_code = (sign.len() == 3) & sign.bytes().all(|byte| byte.is_ascii_uppercase());
    let country = country.trim_start_matches('0').to_lowercase();
    let by_country = (BY_COUNTRY.iter()).find(|(number, _)| *number == country);
    match (is_a_code, sign, by_country) {
        (_, "", _) => None,
        (true, code, _) => Some(code.to_owned()),
        (false, _, Some((_, code))) => Some((*code).to_owned()),
        (false, sign, None) => Some(by_sign(sign).unwrap_or_else(|| sign.to_owned())),
    }
}

fn by_sign(text: &str) -> Option<String> {
    let known = SIGNS.iter().find(|(sign, _)| text.contains(sign));
    known.map(|(_, code)| (*code).to_owned())
}

fn of_code(code: &str) -> Format {
    let first = code.split(';').next().unwrap_or_default();
    if first.trim() == "@" {
        return Format::Text;
    }
    let mut bare = String::new();
    let mut money = None;
    let mut letters = first.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '"' => {
                let quoted: String = letters
                    .by_ref()
                    .take_while(|letter| *letter != '"')
                    .collect();
                money = money.or_else(|| signed(&quoted));
            }
            '[' => {
                let within: String = letters
                    .by_ref()
                    .take_while(|letter| *letter != ']')
                    .collect();
                money = money.or_else(|| in_brackets(&within));
                let counts_on = matches!(
                    within.to_lowercase().as_str(),
                    "h" | "hh" | "m" | "mm" | "s"
                );
                if counts_on {
                    bare.push_str(&within);
                }
            }
            '\\' | '_' | '*' => {
                let shown = letters.next().map(String::from).unwrap_or_default();
                if letter == '\\' {
                    money = money.or_else(|| signed(&shown));
                }
            }
            letter => bare.push(letter),
        }
    }
    let money = money.or_else(|| signed(&bare));
    let bare = bare.to_lowercase();
    if bare.contains("general") {
        return Format::Plain;
    }
    let has_a_day = bare.contains(['y', 'd']);
    let has_a_time = bare.contains(['h', 's']);
    let has_digits = bare.contains(['0', '#']);
    match (has_a_day, has_a_time, money) {
        (true, _, _) => Format::Day,
        (false, true, _) => Format::Time,
        _ if bare.contains('%') => Format::Number(Wears::Percent),
        (_, _, Some(money)) => Format::Number(Wears::Money(money)),
        _ if bare.contains('m') & !has_digits => Format::Day,
        _ => Format::Plain,
    }
}

fn signed(text: &str) -> Option<String> {
    let known = by_sign(text);
    let shared = ["$", "\u{a5}"].into_iter().find(|sign| text.contains(sign));
    known.or_else(|| shared.map(str::to_owned))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_says_what_its_number_is() {
        let money = |code: &str| Format::Number(Wears::Money(code.into()));
        for (code, is) in [
            ("dd/mm/yyyy", Format::Day),
            ("yyyy\"년\" m\"월\" d\"일\"", Format::Day),
            ("[$-409]d-mmm-yy;@", Format::Day),
            ("dd/mm/yyyy hh:mm", Format::Day),
            ("mmm", Format::Day),
            ("[h]:mm:ss", Format::Time),
            ("h:mm AM/PM", Format::Time),
            ("0.0%", Format::Number(Wears::Percent)),
            ("[$$-1409]#,##0.00", money("NZD")),
            ("[$NZD] #,##0.00", money("NZD")),
            ("\"$\"#,##0.00_);[Red](\"$\"#,##0.00)", money("$")),
            ("#,##0.00 [$\u{20ac}-407]", money("EUR")),
            ("[$\u{20a9}-412]#,##0", money("KRW")),
            ("#,##0", Format::Plain),
            ("0 \"days\"", Format::Plain),
            ("General", Format::Plain),
            ("[Red]0.00", Format::Plain),
            ("@", Format::Text),
        ] {
            assert_eq!(of_code(code), is, "{code}");
        }
    }
}
