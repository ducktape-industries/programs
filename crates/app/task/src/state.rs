//! Every table task keeps: tasks by number, the next number, each task's links with who linked each,
//! when and its kind, steps, brief and participants, the indexes its listings page over, how many
//! tasks each status holds, and the open tasks linking each change, merged commit, place and thread.
use store::{Item, Map, Set};

use crate::{AccountNumber, BriefRow, Stamp, Step, TaskId, TaskRow};

pub const TASKS: Map<TaskId, TaskRow> = Map::new("t/");
pub const NEXT: Item<TaskId> = Item::new("next");
pub const LINKS: Set<(TaskId, String)> = Set::new("l/");
pub const LINKED_AT: Map<(TaskId, String), Stamp> = Map::new("la/");
pub const LINK_KINDS: Map<(TaskId, String), String> = Map::new("lk/");
pub const STEPS: Map<(TaskId, u32), Step> = Map::new("s/");
pub const BY_STATUS: Set<(u8, TaskId)> = Set::new("b/");
pub const NEWEST: Set<TaskId> = Set::new("n/");
pub const INVOLVED: Set<(AccountNumber, TaskId)> = Set::new("i/");
pub const BRIEFS: Map<TaskId, BriefRow> = Map::new("r/");
pub const PARTICIPANTS: Set<(TaskId, AccountNumber)> = Set::new("p/");
pub const CHANGES_LINKED: Map<(String, u64, TaskId), String> = Map::new("kc/");
pub const COMMITS_LINKED: Map<(String, String, TaskId), String> = Map::new("kk/");
pub const PLACES_LINKED: Map<(String, TaskId), String> = Map::new("kp/");
pub const THREADS_LINKED: Map<(String, u64, TaskId), String> = Map::new("kt/");
pub const HEARD: Item<Option<Vec<u8>>> = Item::new("heard");
pub const REPORTING: Item<Option<(u8, Option<Vec<u8>>)>> = Item::new("reporting");
pub const NEWEST_BY_STATUS: Set<(u8, TaskId)> = Set::new("bn/");
pub const COUNTS: Map<u8, u64> = Map::new("bc/");
pub const FILING: Item<Option<Vec<u8>>> = Item::new("filing");
pub const WITHDRAWING: Item<Option<Vec<u8>>> = Item::new("withdrawing");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    TASKS.table(),
    NEXT.table(),
    LINKS.table(),
    LINKED_AT.table(),
    STEPS.table(),
    BY_STATUS.table(),
    NEWEST.table(),
    INVOLVED.table(),
    BRIEFS.table(),
    PARTICIPANTS.table(),
    CHANGES_LINKED.table(),
    COMMITS_LINKED.table(),
    PLACES_LINKED.table(),
    THREADS_LINKED.table(),
    HEARD.table(),
    REPORTING.table(),
    LINK_KINDS.table(),
    NEWEST_BY_STATUS.table(),
    COUNTS.table(),
    FILING.table(),
    WITHDRAWING.table(),
];
