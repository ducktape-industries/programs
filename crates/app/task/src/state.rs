//! Every table task keeps: tasks by number, each one's links, steps, NOWs, brief, stages and people,
//! the indexes its listings page over, how many each status holds, the messages linked, the open ones
//! listening at each subscribed address, waits, each account's tasks as its panels read them, the
//! words a search finds them by, and what the programs its rows name became.
use hierarchy_contract::keeping::Keepers;
use store::{Item, Map, Renamed, Set};

use crate::said::Place;
use crate::{AccountNumber, BriefRow, Stages, Stamp, Status, Step, TaskId, TaskRow, Wait};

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
pub const LEAVING: Item<Option<Vec<u8>>> = Item::new("leaving");
pub const REPORTING: Item<Option<(u8, Option<Vec<u8>>)>> = Item::new("reporting");
pub const NEWEST_BY_STATUS: Set<(u8, TaskId)> = Set::new("bn/");
pub const COUNTS: Map<u8, u64> = Map::new("bc/");
pub const FILING: Item<Option<Vec<u8>>> = Item::new("filing");
pub const WITHDRAWING: Item<Option<Vec<u8>>> = Item::new("withdrawing");
pub const LISTENED: Set<(String, TaskId, String)> = Set::new("kl/");
pub const CLOSED: Map<(TaskId, String), String> = Map::new("ks/");
pub const WAITS: Map<TaskId, Wait> = Map::new("w/");
pub const MORE_WAITS: Map<(TaskId, u64), Wait> = Map::new("wm/");
pub const AWAITED: Set<(AccountNumber, TaskId)> = Set::new("wa/");
pub const TELLING: Map<u64, (TaskId, bool)> = Map::new("wt/");
pub const TOLD_OF: Map<u64, Vec<String>> = Map::new("we/");
pub const SHELVES: Set<(AccountNumber, u8, u64, TaskId)> = Set::new("sh/");
pub const SHELVED: Item<Option<Vec<u8>>> = Item::new("shelved");
pub const STAGES: Map<TaskId, Stages> = Map::new("sg/");
pub const FINISHED: Set<(AccountNumber, u64, TaskId)> = Set::new("f/");
pub const FINISHED_BY_TIME: Map<(u64, TaskId), Status> = Map::new("fa/");
pub const NOWS: Set<(TaskId, u32)> = Set::new("sn/");
pub const WORDS: Set<(String, TaskId)> = Set::new("wd/");
pub const LINKING: Set<(Place, u64, TaskId, String)> = Set::new("lg/");
pub const MESSAGES_LINKED: Map<(TaskId, String), (Place, u64)> = Map::new("lm/");

pub const NAMES: Renamed = Renamed::new("program-name/");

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
    LEAVING.table(),
    REPORTING.table(),
    LINK_KINDS.table(),
    NEWEST_BY_STATUS.table(),
    COUNTS.table(),
    FILING.table(),
    WITHDRAWING.table(),
    LISTENED.table(),
    CLOSED.table(),
    WAITS.table(),
    MORE_WAITS.table(),
    AWAITED.table(),
    TELLING.table(),
    TOLD_OF.table(),
    SHELVES.table(),
    SHELVED.table(),
    STAGES.table(),
    FINISHED.table(),
    FINISHED_BY_TIME.table(),
    NOWS.table(),
    WORDS.table(),
    LINKING.table(),
    MESSAGES_LINKED.table(),
    NAMES.table(),
    KEEPERS.kept.table(),
    KEEPERS.learned.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
