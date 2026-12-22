//! Every table actions keeps, declared once: runs, checks and the indexes over them, the open
//! change each source ref belongs to, the runners and the counters.
pub(crate) use actions_contract::{
    ASKS, BY_COMMIT, BY_EVENT, CHECKS, MET, NEEDS, OUTPUTS, QUEUED, RUNNERS, RUNS,
};
use store::{Item, Map, Set};

use crate::AccountNumber;

// Index: each check of a run, its reruns included.
pub const BY_RUN: Set<(u64, u64)> = Set::new("b/");
pub const LINES: Set<(String, Vec<u8>, u64)> = Set::new("l/");
// The offers actions sent runners, by the message's seq, each naming its check and runner, until
// the runner answers in the frame that offered.
pub const OFFERING: Map<u64, (u64, String)> = Map::new("f/");
pub const LAST_RUN: Item<u64> = Item::new("last-run");
pub const LAST_CHECK: Item<u64> = Item::new("last-check");
// The accounts a check's workflow names as its job's runners, when it names any: only they claim
// it or end it.
pub const NAMED: Map<u64, Vec<AccountNumber>> = Map::new("named/");
pub const KEEP_STARTED: Set<u64> = Set::new("keep/");
pub const TIME_LIMITS: Map<u64, u64> = Map::new("time_limits/");
pub const HOLDING_OUTPUTS_BY_LANE: Set<(Vec<u8>, u64)> = Set::new("h/");
pub const RETIRED_FROM: Item<u64> = Item::new("retired-from");
