//! Every table secrets keeps: each owner's secrets, owned rows keyed by (owner, name), the accounts
//! let read each, each value's number and the vault slot that holds, awaits or must delete it, and
//! the asks with each one's open choice.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Indexed, Item, Kind, Map, Owned, Set};

use crate::{AccountNumber, AskRow, SecretRow, Stored};

pub struct SecretOwned;

impl Kind for SecretOwned {
    const KIND: &'static str = "secrets.secret";
}

/// What became of a secret that some of its asks and readers have yet to follow.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Behind {
    /// It was removed: each ask and reader left of it goes.
    Removed,
    /// Its value moved, and was lost if `lost` says so: open asks after this one have yet to hear.
    Value { lost: bool, through: Option<u64> },
    /// Who may read it changed: each ask after this one, ended or not, goes unless its asker still
    /// may. `lost` says of a value that moved meanwhile what `Value` does.
    Readers {
        lost: Option<bool>,
        through: Option<u64>,
    },
}

pub type Name = (AccountNumber, String);
pub type Key = Vec<u8>;
pub type AsksBySecret = Set<(AccountNumber, String, u64)>;

pub const SECRETS: Map<Name, Owned<SecretRow, SecretOwned>> = Map::new("s/");
pub const READERS: Set<(AccountNumber, String, AccountNumber)> = Set::new("r/");
pub const READS: Set<(AccountNumber, AccountNumber, String)> = Set::new("reads/");
pub const HELD: Map<Name, Key> = Map::new("h/");
pub const HELD_BY: Set<(Key, AccountNumber, String)> = Set::new("b/");
pub const HOLDERS: Set<Key> = Set::new("v/");
pub const HELD_VALUE: Map<Name, u64> = Map::new("l/");
pub const STORED: Map<Name, Stored> = Map::new("p/");
pub const STORED_FOR: Set<(Key, AccountNumber, String)> = Set::new("q/");
pub const STORED_VALUE: Map<Name, u64> = Map::new("w/");
pub const NEXT_VALUE: Item<u64> = Item::new("m");
pub const UNTAKEN: Map<Name, String> = Map::new("u/");
pub const DELETING: Set<(Key, AccountNumber, String, u64)> = Set::new("x/");
pub const ASKS: Map<(Key, u64), AskRow> = Map::new("a/");
pub const ASK_KEY: Map<u64, Key> = Map::new("k/");
pub const NEXT_ASK: Item<u64> = Item::new("n");
pub const ASKS_OF_SECRET: AsksBySecret = Set::new("e/");
pub const OPEN_ASKS: AsksBySecret = Set::new("open/");
pub const OPEN_NOTED: Indexed = Indexed::new("open-noted");
pub const BEHIND: Map<Name, Behind> = Map::new("behind/");
pub const CHOSEN: Set<u64> = Set::new("c/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
    SECRETS.table(),
    READERS.table(),
    READS.table(),
    HELD.table(),
    HELD_BY.table(),
    STORED.table(),
    STORED_FOR.table(),
    ASKS.table(),
    ASK_KEY.table(),
    NEXT_ASK.table(),
    ASKS_OF_SECRET.table(),
    OPEN_ASKS.table(),
    OPEN_NOTED.table(),
    BEHIND.table(),
    HOLDERS.table(),
    CHOSEN.table(),
    HELD_VALUE.table(),
    STORED_VALUE.table(),
    NEXT_VALUE.table(),
    UNTAKEN.table(),
    DELETING.table(),
];
