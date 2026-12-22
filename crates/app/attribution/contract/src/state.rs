use crate::{AccountNumber, ProgramId, Relations};
use store::{Map, Set};

pub type ObjectKey = (ProgramId, String, String);

pub const OBJECTS: Map<ObjectKey, Relations> = Map::new("object/");
pub const OF: Set<(ProgramId, String, String, u64)> = Set::new("of/");
pub const LIVE: Set<(AccountNumber, u64)> = Set::new("live/");
pub const REGISTERED: Map<ProgramId, Vec<u8>> = Map::new("registered/");
