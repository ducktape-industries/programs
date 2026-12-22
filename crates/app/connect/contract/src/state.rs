use crate::{AccountNumber, ClientRow, RequestRow, TokenRow};
use store::Map;

pub const CLIENTS: Map<String, ClientRow> = Map::new("c/");
pub const REQUESTS: Map<u64, RequestRow> = Map::new("r/");
pub const TOKENS: Map<Vec<u8>, TokenRow> = Map::new("t/");
pub const GENERATION: Map<AccountNumber, u64> = Map::new("g/");
