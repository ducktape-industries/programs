use crate::{AccountNumber, AskRow, SecretRow, Stored};
use store::{Kind, Map, Owned, Set};

pub struct SecretOwned;

impl Kind for SecretOwned {
    const KIND: &'static str = "secrets.secret";
}

pub type Name = (AccountNumber, String);
pub type Key = Vec<u8>;

pub const SECRETS: Map<Name, Owned<SecretRow, SecretOwned>> = Map::new("s/");
pub const OFFERS_OF_SECRET: Set<(AccountNumber, String, AccountNumber)> = Set::new("o/");
pub const OFFERS_TO_ACCOUNT: Set<(AccountNumber, AccountNumber, String)> = Set::new("t/");
pub const HELD: Map<Name, Key> = Map::new("h/");
pub const HELD_BY: Set<(Key, AccountNumber, String)> = Set::new("b/");
pub const HOLDERS: Set<Key> = Set::new("v/");
pub const STORED: Map<Name, Stored> = Map::new("p/");
pub const STORED_FOR: Set<(Key, AccountNumber, String)> = Set::new("q/");
pub const ASKS: Map<(Key, u64), AskRow> = Map::new("a/");
pub const ASK_KEY: Map<u64, Key> = Map::new("k/");
pub const ASKS_OF_SECRET: Set<(AccountNumber, String, u64)> = Set::new("e/");
