//! Every table connect keeps: registered clients, connection requests and the one each exact
//! asking made, token hashes, and each account's generation, which Disconnect bumps to void every
//! token and code issued before it.
use store::{Item, Map};

use crate::{AccountNumber, ClientRow, RequestRow, TokenRow};

pub const CLIENTS: Map<String, ClientRow> = Map::new("c/");
pub const NEXT_CLIENT: Item<u64> = Item::new("k");
pub const REQUESTS: Map<u64, RequestRow> = Map::new("r/");
pub const NEXT_REQUEST: Item<u64> = Item::new("q");
pub const ASKED: Map<Vec<u8>, u64> = Map::new("b/");
pub const TOKENS: Map<Vec<u8>, TokenRow> = Map::new("t/");
pub const GENERATION: Map<AccountNumber, u64> = Map::new("g/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CLIENTS.table(),
    NEXT_CLIENT.table(),
    REQUESTS.table(),
    NEXT_REQUEST.table(),
    ASKED.table(),
    TOKENS.table(),
    GENERATION.table(),
    crate::retired::ATTEMPTS.table(),
    crate::retired::READERS.table(),
];
