//! The rows connect kept before a request was bound to its exact asking, before it left which reader
//! keys an account has to identity, and before a product's id carried its registration: read by
//! nothing, and declared so no table takes their prefixes and reads them as its own.
use store::{Item, Map, Set};

use crate::AccountNumber;

pub(crate) const ATTEMPTS: Map<(String, String), u64> = Map::new("a/");
pub(crate) const READERS: Set<(AccountNumber, Vec<u8>)> = Set::new("d/");
pub(crate) const NEXT_CLIENT: Item<u64> = Item::new("k");
