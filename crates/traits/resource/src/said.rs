//! What a program says of one of its resources: who reads it and writes at it, who hears it, what it
//! is called and where it sits, and the links the program keeps to what is said elsewhere.
use abi::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::address::{Address, Part, Resource};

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
)]
pub enum Readers {
    Anyone,
    Peers(Vec<AccountNumber>),
}

impl Readers {
    pub fn admit(&self, account: AccountNumber) -> bool {
        match self {
            Readers::Anyone => true,
            Readers::Peers(peers) => peers.contains(&account),
        }
    }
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
)]
pub enum Posting {
    Anyone,
    Asked,
    Closed,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
pub enum Level {
    All,
    Mentions,
    Off,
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
)]
pub struct Hearing {
    pub owner: Option<AccountNumber>,
    pub level: Level,
}

/// Who reads a resource and writes at it, and how what is said there goes.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Access {
    pub readers: Readers,
    /// `Anyone` is anyone at all, whoever may read; `Asked` has whoever keeps the words ask `admits`
    /// for each writer.
    pub posting: Posting,
    /// Whose the resource is, and the level they hear it at unless they chose another.
    pub hearing: Option<Hearing>,
    /// Whether it is a talk with its owner and nothing else: an agent that owns it hears it apart
    /// from all it hears elsewhere.
    pub apart: bool,
    /// Whether what is said there takes replies in a thread of its own.
    pub threads: bool,
    /// Whether what is said at a part of it leaves a line in the conversation around the part.
    pub tells_around: bool,
    /// What whoever writes there is asked to keep to: the text itself, or the files path of a file
    /// that holds it.
    pub rules: Option<String>,
}

impl Access {
    pub const OPEN: Access = Access {
        readers: Readers::Anyone,
        posting: Posting::Anyone,
        hearing: None,
        apart: false,
        threads: true,
        tells_around: false,
        rules: None,
    };
}

/// What an account may be let do at a resource.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, Copy, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum To {
    Post = 0,
    /// Be told of what is said there that calls everyone.
    TakePart = 1,
    /// Be mentioned in what is said there.
    BeNamed = 2,
    /// Answer there what a person says to nobody by name. One asked for their own part of it, as a
    /// reviewer is, hears what is said and doesn't.
    Answer = 3,
}

/// Something of a program's that is to be described: an object of its own, whole or a part of it,
/// whatever the rest of a link of the program's names, or what a row that has an owner stands for.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum What {
    Object {
        kind: String,
        id: String,
        part: Vec<Part>,
    } = 0,
    Link {
        tail: Vec<String>,
    } = 1,
    /// By the row's key, which is all that whoever keeps its owner knows of it.
    Item {
        key: Vec<u8>,
    } = 2,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Described {
    /// Where it is talked about, and the message there it names, if it names one.
    pub at: Address,
    pub seq: Option<u64>,
    pub label: Option<Label>,
}

/// What a person reads for something, and the rest of the link that opens it, empty where none does.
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
)]
pub struct Label {
    pub title: String,
    pub path: Vec<String>,
}

/// The messages of a timeline from one seq on, and up to another where one is named.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Between {
    pub from: u64,
    pub before: Option<u64>,
}

impl Between {
    pub fn one(seq: u64) -> Self {
        Self {
            from: seq,
            before: Some(seq.saturating_add(1)),
        }
    }

    pub fn holds(&self, seq: u64) -> bool {
        seq >= self.from && self.before.is_none_or(|before| seq < before)
    }
}

/// A link a program keeps to a message: the message, the one its thread opened on, and the duck://
/// link of the thing that links it.
#[derive(BorshSerialize, BorshDeserialize, BorshSchema, Debug, Clone, PartialEq, Eq)]
pub struct Linking {
    pub root: u64,
    pub seq: u64,
    pub link: String,
}

const FIRST_NUMBER_NOBODY_COUNTED: u64 = 1_000_000_000;

/// What a person calls a resource nobody named: its kind, and its id unless a clock or a device made
/// it up. It is display text, not identity.
pub fn called(resource: &Resource) -> String {
    let number = resource.id.parse::<u64>();
    let made_up = number.is_ok_and(|number| number >= FIRST_NUMBER_NOBODY_COUNTED);
    match made_up {
        true => resource.kind.clone(),
        false => format!("{} {}", resource.kind, resource.id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resource_is_called_by_its_kind_and_a_number_or_name_a_person_would_say() {
        let said = |kind: &str, id: &str| called(&Resource::new("garage/tools", kind, id));
        assert_eq!(said("task", "1952"), "task 1952");
        assert_eq!(said("change", "web:12"), "change web:12");
        assert_eq!(said("page", "1796724416"), "page");
        assert_eq!(said("page", "5284720193740219384"), "page");
    }
}
