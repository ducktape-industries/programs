//! Everything approvals keeps: each request by its number, the number the next takes, the open
//! requests each signer has not answered, and the requests each account asked.
use store::{Item, Map, Set};

use crate::{AccountNumber, Approval};

pub const APPROVALS: Map<u64, Approval> = Map::new("approval/");
pub const NEXT: Item<u64> = Item::new("next");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ASKED: Set<(AccountNumber, u64)> = Set::new("asked/");
