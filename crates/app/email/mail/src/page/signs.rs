//! The signs a page writes by name or by number, read as a browser reads them (`&amp;`, `&#8217;`, `&nbsp`
//! without its semicolon), and which words are blank. The names are looked up in a table of our own (`names`):
//! mail-parser's is found by a hash as wide as the words of the computer that builds it, 64 bits, so a view or
//! a carrier, whose words have 32, finds next to none of its names while every test here finds them all.
use std::borrow::Cow;

use super::names::NAMES;

const WINDOWS_FROM_128: &str = "\u{20ac}\u{81}\u{201a}\u{192}\u{201e}\u{2026}\u{2020}\u{2021}\
    \u{2c6}\u{2030}\u{160}\u{2039}\u{152}\u{8d}\u{17d}\u{8f}\
    \u{90}\u{2018}\u{2019}\u{201c}\u{201d}\u{2022}\u{2013}\u{2014}\
    \u{2dc}\u{2122}\u{161}\u{203a}\u{153}\u{9d}\u{17e}\u{178}";

fn numbered(written: &str) -> Option<(char, &str)> {
    let (digits, radix) = match written.strip_prefix(['x', 'X']) {
        Some(digits) => (digits, 16),
        None => (written, 10),
    };
    let ends = digits.find(|c: char| !c.is_digit(radix));
    let (number, after) = digits.split_at(ends.unwrap_or(digits.len()));
    if number.is_empty() {
        return None;
    }
    let sign = match u32::from_str_radix(number, radix).unwrap_or(u32::MAX) {
        0 => None,
        number @ 128..=159 => WINDOWS_FROM_128.chars().nth(number as usize - 128),
        number => char::from_u32(number),
    };
    let sign = sign.unwrap_or(char::REPLACEMENT_CHARACTER);
    Some((sign, after.strip_prefix(';').unwrap_or(after)))
}

fn named(written: &str) -> Option<(&'static str, &str)> {
    let ends = written.find(|c: char| !c.is_ascii_alphanumeric());
    let ends = ends.unwrap_or(written.len());
    let has_its_semicolon = written[ends..].starts_with(';');
    let (name, after) = written.split_at(ends + usize::from(has_its_semicolon));
    let goes_on_in_an_address = !has_its_semicolon & after.starts_with('=');
    let at = NAMES.binary_search_by_key(&name, |(name, _)| *name).ok()?;
    (!goes_on_in_an_address).then_some((NAMES[at].1, after))
}

pub(crate) fn read(written: &str) -> Cow<'_, str> {
    let mut parts = written.split('&');
    let first = parts.next().unwrap_or_default();
    if first.len() == written.len() {
        return Cow::Borrowed(written);
    }
    let mut read = String::with_capacity(written.len());
    read.push_str(first);
    for part in parts {
        if let Some((sign, after)) = part.strip_prefix('#').and_then(numbered) {
            read.push(sign);
            read.push_str(after);
        } else {
            let (sign, after) = named(part).unwrap_or(("&", part));
            read.extend([sign, after]);
        }
    }
    Cow::Owned(read)
}

pub(super) fn is_blank(words: &str) -> bool {
    let has_no_width = |c: char| {
        matches!(
            c,
            '\u{ad}' | '\u{34f}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
        )
    };
    words.chars().all(|c| c.is_whitespace() | has_no_width(c))
}

#[cfg(test)]
#[path = "../tests/signs.rs"]
mod tests;
