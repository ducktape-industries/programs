//! Everything attribution keeps: each object's current relations, every change in order
//! with its indexes by recipient, by object and by the relations each recipient still holds,
//! the walk that fills each account's notices, each registered program's prefix, the program
//! that words each reporter's notices, and how far each account has read, sealed.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use notifications_contract::{KeptRead, WordsAsk};

use crate::{AccountNumber, ProgramId, Relations};

pub use notifications_contract::tables::{CHANGES, SEQ};

pub type ObjectKey = (ProgramId, String, String);

#[derive(BorshSchema, BorshSerialize, BorshDeserialize)]
pub enum Walk {
    After(Vec<u8>),
    Done,
}

pub const OBJECTS: Map<ObjectKey, Relations> = Map::new("object/");
pub const OF: Set<(ProgramId, String, String, u64)> = Set::new("of/");
pub const TO: Set<(AccountNumber, u64)> = Set::new("to/");
pub const LIVE: Set<(AccountNumber, u64)> = Set::new("live/");
pub const LIVE_WALK: Item<Walk> = Item::new("live-walk");
pub const REGISTERED: Map<ProgramId, Vec<u8>> = Map::new("registered/");
/// By reporter, the program that words its notices and the query it words them by.
pub const WORDS: Map<ProgramId, (ProgramId, WordsAsk)> = Map::new("words/");
pub const FOLLOWS: Map<ProgramId, ProgramId> = Map::new("follows/");
pub const LIVE_NOTICES: Set<(AccountNumber, u64)> = Set::new("live-notice/");
pub const NOTICES_SINCE: Item<u64> = Item::new("notices-since");
pub const NOTICE_WALK: Item<Walk> = Item::new("notice-walk");

pub const READS: Map<(AccountNumber, [u8; 32]), KeptRead> = Map::new("read/");
pub const READ_AT: Map<(AccountNumber, u64), [u8; 32]> = Map::new("read-at/");
pub const READ_LAST: Map<AccountNumber, u64> = Map::new("read-last/");

pub fn newest_first(seq: u64) -> u64 {
    u64::MAX - seq
}
