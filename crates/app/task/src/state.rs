//! Every table task keeps: the tasks by number, the next number, each task's links and steps,
//! and the indexes its listings page over (by status, newest first, by owner and requester).
use store::{Item, Map, Set};

use crate::{AccountNumber, Step, TaskId, TaskRow};

pub const TASKS: Map<TaskId, TaskRow> = Map::new("t/");
pub const NEXT: Item<TaskId> = Item::new("next");
pub const LINKS: Set<(TaskId, String)> = Set::new("l/");
pub const STEPS: Map<(TaskId, u32), Step> = Map::new("s/");
pub const BY_STATUS: Set<(u8, TaskId)> = Set::new("b/");
pub const NEWEST: Set<TaskId> = Set::new("n/");
pub const INVOLVED: Set<(AccountNumber, TaskId)> = Set::new("i/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    TASKS.table(),
    NEXT.table(),
    LINKS.table(),
    STEPS.table(),
    BY_STATUS.table(),
    NEWEST.table(),
    INVOLVED.table(),
];
