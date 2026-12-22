use crate::ModelChange;
use store::Map;

pub const CHANGES: Map<u64, ModelChange> = Map::new("model-change/");
