use crate::Frame;
use ::program::{AccountNumber, ProgramId};
use store::Map;

pub const ACTED: Map<(AccountNumber, u64, u32), Frame> = Map::new("a/");
pub const USED: Map<(AccountNumber, ProgramId), u64> = Map::new("u/");
