//! What a conversation is about: a resource as its program names it to attribution (program,
//! kind, id), and the parts inside it a conversation sits at. Every table is keyed by the
//! resource's key, so a resource's whole discussion, its parts' included, is one range.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use ::program::{Error, invalid};

pub const MESSAGE: &str = "message";
const PARTS: char = '\0';

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
)]
pub struct Resource {
    pub program: String,
    pub kind: String,
    pub id: String,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
)]
pub struct Part {
    pub kind: String,
    pub id: String,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
)]
pub struct Address {
    pub resource: Resource,
    pub anchor: Vec<Part>,
}

impl Resource {
    pub fn new(program: &str, kind: &str, id: &str) -> Resource {
        Resource {
            program: program.to_owned(),
            kind: kind.to_owned(),
            id: id.to_owned(),
        }
    }

    pub fn key(&self) -> String {
        format!("{} {} {}", self.program, self.kind, self.id)
    }

    pub fn of_key(key: &str) -> Option<Resource> {
        let mut parts = resource_key(key).splitn(3, ' ');
        let program = parts.next()?;
        let kind = parts.next()?;
        let id = parts.next()?;
        Some(Resource::new(program, kind, id))
    }

    pub fn check(&self) -> Result<(), Error> {
        if !::program::is_id(&self.program) {
            return Err(invalid(format!("{} is not a program id", self.program)));
        }
        if !is_kind(&self.kind) {
            return Err(invalid(format!(
                "kind {} is not lowercase letters, digits, '.', '_' or '-'",
                self.kind
            )));
        }
        if self.id.is_empty() || self.id.contains('\0') {
            return Err(invalid("a resource's id is not empty and holds no NUL"));
        }
        Ok(())
    }
}

impl Part {
    pub fn new(kind: &str, id: &str) -> Part {
        Part {
            kind: kind.to_owned(),
            id: id.to_owned(),
        }
    }

    pub fn check(&self) -> Result<(), Error> {
        let id_holds_a_separator = self.id.contains(['\0', '\u{1f}', '/']);
        match is_kind(&self.kind) && !self.id.is_empty() && !id_holds_a_separator {
            true => Ok(()),
            false => Err(invalid(format!(
                "part {}:{} needs a lowercase kind and an id with no NUL, U+001F or '/'",
                self.kind, self.id
            ))),
        }
    }
}

impl Address {
    pub fn of(resource: Resource) -> Address {
        Address {
            resource,
            anchor: Vec::new(),
        }
    }

    pub fn at(resource: Resource, anchor: Vec<Part>) -> Address {
        Address { resource, anchor }
    }

    pub fn in_thread(resource: Resource, root: Option<u64>) -> Address {
        match root {
            Some(root) => Address::at(resource, vec![Part::new(MESSAGE, &root.to_string())]),
            None => Address::of(resource),
        }
    }

    /// The same place, in the thread `root` opened there or, with none, in no thread.
    pub fn threaded(&self, root: Option<u64>) -> Address {
        let mut anchor = self.timeline().to_vec();
        anchor.extend(root.map(|root| Part::new(MESSAGE, &root.to_string())));
        Address::at(self.resource.clone(), anchor)
    }

    pub fn thread(&self) -> Option<u64> {
        match self.anchor.last() {
            Some(part) if part.kind == MESSAGE => part.id.parse().ok(),
            _ => None,
        }
    }

    pub fn timeline(&self) -> &[Part] {
        match self.anchor.split_last() {
            Some((last, parts)) if last.kind == MESSAGE => parts,
            _ => &self.anchor,
        }
    }

    pub fn root_key(&self) -> String {
        let resource = self.resource.key();
        match self.timeline() {
            [] => resource,
            parts => part_root_key(&resource, &anchor_key(parts)),
        }
    }

    pub fn of_root_key(key: &str) -> Option<Address> {
        let resource = Resource::of_key(key)?;
        let anchor = match part_key(key) {
            None => Vec::new(),
            Some((_, parts)) => anchor_of(parts)?,
        };
        Some(Address::at(resource, anchor))
    }

    pub fn place_key(&self) -> String {
        format!("/{}", self.root_key())
    }

    pub fn of_place_key(place: &str) -> Option<Address> {
        Address::of_root_key(place.strip_prefix('/')?)
    }

    pub fn check(&self) -> Result<(), Error> {
        self.resource.check()?;
        self.anchor.iter().try_for_each(Part::check)
    }

    pub fn anchor_key(&self) -> String {
        anchor_key(&self.anchor)
    }
}

pub fn resource_key(root_key: &str) -> &str {
    root_key
        .split_once(PARTS)
        .map_or(root_key, |(resource, _)| resource)
}

pub fn part_root_key(resource_key: &str, anchor_key: &str) -> String {
    format!("{resource_key}{PARTS}{anchor_key}")
}

pub fn part_key(root_key: &str) -> Option<(&str, &str)> {
    root_key.split_once(PARTS)
}

pub fn anchor_of(anchor_key: &str) -> Option<Vec<Part>> {
    (anchor_key.split('\u{1f}'))
        .map(|part| part.split_once(':').map(|(kind, id)| Part::new(kind, id)))
        .collect()
}

pub fn anchor_key(anchor: &[Part]) -> String {
    anchor
        .iter()
        .map(|part| format!("{}:{}", part.kind, part.id))
        .collect::<Vec<_>>()
        .join("\u{1f}")
}

fn is_kind(kind: &str) -> bool {
    !kind.is_empty()
        && kind.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        })
}
