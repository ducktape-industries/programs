use crate::WakeRow;
use ::program::{AccountNumber, EntryId};
use store::{Map, Set};

pub const WAKES: Map<u64, WakeRow> = Map::new("wake/");
pub const BY_ACCOUNT: Set<(AccountNumber, u64)> = Set::new("account/");
pub const SCHEDULED: Map<u64, EntryId> = Map::new("scheduled/");
pub const LISTENERS: Map<u64, u64> = Map::new("listener/");
pub const MARKS: Map<u64, Vec<u8>> = Map::new("mark/");
