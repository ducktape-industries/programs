use crate::{AccountNumber, BriefRow, Stamp, Step, TaskId, TaskRow, Wait};
use store::{Map, Set};

pub const TASKS: Map<TaskId, TaskRow> = Map::new("t/");
pub const LINKS: Set<(TaskId, String)> = Set::new("l/");
pub const LINKED_AT: Map<(TaskId, String), Stamp> = Map::new("la/");
pub const LINK_KINDS: Map<(TaskId, String), String> = Map::new("lk/");
pub const STEPS: Map<(TaskId, u32), Step> = Map::new("s/");
pub const BY_STATUS: Set<(u8, TaskId)> = Set::new("b/");
pub const NEWEST: Set<TaskId> = Set::new("n/");
pub const INVOLVED: Set<(AccountNumber, TaskId)> = Set::new("i/");
pub const BRIEFS: Map<TaskId, BriefRow> = Map::new("r/");
pub const PARTICIPANTS: Set<(TaskId, AccountNumber)> = Set::new("p/");
pub const NEWEST_BY_STATUS: Set<(u8, TaskId)> = Set::new("bn/");
pub const COUNTS: Map<u8, u64> = Map::new("bc/");
pub const WAITS: Map<TaskId, Wait> = Map::new("w/");
pub const AWAITED: Set<(AccountNumber, TaskId)> = Set::new("wa/");
