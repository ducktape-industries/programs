//! Every table secrets keeps: each owner's secrets, owned rows keyed by (owner, name), and the
//! accounts let read each; the key each account's copies are sealed to; each secret's value and the
//! copies of it; and what a vault of an earlier version still keeps until its node has moved it.
use ::program::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Kind, Map, Owned, Renamed, Set};

use crate::{AccountNumber, CurrentValue, SealingKey, SecretRow, Stored};

pub struct SecretOwned;

impl Kind for SecretOwned {
    const KIND: &'static str = "secrets.secret";
}

/// What became of a secret that some of its rows have yet to follow.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Behind {
    /// It was removed: each copy and reader left of it goes.
    Removed,
    /// Of an earlier version, for its asks alone: nothing follows it any more.
    Value { lost: bool, through: Option<u64> },
    /// Of an earlier version, for its asks alone: nothing follows it any more.
    Readers {
        lost: Option<bool>,
        through: Option<u64>,
    },
    /// A newer value was put: each copy of an earlier one goes, after this reader's.
    Copies { through: Option<AccountNumber> },
}

/// A sealing key, and the generation of the account's device group its MLS key was made in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyRow {
    pub key: SealingKey,
    pub generation: u64,
}

/// What one reader's devices open.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub account_key: [u8; 32],
    pub blob: BlobId,
    pub len: u64,
}

/// When a value was first sealed for a reader, and the generation of the key it was sealed under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Since {
    pub generation: u64,
    pub height: u64,
}

/// One reader's copy of a value; no `sealed` once the reader was taken off.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CopyRow {
    pub value: u64,
    pub sealed: Option<Sealed>,
    pub since: Since,
}

pub type Name = (AccountNumber, String);
pub type Key = Vec<u8>;
/// A secret, by its owner and name, and one of its readers, who may be the owner.
pub type Reader = (AccountNumber, String, AccountNumber);

pub const SECRETS: Map<Name, Owned<SecretRow, SecretOwned>> = Map::new("s/");
pub const READERS: Set<Reader> = Set::new("r/");
pub const READS: Set<(AccountNumber, AccountNumber, String)> = Set::new("reads/");
pub const KEYS: Map<AccountNumber, KeyRow> = Map::new("key/");
pub const VALUES: Map<Name, CurrentValue> = Map::new("value/");
pub const COPIES: Map<Reader, CopyRow> = Map::new("copy/");
/// By account, the height at which its devices last came to owe a reader of its secrets a copy.
pub const OWED_AT: Map<AccountNumber, u64> = Map::new("owed/");
pub const NEXT_VALUE: Item<u64> = Item::new("m");
pub const BEHIND: Map<Name, Behind> = Map::new("behind/");
/// The name this program had as it first kept a device group, by each it was renamed to since.
pub const NAMES: Renamed = Renamed::new("program-name/");

pub const HELD: Map<Name, Key> = Map::new("h/");
pub const HELD_BY: Set<(Key, AccountNumber, String)> = Set::new("b/");
pub const HOLDERS: Set<Key> = Set::new("v/");
pub const HELD_VALUE: Map<Name, u64> = Map::new("l/");
pub const STORED: Map<Name, Stored> = Map::new("p/");
pub const STORED_FOR: Set<(Key, AccountNumber, String)> = Set::new("q/");
pub const STORED_VALUE: Map<Name, u64> = Map::new("w/");
pub const DELETING: Set<(Key, AccountNumber, String, u64)> = Set::new("x/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
    SECRETS.table(),
    READERS.table(),
    READS.table(),
    KEYS.table(),
    VALUES.table(),
    COPIES.table(),
    OWED_AT.table(),
    NEXT_VALUE.table(),
    BEHIND.table(),
    NAMES.table(),
    HELD.table(),
    HELD_BY.table(),
    HOLDERS.table(),
    HELD_VALUE.table(),
    STORED.table(),
    STORED_FOR.table(),
    STORED_VALUE.table(),
    DELETING.table(),
    crate::asks::ASKS.table(),
    crate::asks::ASK_KEY.table(),
    crate::asks::CHOSEN.table(),
];
