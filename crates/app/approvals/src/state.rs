//! Everything approvals keeps: each request by its number, the number the next takes, the open
//! requests each signer has not answered, the requests each account asked, and each account's
//! answers newest first, keyed (account, u64::MAX - answer height, u64::MAX - request number).
use store::{Item, Map, Set};

use crate::{AccountNumber, Approval};

pub const APPROVALS: Map<u64, Approval> = Map::new("approval/");
pub const NEXT: Item<u64> = Item::new("next");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ASKED: Set<(AccountNumber, u64)> = Set::new("asked/");
pub const ANSWERED: Set<(AccountNumber, u64, u64)> = Set::new("answered/");
