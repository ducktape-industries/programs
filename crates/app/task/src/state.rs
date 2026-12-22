//! Every table task keeps: tasks by number, the next number, each task's links with who linked each,
//! when and its kind, steps, brief and participants, the indexes its listings page over, how many
//! tasks each status holds, the open tasks listening at each subscribed address, and waits.
use hierarchy_contract::keeping::Keepers;
use store::{Item, Map, Set};
pub(crate) use task_contract::{
    AWAITED, BRIEFS, BY_STATUS, COUNTS, INVOLVED, LINK_KINDS, LINKED_AT, LINKS, NEWEST,
    NEWEST_BY_STATUS, PARTICIPANTS, STEPS, TASKS, WAITS,
};

use crate::TaskId;

pub const NEXT: Item<TaskId> = Item::new("next");
pub const CHANGES_LINKED: Map<(String, u64, TaskId), String> = Map::new("kc/");
pub const COMMITS_LINKED: Map<(String, String, TaskId), String> = Map::new("kk/");
pub const PLACES_LINKED: Map<(String, TaskId), String> = Map::new("kp/");
pub const THREADS_LINKED: Map<(String, u64, TaskId), String> = Map::new("kt/");
pub const HEARD: Item<Option<Vec<u8>>> = Item::new("heard");
pub const REPORTING: Item<Option<(u8, Option<Vec<u8>>)>> = Item::new("reporting");
pub const FILING: Item<Option<Vec<u8>>> = Item::new("filing");
pub const WITHDRAWING: Item<Option<Vec<u8>>> = Item::new("withdrawing");
pub const LISTENED: Set<(String, TaskId, String)> = Set::new("kl/");
pub const CLOSED: Map<(TaskId, String), String> = Map::new("ks/");
pub const TELLING: Map<u64, (TaskId, bool)> = Map::new("wt/");

pub(crate) const KEEPERS: Keepers = Keepers {
    kept: Map::new("keeper/"),
    learned: Item::new("keepers-learned"),
};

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
    LISTENED.table(),
    CLOSED.table(),
    WAITS.table(),
    AWAITED.table(),
    TELLING.table(),
    KEEPERS.kept.table(),
    KEEPERS.learned.table(),
];
