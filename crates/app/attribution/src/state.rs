//! Everything attribution keeps: each object's current relations, every change in order
//! with its indexes by recipient, by object and by the relations each recipient still holds,
//! the walk that fills each account's notices, and each registered program's prefix.
use borsh::{BorshDeserialize, BorshSerialize};
pub(crate) use notifications_contract::{LIVE, OBJECTS, OF, ObjectKey, REGISTERED};

use store::{Item, Map};

use crate::ProgramId;
pub use notifications_contract::tables::{CHANGES, SEQ, TO};

#[derive(BorshSerialize, BorshDeserialize)]
pub enum Walk {
    After(Vec<u8>),
    Done,
}
pub const LIVE_WALK: Item<Walk> = Item::new("live-walk");
pub const FOLLOWS: Map<ProgramId, ProgramId> = Map::new("follows/");
pub const NOTICES_SINCE: Item<u64> = Item::new("notices-since");
pub const NOTICE_WALK: Item<Walk> = Item::new("notice-walk");
