//! One item of an answer, whatever form it came in, as a JSON value: a name a recipe's path steps
//! by leads to what stands under it, and an element's own text or a value beside its parameters
//! stands under the empty name.
use serde_json::Value;

/// All that stands at a path: steps apart by dots, `*` for each of a list. A name that has dots of
/// its own is tried whole first.
pub(crate) fn at_path<'a>(value: &'a Value, path: &str) -> Vec<&'a Value> {
    if path.is_empty() {
        return vec![value];
    }
    match value {
        Value::Object(held) => {
            if let Some(whole) = held.get(path) {
                return vec![whole];
            }
            let Some((step, rest)) = path.split_once('.') else {
                return Vec::new();
            };
            held.get(step)
                .map(|under| at_path(under, rest))
                .unwrap_or_default()
        }
        Value::Array(list) => {
            let (step, rest) = path.split_once('.').unwrap_or((path, ""));
            match (step, step.parse::<usize>()) {
                ("*", _) => list.iter().flat_map(|one| at_path(one, rest)).collect(),
                (_, Ok(place)) => list
                    .get(place)
                    .map(|one| at_path(one, rest))
                    .unwrap_or_default(),
                _ => {
                    let mut each = list.iter().map(|one| at_path(one, path));
                    each.find(|found| !found.is_empty()).unwrap_or_default()
                }
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => Vec::new(),
    }
}

/// What stands first at any of the places a path names between bars, whether or not it says anything.
pub(crate) fn found<'a>(item: &'a Value, places: &str) -> Vec<&'a Value> {
    let mut found = places.split('|').map(|path| at_path(item, path));
    let says_something = |values: &Vec<&Value>| values.iter().any(|value| said(value).is_some());
    found.find(says_something).unwrap_or_default()
}

/// Whether anything but nothing, no or an empty value stands at a place.
pub(crate) fn holds_something(item: &Value, places: &str) -> bool {
    let mut held = places.split('|').flat_map(|path| at_path(item, path));
    held.any(|value| match value {
        Value::Null | Value::Bool(false) => false,
        Value::String(text) => !text.is_empty(),
        Value::Array(list) => !list.is_empty(),
        Value::Object(held) => !held.is_empty(),
        Value::Bool(true) | Value::Number(_) => true,
    })
}

/// Whether an item has a place for a part, be it empty: a step that ends early at nothing was there.
pub(crate) fn has(item: &Value, places: &str) -> bool {
    if places.contains('{') {
        let there = |hole: &str| has(item, hole).then(String::new);
        return feeds::recipe::filled(places, there).is_some();
    }
    places.split('|').any(|path| {
        let mut value = item;
        let mut left = path;
        loop {
            if !at_path(value, left).is_empty() {
                return true;
            }
            let Some((step, rest)) = left.split_once('.') else {
                return false;
            };
            match at_path(value, step).first() {
                Some(Value::Null) => return true,
                Some(Value::Array(list)) if list.is_empty() => return true,
                Some(under) => (value, left) = (under, rest),
                None => return false,
            }
        }
    })
}

/// What a value says in words, or none where it says nothing.
pub(crate) fn said(value: &Value) -> Option<String> {
    let text = match value {
        Value::Null => return None,
        Value::Bool(yes) => yes.to_string(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.trim().to_owned(),
        Value::Object(held) => return held.get("").and_then(said),
        Value::Array(list) => {
            let said: Vec<String> = list.iter().filter_map(said).collect();
            said.join(", ")
        }
    };
    (!text.is_empty()).then_some(text)
}

/// What an item says at a part's place, or put together by one: `{name}` in it is what the item
/// says there.
pub(crate) fn part(item: &Value, place: &str) -> Option<String> {
    if place.is_empty() {
        return None;
    }
    if place.contains('{') {
        return feeds::recipe::filled(place, |hole| part(item, hole));
    }
    let said: Vec<String> = found(item, place).into_iter().filter_map(said).collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// Text as a person reads it: marks of HTML left out, and what they stand for put back.
pub(crate) fn plain(text: &str) -> String {
    let mut plain = String::new();
    let mut left = text;
    while let Some(at) = left.find(['<', '&']) {
        plain.push_str(&left[..at]);
        left = &left[at..];
        let (stands_for, rest) = match left.starts_with('<') {
            true => mark(left),
            false => letter(left),
        };
        plain.push_str(&stands_for);
        left = rest;
    }
    plain.push_str(left);
    plain
}

/// The marks that are HTML's, since text is also written with others such as `Vec<String>`.
const MARKS: [&str; 45] = [
    "a",
    "abbr",
    "address",
    "article",
    "b",
    "blockquote",
    "br",
    "center",
    "cite",
    "code",
    "dd",
    "del",
    "div",
    "dl",
    "dt",
    "em",
    "figure",
    "figcaption",
    "font",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "iframe",
    "img",
    "li",
    "ol",
    "p",
    "pre",
    "s",
    "section",
    "small",
    "span",
    "strong",
    "sub",
    "sup",
    "table",
    "td",
    "tr",
    "u",
    "ul",
];

fn mark(text: &str) -> (String, &str) {
    if text.starts_with("<!--") {
        let after = text.split_once("-->").map_or("", |(_, after)| after);
        return (String::new(), after);
    }
    let inside = text[1..].strip_prefix('/').unwrap_or(&text[1..]);
    let named = inside
        .find(|letter: char| !letter.is_ascii_alphanumeric())
        .map(|end| inside[..end].to_ascii_lowercase());
    let is_a_mark = named.is_some_and(|named| MARKS.contains(&named.as_str()));
    match text.find('>').filter(|_| is_a_mark) {
        Some(end) => (" ".to_owned(), &text[end + 1..]),
        None => ("<".to_owned(), &text[1..]),
    }
}

fn letter(text: &str) -> (String, &str) {
    let as_it_is = ("&".to_owned(), &text[1..]);
    let Some(end) = text.find(';').filter(|end| *end <= 10) else {
        return as_it_is;
    };
    let named = &text[1..end];
    let numbered = || {
        let number = named.strip_prefix('#')?;
        let number = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        char::from_u32(number)
    };
    let letter = match named {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some(' '),
        _ => numbered(),
    };
    letter.map_or(as_it_is, |letter| (letter.to_string(), &text[end + 1..]))
}

/// Every place in an item that says something, with what it says, for a person to choose among.
pub(crate) fn places(item: &Value) -> Vec<(String, String)> {
    let mut places = Vec::new();
    gather(item, String::new(), &mut places);
    places
}

fn gather(value: &Value, path: String, places: &mut Vec<(String, String)>) {
    let under = |step: &str| match path.is_empty() {
        true => step.to_owned(),
        false => format!("{path}.{step}"),
    };
    match value {
        Value::Object(held) => {
            for (step, value) in held {
                match step.is_empty() {
                    true => places.extend(said(value).map(|said| (path.clone(), said))),
                    false => gather(value, under(step), places),
                }
            }
        }
        Value::Array(list) => {
            let is_of_words = list.iter().all(|one| !one.is_object() && !one.is_array());
            match (is_of_words, list.first()) {
                (true, _) => places.extend(said(value).map(|said| (path, said))),
                (false, Some(first)) => gather(first, under("0"), places),
                (false, None) => {}
            }
        }
        value => places.extend(said(value).map(|said| (path, said))),
    }
}
