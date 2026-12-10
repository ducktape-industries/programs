//! Every table secrets keeps: each owner's secrets, owned rows keyed by (owner, name), the offers
//! made of them, where each may be injected and which vault slot holds its value, and the asks.
use store::{Item, Kind, Map, Owned, Set};

use crate::{AccountNumber, AskRow, InjectRow, SecretRow, Stored};

pub struct SecretOwned;

impl Kind for SecretOwned {
    const KIND: &'static str = "secrets.secret";
}

pub type Name = (AccountNumber, String);
pub type Key = Vec<u8>;

pub const SECRETS: Map<Name, Owned<SecretRow, SecretOwned>> = Map::new("s/");
pub const OFFERS_OF_SECRET: Set<(AccountNumber, String, AccountNumber)> = Set::new("o/");
pub const OFFERS_TO_ACCOUNT: Set<(AccountNumber, AccountNumber, String)> = Set::new("t/");
pub const INJECT: Map<Name, InjectRow> = Map::new("i/");
pub const HELD: Map<Name, Key> = Map::new("h/");
pub const HELD_BY: Set<(Key, AccountNumber, String)> = Set::new("b/");
pub const HOLDERS: Set<Key> = Set::new("v/");
pub const STORED: Map<Name, Stored> = Map::new("p/");
pub const STORED_FOR: Set<(Key, AccountNumber, String)> = Set::new("q/");
pub const ASKS: Map<(Key, u64), AskRow> = Map::new("a/");
pub const ASK_KEY: Map<u64, Key> = Map::new("k/");
pub const NEXT_ASK: Item<u64> = Item::new("n");
pub const ASKS_OF_SECRET: Set<(AccountNumber, String, u64)> = Set::new("e/");
pub const ASK_FOR: Map<(Key, String, AccountNumber, String), u64> = Map::new("f/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SECRETS.table(),
    OFFERS_OF_SECRET.table(),
    OFFERS_TO_ACCOUNT.table(),
    INJECT.table(),
    HELD.table(),
    HELD_BY.table(),
    STORED.table(),
    STORED_FOR.table(),
    ASKS.table(),
    ASK_KEY.table(),
    NEXT_ASK.table(),
    ASKS_OF_SECRET.table(),
    ASK_FOR.table(),
    HOLDERS.table(),
];
