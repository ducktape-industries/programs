//! How a list goes on past an answer: the address of its next page, as the recipe says it is named.
use feeds::Next;
use serde_json::Value;

use crate::fetch::{Opened, joined};
use crate::forms::word_at;

/// The next page after `opened`, which is the `turned`th past the first, or none where the list ends.
pub(crate) fn after(
    next: &Next,
    first_page: &str,
    opened: &Opened,
    whole: &Value,
    turned: u32,
) -> Option<String> {
    match next {
        Next::LinkHeader => {
            let headers = opened.headers.iter();
            let links = headers.filter(|(name, _)| name.eq_ignore_ascii_case("link"));
            let named = links.filter_map(|(_, links)| next_of(links)).next()?;
            Some(joined(&opened.at, &named))
        }
        Next::Word { named, at } => {
            let word = word_at(whole, at)?;
            Some(with_parameter(first_page, named, &word))
        }
        Next::Page { named, first } => {
            let page = (first + turned + 1).to_string();
            Some(with_parameter(first_page, named, &page))
        }
    }
}

fn next_of(links: &str) -> Option<String> {
    let mut left = links;
    while let Some((_, after)) = left.split_once('<') {
        let (address, after) = after.split_once('>')?;
        let ends = after.find('<').unwrap_or(after.len());
        let is_next = ["rel=\"next\"", "rel=next"]
            .iter()
            .any(|rel| after[..ends].contains(rel));
        if is_next {
            return Some(address.to_owned());
        }
        left = after;
    }
    None
}

/// An address with a parameter saying this, in place of what it said there before.
pub(crate) fn with_parameter(address: &str, named: &str, said: &str) -> String {
    let (place, query) = address.split_once('?').unwrap_or((address, ""));
    let is_another = |one: &&str| {
        let name = one.split('=').next().unwrap_or_default();
        !name.is_empty() && name != named
    };
    let mut query: Vec<String> = query
        .split('&')
        .filter(is_another)
        .map(str::to_owned)
        .collect();
    query.push(format!("{named}={}", encoded(said)));
    format!("{place}?{}", query.join("&"))
}

/// A word as an address carries it.
pub(crate) fn encoded(word: &str) -> String {
    word.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                char::from(byte).to_string()
            }
            byte => format!("%{byte:02X}"),
        })
        .collect()
}
