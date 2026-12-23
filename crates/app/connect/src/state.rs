//! Every table connect keeps: the products registered by number before an id carried its own
//! registration, waiting and untraded requests and the page that made each, live token hashes
//! and the product each account's are of, and each account's generation.
use store::{Item, Map, Set};

use crate::{AccountNumber, ClientRow, Product, RequestRow, TokenRow};

pub const CLIENTS: Map<String, ClientRow> = Map::new("c/");
pub const REQUESTS: Map<u64, RequestRow> = Map::new("r/");
pub const NEXT_REQUEST: Item<u64> = Item::new("q");
pub const ASKED: Map<Vec<u8>, u64> = Map::new("b/");
pub const TOKENS: Map<Vec<u8>, TokenRow> = Map::new("t/");
pub const GENERATION: Map<AccountNumber, u64> = Map::new("g/");
pub const ISSUED: Map<(AccountNumber, Vec<u8>), Product> = Map::new("i/");
pub const UNTRADED: Set<(AccountNumber, u64)> = Set::new("u/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CLIENTS.table(),
    REQUESTS.table(),
    NEXT_REQUEST.table(),
    ASKED.table(),
    TOKENS.table(),
    GENERATION.table(),
    ISSUED.table(),
    UNTRADED.table(),
    crate::retired::ATTEMPTS.table(),
    crate::retired::READERS.table(),
    crate::retired::NEXT_CLIENT.table(),
];
