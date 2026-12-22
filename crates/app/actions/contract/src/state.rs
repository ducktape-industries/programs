use crate::{AccountNumber, Asks, CheckRow, Need, OutputsRow, RunRow, RunnerRow};
use store::{Map, Set};

pub const RUNS: Map<u64, RunRow> = Map::new("r/");
pub const CHECKS: Map<u64, CheckRow> = Map::new("c/");
pub const BY_COMMIT: Set<(String, String, u64)> = Set::new("k/");
pub const QUEUED: Set<u64> = Set::new("q/");
pub const RUNNERS: Map<AccountNumber, RunnerRow> = Map::new("u/");
pub const ASKS: Map<u64, Asks> = Map::new("asks/");
pub const NEEDS: Map<u64, Vec<String>> = Map::new("needs/");
pub const MET: Map<u64, Vec<Need>> = Map::new("met/");
pub const OUTPUTS: Map<u64, OutputsRow> = Map::new("outputs/");
pub const BY_EVENT: Set<(String, Vec<u8>, u64)> = Set::new("e/");
