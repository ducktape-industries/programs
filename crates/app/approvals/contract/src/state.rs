use crate::{AccountNumber, Approval};
use store::{Map, Set};

pub const APPROVALS: Map<u64, Approval> = Map::new("approval/");
pub const WAITING: Set<(AccountNumber, u64)> = Set::new("waiting/");
pub const ASKED: Set<(AccountNumber, u64)> = Set::new("asked/");
pub const ANSWERED: Set<(AccountNumber, u64, u64)> = Set::new("answered/");
pub const MOVED: Map<u64, u64> = Map::new("moved/");
