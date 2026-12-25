//! A thing as it lies in its slot: its words under its name, or, for one that stands on parts, its
//! words under `<thing>/` and each part beside them under `<thing>/<part>.<number>`, the number that
//! of the change it was written in. The words say how far their numbers go, so a record is whole
//! after every write: parts go in before the words that stand on them, and what they stood on
//! before goes last.
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::host::{Error, Host};
use crate::methods::{decode, encode};
use crate::store;

/// A part of a long thing's record, the same one for as long as its words are.
#[derive(Clone)]
pub struct Part(Rc<dyn Fn() -> Vec<u8>>);

impl Part {
    /// `words` makes the part's bytes, asked for each time it is written.
    pub fn of(words: impl Fn() -> Vec<u8> + 'static) -> Self {
        Part(Rc::new(words))
    }

    fn is(&self, other: &Part) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub(super) fn words(&self) -> Vec<u8> {
        (self.0)()
    }
}

/// What a long thing stands on beside its words, by name.
pub type Parts = BTreeMap<String, Part>;

/// What a view says of a thing: the words unsent, none once all is sent, and its parts.
#[derive(Default)]
pub(super) struct Told {
    pub(super) words: Option<Vec<u8>>,
    pub(super) parts: Parts,
}

/// A key of the slot, and what is to lie under it.
pub(super) type Set = (String, Option<Vec<u8>>);

/// The words of a thing in parts, the number its parts go up to, and how many they are.
type Said = (Vec<u8>, u64, u64);

pub(super) enum Thing {
    Ours(Lying),
    Left(Left),
    Unread,
}

/// A thing this view wrote or goes on with.
#[derive(Default)]
pub(super) struct Lying {
    words: Option<Vec<u8>>,
    key: Option<String>,
    parts: BTreeMap<String, Lies>,
    number: u64,
    is_in_parts: bool,
}

/// A part in the store: the one the view said, none where a pane that is gone wrote it.
struct Lies {
    part: Option<Part>,
    number: u64,
}

/// A thing a pane that is gone left unsent: its words, and those of its parts if it stands on any.
pub(super) struct Left {
    pub(super) words: Vec<u8>,
    pub(super) parts: Option<BTreeMap<String, Vec<u8>>>,
    numbers: BTreeMap<String, u64>,
    number: u64,
}

fn words_key(name: &str, is_in_parts: bool) -> String {
    match is_in_parts {
        true => format!("{name}/"),
        false => name.to_owned(),
    }
}

/// A key a part lies under, or, with `is_end`, one that says it is no more.
struct PartKey<'a> {
    part: &'a str,
    number: u64,
    is_end: bool,
}

impl<'a> PartKey<'a> {
    fn of(part: &'a str, number: u64) -> Self {
        PartKey {
            part,
            number,
            is_end: false,
        }
    }

    fn end(part: &'a str, number: u64) -> Self {
        PartKey {
            is_end: true,
            ..PartKey::of(part, number)
        }
    }

    fn read(key: &'a str) -> Option<Self> {
        let (part, number) = key.rsplit_once('.')?;
        let end = number.strip_suffix('!');
        Some(PartKey {
            part,
            number: end.unwrap_or(number).parse().ok()?,
            is_end: end.is_some(),
        })
    }

    fn under(&self, name: &str) -> String {
        let PartKey { part, number, .. } = self;
        let end = if self.is_end { "!" } else { "" };
        format!("{name}/{part}.{number}{end}")
    }
}

impl Lying {
    pub(super) fn words(&self) -> Option<&[u8]> {
        self.words.as_deref()
    }

    pub(super) fn is_in_parts(&self) -> bool {
        self.is_in_parts
    }

    pub(super) fn is_gone(&self) -> bool {
        self.words.is_none() & self.parts.is_empty()
    }

    /// What the store is to be told, in order, for `told` to lie there.
    pub(super) fn becomes(&mut self, name: &str, told: &Told) -> Vec<Set> {
        self.is_in_parts |= !told.parts.is_empty();
        let mut sets = Vec::new();
        let mut gone = Vec::new();
        match (&told.words, told.parts.is_empty()) {
            (Some(_), _) => (sets, gone) = self.moves(name, &told.parts),
            (None, true) => {
                let parts = std::mem::take(&mut self.parts);
                let keys = parts
                    .iter()
                    .map(|(part, lies)| PartKey::of(part, lies.number));
                gone.extend(keys.map(|key| key.under(name)));
            }
            (None, false) => {}
        }
        let has_moved = !sets.is_empty() | !gone.is_empty();
        if !has_moved & (self.words == told.words) {
            return sets;
        }
        let key = (told.words.as_ref()).map(|_| words_key(name, self.is_in_parts));
        let was = std::mem::replace(&mut self.key, key.clone());
        let was = was.filter(|was| Some(was) != key.as_ref());
        let words = told.words.as_ref().map(|words| self.said(words));
        sets.extend(key.map(|key| (key, words)));
        sets.extend(was.into_iter().chain(gone).map(|key| (key, None)));
        self.words.clone_from(&told.words);
        sets
    }

    /// The writes of the parts that are others in `now`, and the keys that no words stand on once
    /// those are said to.
    fn moves(&mut self, name: &str, now: &Parts) -> (Vec<Set>, Vec<String>) {
        let number = self.number + 1;
        let mut sets = Vec::new();
        let mut gone = Vec::new();
        let mut ends = Vec::new();
        self.parts.retain(|part, lies| {
            let stands = now.contains_key(part);
            if !stands {
                let end = PartKey::end(part, number).under(name);
                sets.push((end.clone(), Some(Vec::new())));
                gone.push(PartKey::of(part, lies.number).under(name));
                ends.push(end);
            }
            stands
        });
        for (part, now) in now {
            let lies = self.parts.get(part);
            let was = lies.and_then(|lies| lies.part.as_ref());
            if was.is_some_and(|was| was.is(now)) {
                continue;
            }
            let key = PartKey::of(part, number).under(name);
            sets.push((key, Some(now.words())));
            let lies = Lies {
                part: Some(now.clone()),
                number,
            };
            let was = self.parts.insert(part.clone(), lies);
            gone.extend(was.map(|was| PartKey::of(part, was.number).under(name)));
        }
        if !sets.is_empty() {
            self.number = number;
        }
        gone.extend(ends);
        (sets, gone)
    }

    fn said(&self, words: &[u8]) -> Vec<u8> {
        match self.is_in_parts {
            true => encode(&(words, self.number, self.parts.len() as u64)),
            false => words.to_vec(),
        }
    }
}

impl Left {
    fn whole(words: Vec<u8>) -> Self {
        Left {
            words,
            parts: None,
            numbers: BTreeMap::new(),
            number: 0,
        }
    }

    fn holds(&self, name: &str, key: &str) -> bool {
        let mut parts = self.numbers.iter();
        let is_words = key == words_key(name, self.parts.is_some());
        is_words || parts.any(|(part, number)| PartKey::of(part, *number).under(name) == key)
    }

    /// The thing as this view goes on with it.
    pub(super) fn gone_on_with(self, name: &str) -> Lying {
        let is_in_parts = self.parts.is_some();
        let lies = |(part, number)| (part, Lies { part: None, number });
        Lying {
            words: Some(self.words),
            key: Some(words_key(name, is_in_parts)),
            parts: self.numbers.into_iter().map(lies).collect(),
            number: self.number,
            is_in_parts,
        }
    }
}

/// The number each part stands at that `keys` hold, up to `last`: the newest one, unless it is said
/// there to be no more.
fn standing(keys: &[PartKey], last: u64) -> BTreeMap<String, u64> {
    let mut newest: BTreeMap<&str, &PartKey> = BTreeMap::new();
    for key in keys.iter().filter(|key| key.number <= last) {
        let held = newest.entry(key.part).or_insert(key);
        if key.number > held.number {
            *held = key;
        }
    }
    let stand = newest.into_values().filter(|key| !key.is_end);
    stand.map(|key| (key.part.to_owned(), key.number)).collect()
}

async fn in_parts(
    host: &Host,
    (under, name): (&str, &str),
    said: &[u8],
    keys: &[PartKey<'_>],
) -> Result<Thing, Error> {
    let Ok((words, number, count)) = decode::<Said>(said) else {
        return Ok(Thing::Unread);
    };
    let numbers = standing(keys, number);
    if numbers.len() as u64 != count {
        return Ok(Thing::Unread);
    }
    let read = |(part, number): (&String, &u64)| {
        let key = PartKey::of(part, *number).under(name);
        let words = store::get::<Vec<u8>>(host, &format!("{under}{key}"));
        (part.clone(), words)
    };
    let asked: Vec<_> = numbers.iter().map(read).collect();
    let mut parts = BTreeMap::new();
    for (part, words) in asked {
        let Some(words) = words.await? else {
            return Ok(Thing::Unread);
        };
        parts.insert(part, words);
    }
    Ok(Thing::Left(Left {
        words,
        parts: Some(parts),
        numbers,
        number,
    }))
}

/// The things that lie in the slot at `under`, each as a pane that is gone left it. What no words
/// stand on is taken off.
pub(super) async fn found(host: &Host, under: &str) -> Result<BTreeMap<String, Thing>, Error> {
    let labels = store::list(host, under).await?;
    if !labels.iter().any(|label| label == under) {
        store::set(host, under, Some(&()));
    }
    let keys: BTreeSet<&str> = (labels.iter())
        .filter_map(|label| label.strip_prefix(under))
        .filter(|key| !key.is_empty())
        .collect();
    let mut parts: BTreeMap<&str, Vec<PartKey>> = BTreeMap::new();
    for (name, key) in keys.iter().filter_map(|key| key.split_once('/')) {
        parts.entry(name).or_default().extend(PartKey::read(key));
    }
    let mut things = BTreeMap::new();
    for key in keys.iter().copied() {
        let (name, is_in_parts) = match key.split_once('/') {
            None => (key, false),
            Some((name, "")) => (name, true),
            Some(_) => continue,
        };
        let words = store::get::<Vec<u8>>(host, &format!("{under}{key}")).await?;
        let Some(words) = words else { continue };
        let thing = match parts.get(name).filter(|_| is_in_parts) {
            Some(parts) => in_parts(host, (under, name), &words, parts).await?,
            None => Thing::Left(Left::whole(words)),
        };
        things.insert(name.to_owned(), thing);
    }
    let is_left_over = |key: &&str| {
        let name = key.split_once('/').map_or(*key, |(name, _)| name);
        match things.get(name) {
            Some(Thing::Left(left)) => !left.holds(name, key),
            Some(Thing::Ours(_) | Thing::Unread) => false,
            None => true,
        }
    };
    for key in keys.iter().copied().filter(is_left_over) {
        store::remove(host, &format!("{under}{key}"));
    }
    Ok(things)
}
