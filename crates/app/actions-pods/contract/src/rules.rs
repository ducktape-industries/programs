use crate::{PodRow, Progress, RunRow};
use store::Map;

pub const RUNS: Map<u64, RunRow> = Map::new("runs/");
pub const PODS: Map<u64, PodRow> = Map::new("held/");
pub const ON_A_MACHINE: Map<u64, u64> = Map::new("on-a-machine/");
pub const PROGRESS: Map<u64, Progress> = Map::new("progress/");
