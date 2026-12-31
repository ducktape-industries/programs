//! Every table task keeps: tasks by number, each one's links, steps, NOWs, brief, stages, size and people,
//! the indexes its listings page over, how many each status holds, the messages linked, the open ones
//! listening at each subscribed address, waits, the answers recommended to them and the questions an
//! account cleared, what keeps one open, each account's tasks as its panels read them, the words a
//! search finds them by, what the programs its rows name became, and whether its conversations take
//! replies in threads.
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use personal_trait::keeping::Keepers;
use store::{Item, Map, Renamed, Set};

use crate::said::Place;
use crate::{
    AccountNumber, BriefRow, KeptOpen, Recommendation, Sizing, Stages, Stamp, Status, Step, TaskId,
    TaskRow, Wait, WaitState,
};

pub const TASKS: Map<TaskId, TaskRow> = Map::new("t/");
pub const NEXT: Item<TaskId> = Item::new("next");
pub const LINKS: Set<(TaskId, String)> = Set::new("l/");
pub const LINKED_AT: Map<(TaskId, String), Stamp> = Map::new("la/");
pub const LINK_KINDS: Map<(TaskId, String), String> = Map::new("lk/");
pub const STEPS: Map<(TaskId, u32), Step> = Map::new("s/");
pub const NEWEST: Set<TaskId> = Set::new("n/");
pub const INVOLVED: Set<(AccountNumber, TaskId)> = Set::new("i/");
pub const BRIEFS: Map<TaskId, BriefRow> = Map::new("r/");
pub const PARTICIPANTS: Set<(TaskId, AccountNumber)> = Set::new("p/");
pub const CHANGES_LINKED: Map<(String, u64, TaskId), String> = Map::new("kc/");
pub const COMMITS_LINKED: Map<(String, String, TaskId), String> = Map::new("kk/");
pub const PLACES_LINKED: Map<(String, TaskId), String> = Map::new("kp/");
pub const THREADS_LINKED: Map<(String, u64, TaskId), String> = Map::new("kt/");
pub const NEWEST_BY_STATUS: Set<(u8, TaskId)> = Set::new("bn/");
pub const COUNTS: Map<u8, u64> = Map::new("bc/");
pub const LISTENED: Set<(String, TaskId, String)> = Set::new("kl/");
pub const WAITS: Map<TaskId, WaitRow> = Map::new("w/");
pub const MORE_WAITS: Map<(TaskId, u64), WaitRow> = Map::new("wm/");
pub const AWAITED: Set<(AccountNumber, TaskId)> = Set::new("wa/");
pub const THREADS: Item<bool> = Item::new("threads");
pub const SHELVES: Set<(AccountNumber, u8, u64, TaskId)> = Set::new("sh/");
pub const RECOMMENDED: Map<(TaskId, String), Recommendation> = Map::new("wr/");
pub const CLEARED: Set<(TaskId, String, AccountNumber)> = Set::new("wc/");
pub const KEPT_OPEN: Map<TaskId, KeptOpen> = Map::new("ko/");
pub const STAGES: Map<TaskId, Stages> = Map::new("sg/");
pub const SIZES: Map<TaskId, Sizing> = Map::new("sz/");
pub const FINISHED: Set<(AccountNumber, u64, TaskId)> = Set::new("f/");
pub const FINISHED_BY_TIME: Map<(u64, TaskId), Status> = Map::new("fa/");
pub const NOWS: Set<(TaskId, u32)> = Set::new("sn/");
pub const WORDS: Set<(String, TaskId)> = Set::new("wd/");
pub const TITLE_WORDS: Set<(String, TaskId)> = Set::new("tw/");
pub const LINKING: Set<(Place, u64, TaskId, String)> = Set::new("lg/");
pub const MESSAGES_LINKED: Map<(TaskId, String), (Place, u64)> = Map::new("lm/");

pub const NAMES: Renamed = Renamed::new("program-name/");

pub(crate) const KEEPERS: Keepers = Keepers {
    kept: Map::new("keeper/"),
    learned: Item::new("keepers-learned"),
};

/// A wait as task keeps it. One that holds keeps the task still until its account speaks, and asks them nothing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WaitRow {
    pub link: String,
    pub awaited: Option<AccountNumber>,
    pub state: WaitState,
    pub at: Stamp,
    pub holds: Later<bool>,
}

impl WaitRow {
    /// Whose answer it still waits for.
    pub(crate) fn asks(&self) -> Option<AccountNumber> {
        let is_open = self.state == WaitState::Waiting;
        self.awaited.filter(|_| is_open && !self.holds.0)
    }

    pub(crate) fn answered(self) -> Wait {
        let Self {
            link,
            awaited,
            state,
            at,
            holds: _,
        } = self;
        Wait {
            link,
            awaited,
            state,
            at,
        }
    }
}

pub(crate) const TABLES: &[::program::schema::Table] = &[
    TASKS.table(),
    NEXT.table(),
    LINKS.table(),
    LINKED_AT.table(),
    STEPS.table(),
    NEWEST.table(),
    INVOLVED.table(),
    BRIEFS.table(),
    PARTICIPANTS.table(),
    CHANGES_LINKED.table(),
    COMMITS_LINKED.table(),
    PLACES_LINKED.table(),
    THREADS_LINKED.table(),
    LINK_KINDS.table(),
    NEWEST_BY_STATUS.table(),
    COUNTS.table(),
    LISTENED.table(),
    WAITS.table(),
    MORE_WAITS.table(),
    AWAITED.table(),
    THREADS.table(),
    RECOMMENDED.table(),
    CLEARED.table(),
    KEPT_OPEN.table(),
    SHELVES.table(),
    STAGES.table(),
    SIZES.table(),
    FINISHED.table(),
    FINISHED_BY_TIME.table(),
    NOWS.table(),
    WORDS.table(),
    TITLE_WORDS.table(),
    crate::search::TITLED.table(),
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
