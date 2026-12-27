//! The forms an answer comes in, each read into items: JSON as it is, a sheet's rows by the names on
//! top, a calendar's events and an XML file's elements by theirs.
use feeds::{Form, Recipe, known};
use serde_json::{Map, Value};

use crate::calendar::{self, Calendar};
use crate::items::{at_path, found, said};

/// An answer read: its items, and for JSON the whole of it, where a word for the next page may stand.
pub(crate) struct Listed {
    pub items: Vec<Value>,
    pub whole: Value,
    pub calendar: Calendar,
}

fn only(items: Vec<Value>) -> Listed {
    Listed {
        items,
        whole: Value::Null,
        calendar: Calendar::default(),
    }
}

/// What an answer lists at `now`, or why it does not read as its recipe's form.
pub(crate) fn listed(form: &Form, text: &str, now: u64) -> Result<Listed, String> {
    match form {
        Form::Json { items } => json(items, text),
        Form::Csv => Ok(only(sheet(text)?)),
        Form::Calendar => {
            let calendar = calendar::read(text)?;
            Ok(Listed {
                items: calendar.items(now),
                whole: Value::Null,
                calendar,
            })
        }
        Form::Xml { items } => Ok(only(xml(items, text)?)),
    }
}

fn json(items: &str, text: &str) -> Result<Listed, String> {
    let whole: Value = serde_json::from_str(text).map_err(|_| "it is no JSON".to_owned())?;
    let list = match at_path(&whole, items).as_slice() {
        [Value::Array(list)] => list.clone(),
        several @ [_, _, ..] => several.iter().map(|item| (*item).clone()).collect(),
        [] | [_] => {
            return Err(match items {
                "" => "it is no list".to_owned(),
                path => format!("it has no list at {path}"),
            });
        }
    };
    Ok(Listed {
        items: list,
        whole,
        calendar: Calendar::default(),
    })
}

/// A sheet's rows, each cell apart by commas and in quotes where it holds one itself.
pub(crate) fn rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        match (quoted, letter) {
            (true, '"') if letters.peek() == Some(&'"') => {
                letters.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (true, letter) => cell.push(letter),
            (false, '"') if cell.is_empty() => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut cell)),
            (false, '\r') => {}
            (false, '\n') => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            (false, letter) => cell.push(letter),
        }
    }
    let has_a_last_row = !row.is_empty() || !cell.is_empty();
    if has_a_last_row {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    rows
}

pub(crate) fn columns(text: &str) -> Vec<String> {
    let top = rows(text).into_iter().next().unwrap_or_default();
    top.into_iter().map(|name| name.trim().to_owned()).collect()
}

fn sheet(text: &str) -> Result<Vec<Value>, String> {
    let names = columns(text);
    if names.len() < 2 {
        return Err("it is no sheet with a row of names on top".to_owned());
    }
    let row = |cells: Vec<String>| {
        let named = names.iter().cloned().zip(cells);
        Value::Object(
            named
                .map(|(name, cell)| (name, Value::String(cell)))
                .collect(),
        )
    };
    Ok(rows(text).into_iter().skip(1).map(row).collect())
}

fn xml(items: &str, text: &str) -> Result<Vec<Value>, String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let document = roxmltree::Document::parse_with_options(text, options)
        .map_err(|error| format!("it is no XML, {error}"))?;
    let root = element(document.root_element());
    let mut lists = items.split('|').map(|path| found_elements(&root, path));
    Ok(lists.find(|list| !list.is_empty()).unwrap_or_default())
}

fn found_elements(root: &Value, path: &str) -> Vec<Value> {
    match at_path(root, path).as_slice() {
        [Value::Array(list)] => list.clone(),
        found => found.iter().map(|item| (*item).clone()).collect(),
    }
}

/// An element as a value: its own text where it has nothing else, else what it holds by name, an
/// element of its own kind before another's of the same name.
fn element(node: roxmltree::Node) -> Value {
    let mut held = Map::new();
    for attribute in node.attributes() {
        let value = Value::String(attribute.value().to_owned());
        held.insert(attribute.name().to_owned(), value);
    }
    let children: Vec<_> = node.children().filter(|child| child.is_element()).collect();
    let of_its_kind =
        |child: &roxmltree::Node| child.tag_name().namespace() == node.tag_name().namespace();
    let (own, others): (Vec<_>, Vec<_>) = children.into_iter().partition(of_its_kind);
    let own_names: Vec<&str> = own.iter().map(|child| child.tag_name().name()).collect();
    let others = others
        .into_iter()
        .filter(|child| !own_names.contains(&child.tag_name().name()));
    for child in own.iter().copied().chain(others) {
        if leads_elsewhere(child) {
            continue;
        }
        let value = element(child);
        match held.get_mut(child.tag_name().name()) {
            Some(Value::Array(list)) => list.push(value),
            Some(one) => {
                let first = one.take();
                *one = Value::Array(vec![first, value]);
            }
            None => {
                held.insert(child.tag_name().name().to_owned(), value);
            }
        }
    }
    let written = node.children().filter(|child| child.is_text());
    let text: String = written.filter_map(|child| child.text()).collect();
    let text = match own_names.is_empty() {
        true => text.trim().to_owned(),
        false => String::new(),
    };
    match held.is_empty() {
        true => Value::String(text),
        false => {
            if !text.is_empty() {
                held.insert(String::new(), Value::String(text));
            }
            Value::Object(held)
        }
    }
}

/// A link that is not the thing's own page, such as the one to the feed itself.
fn leads_elsewhere(node: roxmltree::Node) -> bool {
    let is_a_link = node.tag_name().name() == "link";
    is_a_link && node.attribute("rel").is_some_and(|rel| rel != "alternate")
}

/// The recipe an answer reads by from what it is alone, or none.
pub(crate) fn recognised(kind: &str, address: &str, text: &str) -> Option<Recipe> {
    let begins = text.trim_start();
    if begins.starts_with("BEGIN:VCALENDAR") {
        return Some(known::calendar());
    }
    if begins.starts_with('<') {
        let options = roxmltree::ParsingOptions {
            allow_dtd: true,
            ..Default::default()
        };
        let document = roxmltree::Document::parse_with_options(text, options).ok()?;
        return match document.root_element().tag_name().name() {
            "rss" | "RDF" => Some(known::rss()),
            "feed" => Some(known::atom()),
            _ => None,
        };
    }
    let place = address.split(['?', '#']).next().unwrap_or_default();
    let is_a_sheet = kind.contains("csv") || place.to_lowercase().ends_with(".csv");
    let columns = columns(text);
    known::sheet(&columns).filter(|_| is_a_sheet && columns.len() > 1)
}

/// The feed or calendar a page says it has beside it.
pub(crate) fn beside(page: &str) -> Option<String> {
    const FEEDS: [&str; 3] = [
        "application/rss+xml",
        "application/atom+xml",
        "text/calendar",
    ];
    let lower = page.to_ascii_lowercase();
    let mut from = 0;
    while let Some(at) = lower[from..].find("<link") {
        let start = from + at;
        let end = lower[start..].find('>').map(|end| start + end)?;
        let (tag, as_written) = (&lower[start..end], &page[start..end]);
        let is_a_feeds = tag.contains("alternate") && FEEDS.iter().any(|kind| tag.contains(kind));
        if let Some(href) = attribute(as_written, "href").filter(|_| is_a_feeds) {
            return Some(crate::items::plain(&href));
        }
        from = end;
    }
    None
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let named = format!("{name}=");
    let start = lower.find(&named)? + named.len();
    let value = &tag[start..];
    let value = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split([' ', '/']).next()?,
    };
    (!value.is_empty()).then(|| value.to_owned())
}

pub(crate) fn word_at(whole: &Value, path: &str) -> Option<String> {
    found(whole, path).into_iter().find_map(said)
}
