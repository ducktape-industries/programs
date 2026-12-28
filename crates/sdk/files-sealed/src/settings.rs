//! One program's shared settings on this device: the fields its views declare, the values Files
//! accepted, edits not yet sent, the one batch awaiting its receipt, and whether this device has
//! joined what the account keeps.
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSerialize, io};
use error::Error;
use files_contract::WriteMode;
use files_contract::delivery::Admission;

#[cfg(feature = "personal")]
pub mod custody;
pub mod envelope;
#[cfg(all(feature = "view", feature = "personal"))]
mod follow;
#[cfg(all(feature = "view", feature = "personal"))]
pub use follow::{Abreast, Edits, Refusal, Shared, Sharing, Start};
#[cfg(feature = "personal")]
mod user_files;
#[cfg(feature = "personal")]
pub use custody::Seat;
#[cfg(feature = "personal")]
pub use user_files::{Earlier, before, hold_earlier, open_user_files};
#[cfg(any(feature = "personal", test))]
mod rows;
#[cfg(any(feature = "personal", test))]
pub use rows::{Row, Unopened};
#[cfg(test)]
mod tests;

pub const FILES: &str = files_contract::OWN_FOLDER;

pub type Value = Option<Vec<u8>>;

pub fn encode(value: &impl BorshSerialize) -> Vec<u8> {
    borsh::to_vec(value).unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Name {
    Key(String),
    Children(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Flag,
    Number,
    Text,
    TextList,
    Later(u8),
}

impl BorshSerialize for Kind {
    fn serialize<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
        let tag: u8 = match self {
            Self::Flag => 0,
            Self::Number => 1,
            Self::Text => 2,
            Self::TextList => 3,
            Self::Later(tag) => *tag,
        };
        tag.serialize(writer)
    }
}

impl BorshDeserialize for Kind {
    fn deserialize_reader<R: io::Read>(reader: &mut R) -> io::Result<Self> {
        Ok(match u8::deserialize_reader(reader)? {
            0 => Self::Flag,
            1 => Self::Number,
            2 => Self::Text,
            3 => Self::TextList,
            tag => Self::Later(tag),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Field {
    pub name: Name,
    pub kind: Kind,
    joins_with: Option<String>,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd, BorshSerialize, BorshDeserialize)]
pub struct Entry {
    pub key: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Batch {
    pub device: Admission,
    pub sequence: u64,
    pub mode: WriteMode,
    pub values: BTreeMap<Entry, Value>,
}

pub type Arrived = BTreeMap<String, Option<(Entry, Value)>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Write {
    Edit,
    Add,
    Offer,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
enum Step {
    #[default]
    Untold,
    Started,
    Joined,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Joining {
    step: Step,
    added: BTreeSet<Entry>,
}

fn malformed(what: &str) -> Error {
    Error::new("malformed", format!("shared settings: {what}"))
}

pub fn field(key: &str, kind: Kind) -> Field {
    Field {
        name: Name::Key(key.into()),
        kind,
        joins_with: None,
    }
}

pub fn children(prefix: &str, kind: Kind) -> Field {
    Field {
        name: Name::Children(prefix.into()),
        kind,
        joins_with: None,
    }
}

impl Field {
    fn named(&self) -> &str {
        match &self.name {
            Name::Key(name) | Name::Children(name) => name,
        }
    }

    pub fn joins_with(self, field: &str) -> Self {
        Self {
            joins_with: Some(field.to_owned()),
            ..self
        }
    }

    fn joined_as(&self) -> &str {
        self.joins_with.as_deref().unwrap_or_else(|| self.named())
    }

    pub fn includes(&self, key: &str) -> bool {
        match &self.name {
            Name::Key(name) => !name.is_empty() && key == name,
            Name::Children(prefix) => {
                let Some(child) = key.strip_prefix(prefix.as_str()) else {
                    return false;
                };
                !prefix.is_empty() && !child.is_empty() && !child.contains('/')
            }
        }
    }
}

impl Kind {
    pub fn accepts(self, value: &[u8]) -> bool {
        match self {
            Self::Flag => borsh::from_slice::<bool>(value).is_ok(),
            Self::Number => borsh::from_slice::<u64>(value).is_ok(),
            Self::Text => borsh::from_slice::<String>(value).is_ok(),
            Self::TextList => borsh::from_slice::<Vec<String>>(value).is_ok(),
            Self::Later(_) => true,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Declared(Vec<Field>);

impl Declared {
    pub fn new(fields: Vec<Field>) -> Result<Self, Error> {
        let mut names = BTreeSet::new();
        for field in &fields {
            let name = match &field.name {
                Name::Key(name) => name,
                Name::Children(prefix) => {
                    if !prefix.ends_with('/') {
                        return Err(malformed("a field family ends with /"));
                    }
                    prefix
                }
            };
            let overlaps = fields.iter().filter(|other| other.includes(name)).count() > 1;
            if name.is_empty() || !names.insert(name) || overlaps {
                return Err(malformed("empty or overlapping fields"));
            }
        }
        let leads = |name: &str| {
            let mut fields = fields.iter();
            fields.any(|field| field.named() == name && field.joins_with.is_none())
        };
        if !fields.iter().all(|field| leads(field.joined_as())) {
            return Err(malformed("a field joins with one that is not declared"));
        }
        Ok(Self(fields))
    }

    fn field(&self, key: &str) -> Option<&Field> {
        self.0.iter().find(|field| field.includes(key))
    }

    pub fn entry(&self, key: &str) -> Option<Entry> {
        let field = self.field(key)?;
        Some(Entry {
            key: key.to_owned(),
            kind: field.kind,
        })
    }

    fn holds(&self, entry: &Entry) -> bool {
        self.entry(&entry.key).as_ref() == Some(entry)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Values {
    received: BTreeMap<Entry, Value>,
    first: BTreeMap<Entry, Value>,
    edits: BTreeMap<Entry, Value>,
    names: BTreeMap<String, Entry>,
    flight: Option<Batch>,
    through: u64,
    #[borsh(skip)]
    joining: Joining,
    #[borsh(skip)]
    found_at_joining: Option<BTreeSet<String>>,
}

impl Values {
    pub fn through(&self) -> u64 {
        self.through
    }

    pub fn flight(&self) -> Option<&Batch> {
        self.flight.as_ref()
    }

    pub fn joining(&self) -> &Joining {
        &self.joining
    }

    pub fn with(self, joining: Joining) -> Self {
        Self { joining, ..self }
    }

    pub fn has_joined(&self) -> bool {
        self.joining.step == Step::Joined
    }

    pub fn has_received(&self, declared: &Declared, key: &str) -> bool {
        let entry = declared.entry(key);
        entry.is_some_and(|entry| self.received.contains_key(&entry))
    }

    fn has_received_any_of(&self, field: &Field) -> bool {
        let from = Entry {
            key: field.named().to_owned(),
            kind: Kind::Flag,
        };
        self.received
            .range(from..)
            .take_while(|(entry, _)| entry.key.starts_with(field.named()))
            .any(|(entry, _)| field.includes(&entry.key))
    }

    fn account_keeps(&self, declared: &Declared, field: &Field) -> bool {
        let mut fields = declared.0.iter();
        fields
            .any(|other| other.joined_as() == field.joined_as() && self.has_received_any_of(other))
    }

    pub fn found_at_joining(&self, field: &str) -> Option<bool> {
        Some(self.found_at_joining.as_ref()?.contains(field))
    }

    pub fn found_anything_at_joining(&self) -> bool {
        let found = self.found_at_joining.as_ref();
        found.is_some_and(|fields| !fields.is_empty())
    }

    pub fn found_the_field_of(&self, declared: &Declared, key: &str) -> bool {
        let field = declared.field(key);
        field.is_some_and(|field| self.found_at_joining(field.joined_as()) == Some(true))
    }

    pub fn start_joining(&mut self, has_published: bool) {
        if self.joining.step != Step::Untold {
            return;
        }
        let has_shared_before = has_published || self.flight.is_some();
        if has_shared_before {
            self.joining.step = Step::Joined;
            self.found_at_joining = Some(BTreeSet::new());
            return;
        }
        self.joining.step = Step::Started;
        let received = &self.received;
        self.edits.retain(|entry, _| !received.contains_key(entry));
    }

    pub fn join(&mut self, declared: &Declared) {
        if self.has_joined() {
            return;
        }
        self.joining.step = Step::Joined;
        let kept = (declared.0.iter()).filter(|field| self.has_received_any_of(field));
        self.found_at_joining = Some(kept.map(|field| field.joined_as().to_owned()).collect());
        let own = self.first.keys().chain(self.edits.keys());
        let gives_way: Vec<Entry> = own
            .filter(|entry| !self.received.contains_key(entry))
            .filter(|entry| self.found_the_field_of(declared, &entry.key))
            .cloned()
            .collect();
        for entry in &gives_way {
            self.first.remove(entry);
            self.edits.remove(entry);
            self.joining.added.remove(entry);
        }
    }

    fn get(&self, entry: &Entry) -> Value {
        let flight = self
            .flight
            .as_ref()
            .map(|batch| (batch.mode, &batch.values));
        let edited = flight.filter(|(mode, _)| *mode == WriteMode::Edit);
        self.edits
            .get(entry)
            .or_else(|| edited.and_then(|(_, values)| values.get(entry)))
            .or_else(|| self.received.get(entry))
            .or_else(|| self.first.get(entry))
            .or_else(|| flight.and_then(|(_, values)| values.get(entry)))
            .cloned()
            .flatten()
    }

    pub fn value(&self, declared: &Declared, key: &str) -> Value {
        declared.entry(key).and_then(|entry| self.get(&entry))
    }

    fn entries_under(&self, prefix: &str) -> impl Iterator<Item = &Entry> {
        let from = Entry {
            key: prefix.to_owned(),
            kind: Kind::Flag,
        };
        let maps = [&self.received, &self.first, &self.edits]
            .into_iter()
            .chain(self.flight.iter().map(|batch| &batch.values));
        maps.flat_map(move |map| {
            map.range(from.clone()..)
                .map(|(entry, _)| entry)
                .take_while(move |entry| entry.key.starts_with(prefix))
        })
    }

    pub fn keys(&self, declared: &Declared, prefix: &str) -> BTreeSet<String> {
        self.entries_under(prefix)
            .filter(|entry| declared.holds(entry) && self.get(entry).is_some())
            .map(|entry| entry.key.clone())
            .collect()
    }

    pub fn has_ever_kept(&self, prefix: &str) -> bool {
        self.entries_under(prefix).next().is_some()
    }

    fn known(&self, entry: &Entry) -> bool {
        let flying = self
            .flight
            .as_ref()
            .is_some_and(|batch| batch.values.contains_key(entry));
        flying
            || self.received.contains_key(entry)
            || self.first.contains_key(entry)
            || self.edits.contains_key(entry)
    }

    pub fn keep(
        &mut self,
        declared: &Declared,
        write: Write,
        items: impl IntoIterator<Item = (String, Value)>,
    ) -> Result<Vec<String>, Error> {
        let mut staged = BTreeMap::new();
        for (key, value) in items {
            let entry = declared
                .entry(&key)
                .ok_or_else(|| malformed("undeclared field"))?;
            if value
                .as_deref()
                .is_some_and(|value| !entry.kind.accepts(value))
            {
                return Err(malformed("wrong field type"));
            }
            if staged.insert(entry, value).is_some() {
                return Err(malformed("duplicate field in this edit"));
            }
        }
        let mut changed = Vec::new();
        for (entry, value) in staged {
            let known = self.known(&entry);
            let skip = match write {
                Write::Edit => {
                    self.joining.added.remove(&entry);
                    known && self.get(&entry) == value
                }
                Write::Add => self.get(&entry).is_some(),
                Write::Offer => {
                    let field = declared.field(&entry.key);
                    known || field.is_some_and(|field| self.account_keeps(declared, field))
                }
            };
            if skip {
                continue;
            }
            changed.push(entry.key.clone());
            if write == Write::Offer {
                self.first.insert(entry, value);
                continue;
            }
            if write == Write::Add {
                self.joining.added.insert(entry.clone());
            }
            self.first.remove(&entry);
            self.edits.insert(entry, value);
        }
        Ok(changed)
    }

    pub fn release(&mut self, batch: &Batch) {
        if self.flight.as_ref() != Some(batch) {
            return;
        }
        self.flight = None;
        for (entry, value) in &batch.values {
            if self.edits.contains_key(entry) {
                continue;
            }
            match batch.mode {
                WriteMode::Initial if !self.received.contains_key(entry) => {
                    self.first.insert(entry.clone(), value.clone());
                }
                WriteMode::Edit => {
                    self.edits.insert(entry.clone(), value.clone());
                }
                WriteMode::Initial => {}
            }
        }
    }

    pub fn start_again(&mut self) {
        self.joining = Joining {
            step: Step::Started,
            added: BTreeSet::new(),
        };
        if let Some(batch) = self.flight.clone() {
            self.release(&batch);
        }
        for (entry, value) in std::mem::take(&mut self.received) {
            let known = self.known(&entry);
            if value.is_some() && !known {
                self.first.insert(entry, value);
            }
        }
        self.names.clear();
    }

    pub fn stage(
        &mut self,
        device: Admission,
        previous: u64,
        limit: usize,
    ) -> Result<Option<Batch>, Error> {
        if let Some(batch) = &self.flight {
            return Ok(Some(batch.clone()));
        }
        let (mode, queue) = if self.edits.is_empty() {
            (WriteMode::Initial, &mut self.first)
        } else {
            (WriteMode::Edit, &mut self.edits)
        };
        if queue.is_empty() {
            return Ok(None);
        }
        if limit == 0 {
            return Err(malformed("no room for a setting"));
        }
        let sequence = previous
            .checked_add(1)
            .ok_or_else(|| malformed("exhausted batch sequence"))?;
        let mut values = BTreeMap::new();
        while values.len() < limit {
            let Some((entry, value)) = queue.pop_first() else {
                break;
            };
            self.joining.added.remove(&entry);
            values.insert(entry, value);
        }
        let batch = Batch {
            device,
            sequence,
            mode,
            values,
        };
        self.flight = Some(batch.clone());
        Ok(Some(batch))
    }

    pub fn arrive(
        &mut self,
        declared: &Declared,
        through: u64,
        arrived: Arrived,
        acknowledged: Option<&Batch>,
    ) -> Vec<String> {
        let mut updates = BTreeMap::new();
        for (id, file) in arrived {
            match file {
                Some((entry, value)) => {
                    self.names.insert(id, entry.clone());
                    updates.insert(entry, value);
                }
                None => {
                    if let Some(entry) = self.names.remove(&id) {
                        updates.insert(entry, None);
                    }
                }
            }
        }
        updates.retain(|entry, value| {
            value
                .as_deref()
                .is_none_or(|bytes| entry.kind.accepts(bytes))
        });
        let completed = self
            .flight
            .clone()
            .filter(|flight| Some(flight) == acknowledged);
        let touched = updates
            .keys()
            .chain(completed.iter().flat_map(|batch| batch.values.keys()));
        let before: BTreeMap<_, _> = touched
            .map(|entry| (entry.clone(), self.get(entry)))
            .collect();
        if let Some(batch) = &completed {
            self.flight = None;
            for entry in batch.values.keys() {
                self.received.entry(entry.clone()).or_default();
            }
        }
        for (entry, value) in updates {
            self.first.remove(&entry);
            let was_added = self.joining.added.contains(&entry);
            let gives_way = !self.has_joined() || (was_added && value.is_some());
            if gives_way {
                self.edits.remove(&entry);
                self.joining.added.remove(&entry);
            }
            self.received.insert(entry, value);
        }
        self.through = self.through.max(through);
        before
            .into_iter()
            .filter(|(entry, old)| declared.holds(entry) && *old != self.get(entry))
            .map(|(entry, _)| entry.key)
            .collect()
    }
}
