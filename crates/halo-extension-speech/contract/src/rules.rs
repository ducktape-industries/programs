use crate::{Config, Endpoint, Ring, Session};
use ::program::AccountNumber;
use store::{Item, Map, Set};

pub const CONFIG: Item<Config> = Item::new("config");
pub const SETUP: Item<String> = Item::new("setup");
pub const SESSIONS: Map<String, Session> = Map::new("session/");
pub const RINGS: Map<String, Ring> = Map::new("ring/");
pub const BILLED_TOTAL: Item<u64> = Item::new("billed");
pub const BUDGET: Item<Option<u64>> = Item::new("budget");
pub const RUNG: Set<(AccountNumber, u64, String)> = Set::new("ringing/");
pub const OPENERS: Item<Vec<AccountNumber>> = Item::new("openers");
pub const SERVING: Map<Vec<u8>, Endpoint> = Map::new("serving/");
