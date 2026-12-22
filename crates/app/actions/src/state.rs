//! Every table actions keeps, declared once: runs, checks and the indexes over them, the open
//! change each source ref belongs to, the runners and the counters.
use store::{Item, Map, Set};

use crate::{AccountNumber, Asks, CheckRow, Need, OutputsRow, RunRow, RunnerRow};

pub const RUNS: Map<u64, RunRow> = Map::new("r/");
pub const CHECKS: Map<u64, CheckRow> = Map::new("c/");
pub const BY_COMMIT: Set<(String, String, u64)> = Set::new("k/");
// Index: each check of a run, its reruns included.
pub const BY_RUN: Set<(u64, u64)> = Set::new("b/");
pub const LINES: Set<(String, Vec<u8>, u64)> = Set::new("l/");
pub const QUEUED: Set<u64> = Set::new("q/");
// The offers actions sent runners, by the message's seq, each naming its check and runner, until
// the runner answers in the frame that offered.
pub const OFFERING: Map<u64, (u64, String)> = Map::new("f/");
pub const RUNNERS: Map<AccountNumber, RunnerRow> = Map::new("u/");
pub const LAST_RUN: Item<u64> = Item::new("last-run");
pub const LAST_CHECK: Item<u64> = Item::new("last-check");
pub const ASKS: Map<u64, Asks> = Map::new("asks/");
pub const NEEDS: Map<u64, Vec<String>> = Map::new("needs/");
// The accounts a check's workflow names as its job's runners, when it names any: only they claim
// it or end it.
pub const NAMED: Map<u64, Vec<AccountNumber>> = Map::new("named/");
pub const MET: Map<u64, Vec<Need>> = Map::new("met/");
pub const OUTPUTS: Map<u64, OutputsRow> = Map::new("outputs/");
pub const BY_EVENT: Set<(String, Vec<u8>, u64)> = Set::new("e/");
pub const KEEP_STARTED: Set<u64> = Set::new("keep/");
pub const TIME_LIMITS: Map<u64, u64> = Map::new("time_limits/");
pub const HOLDING_OUTPUTS_BY_LANE: Set<(Vec<u8>, u64)> = Set::new("h/");
pub const RETIRED_FROM: Item<u64> = Item::new("retired-from");
