use crate::{Mirror, Pack};
use store::Map;

pub const MIRRORS: Map<String, Mirror> = Map::new("mirror/");
pub const PACKS: Map<u64, Pack> = Map::new("pack/");
