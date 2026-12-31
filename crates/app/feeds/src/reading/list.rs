//! A page read by a description: where its list stands, and where in an item each part of it. What the
//! description says stands somewhere and stands nowhere on the page any more is told and never guessed at,
//! since what is read by it would mean something else.
use serde_json::Value;

use super::{Holds, Read, Said, oldest_first, table};
use crate::{List, Stands, when};

/// The longest description there is (bytes). It is gone through for each item of a page.
const LONGEST: usize = 4_000;

/// Why a description can't be read by, before any page is.
pub(crate) fn may_be_read_by(list: &List) -> Result<(), String> {
    let bytes = borsh::object_length(list).unwrap_or(usize::MAX);
    if bytes > LONGEST {
        return Err(format!(
            "a description has at most {LONGEST} bytes, and this one has {bytes}"
        ));
    }
    let named = |pointer: &str| pointer.starts_with('/');
    let bare = [
        Some(&list.items),
        list.only.as_ref(),
        list.leave_out.as_ref(),
    ];
    let bare = bare
        .into_iter()
        .flatten()
        .find(|at| !at.is_empty() && !named(at));
    if let Some(at) = bare {
        return Err(format!(
            "`{at}` is no JSON pointer: one begins with a slash, like /data/orders"
        ));
    }
    for (part, words) in parts(list) {
        let opened = words.matches('{').count();
        let mut places = places(words)
            .flat_map(|places| places.split('|'))
            .peekable();
        if places.peek().is_none() || opened != places_in(words) || !places.all(named) {
            return Err(format!(
                "`{words}` does not say where the {part} stands: it is words with JSON pointers in braces, like {{/title}} or https://example.org/{{/number}}"
            ));
        }
    }
    Ok(())
}

fn parts(list: &List) -> impl Iterator<Item = (&'static str, &str)> {
    let always = [("id", Some(&list.id)), ("title", Some(&list.title))];
    let where_said = [
        ("link", list.link.as_ref()),
        ("author", list.author.as_ref()),
        ("text", list.text.as_ref()),
        ("written", list.written.as_ref()),
        ("at", list.at.as_ref()),
        ("state", list.state.as_ref()),
    ];
    let all = always.into_iter().chain(where_said);
    all.filter_map(|(part, words)| Some((part, words?.as_str())))
}

/// What stands in each pair of braces.
fn places(words: &str) -> impl Iterator<Item = &str> {
    let after_each = words.split('{').skip(1);
    after_each.filter_map(|after| after.split_once('}').map(|(places, _)| places))
}

fn places_in(words: &str) -> usize {
    places(words).count()
}

pub(super) fn read(list: &List, page: &str) -> Result<Read, String> {
    let page = match page.trim_start().chars().next() {
        Some('{' | '[') => serde_json::from_str(page).map_err(|why| format!("no JSON: {why}"))?,
        Some('<') => return Err("neither JSON nor a table".to_owned()),
        _ => table::read(page),
    };
    let held = page.pointer(&list.items);
    let held = held.ok_or_else(|| format!("nothing stands at `{}`", list.items))?;
    let (items, holds) = match held {
        Value::Array(items) => (items.as_slice(), Holds::Newest),
        Value::Object(_) => (std::slice::from_ref(held), Holds::One),
        _ => return Err(format!("what stands at `{}` is no list", list.items)),
    };
    let has = |item: &Value, at: &str| item.pointer(at).is_some_and(|held| !held.is_null());
    let is_meant = |item: &&Value| {
        let is_left_out = list.leave_out.as_ref().is_some_and(|at| has(item, at));
        list.only.as_ref().is_none_or(|at| has(item, at)) && !is_left_out
    };
    let items: Vec<&Value> = items.iter().filter(is_meant).collect();
    every_part_stands(list, &items)?;
    let items = items.into_iter().filter_map(|item| said(list, item).item());
    Ok(Read {
        items: oldest_first(items.collect()),
        holds,
        called: None,
    })
}

/// Refuses a page none of whose items has a place for what the description reads there. A place that holds
/// null is one. Who wrote it and what it says may be missing from a page by chance.
fn every_part_stands(list: &List, items: &[&Value]) -> Result<(), String> {
    let stands = |words: &str| {
        let mut places = places(words).flat_map(|places| places.split('|'));
        places.any(|place| items.iter().any(|item| item.pointer(place).is_some()))
    };
    let may_be_missing = |part: &str| ["author", "text", "link"].contains(&part);
    let mut parts = parts(list).filter(|(part, _)| !may_be_missing(part));
    match parts.find(|(_, words)| !items.is_empty() && !stands(words)) {
        Some((part, words)) => Err(format!("no item has its {part} at `{words}`")),
        None => Ok(()),
    }
}

fn said(list: &List, item: &Value) -> Said {
    let part = |words: &Option<String>| match words {
        Some(words) => filled(words, item),
        None => String::new(),
    };
    let state = part(&list.state);
    let at = when::read(&part(&list.at));
    let over = (list.over.iter()).any(|word| word.eq_ignore_ascii_case(state.trim()));
    let says_how_it_stands = list.state.is_some() || list.at.is_some();
    Said {
        id: filled(&list.id, item),
        title: filled(&list.title, item),
        link: part(&list.link),
        author: part(&list.author),
        content: super::plain(part(&list.text)),
        published: part(&list.written),
        stands: says_how_it_stands.then_some(Stands {
            state,
            over,
            at,
            moved: None,
        }),
        ..Said::default()
    }
}

/// The words of a part with what stands at its places put in, and nothing where none of them says
/// anything.
fn filled(words: &str, item: &Value) -> String {
    let (mut filled, mut left, mut says) = (String::new(), words, false);
    while let Some((before, after)) = left.split_once('{') {
        let (places, after) = after.split_once('}').unwrap_or((after, ""));
        let word = places.split('|').find_map(|at| word(item.pointer(at)?));
        says |= word.is_some();
        filled.push_str(before);
        filled.push_str(&word.unwrap_or_default());
        left = after;
    }
    filled.push_str(left);
    match says {
        true => filled,
        false => String::new(),
    }
}

fn word(value: &Value) -> Option<String> {
    let word = match value {
        Value::String(word) => word.clone(),
        Value::Number(number) => number.to_string(),
        Value::Bool(is_so) => is_so.to_string(),
        Value::Array(several) => {
            let words: Vec<String> = several.iter().filter_map(word_of_several).collect();
            words.join(", ")
        }
        Value::Object(_) | Value::Null => String::new(),
    };
    (!word.trim().is_empty()).then_some(word)
}

fn word_of_several(value: &Value) -> Option<String> {
    match value {
        Value::Array(_) => None,
        value => word(value),
    }
}
