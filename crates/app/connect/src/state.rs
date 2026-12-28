//! Every table connect keeps: the products registered by number before an id carried its own
//! registration, requests and the page that made each, live token hashes and each one's product, each
//! account's generation, and the calls each access token's connection has more to hear of.
use awaits_contract::Ticket;
use store::{Item, Map, Set};

use crate::{AccountNumber, CallRow, ClientRow, Product, RequestRow, TokenRow};

pub const CLIENTS: Map<String, ClientRow> = Map::new("c/");
pub const REQUESTS: Map<u64, RequestRow> = Map::new("r/");
pub const NEXT_REQUEST: Item<u64> = Item::new("q");
pub const ASKED: Map<Vec<u8>, u64> = Map::new("b/");
pub const TOKENS: Map<Vec<u8>, TokenRow> = Map::new("t/");
pub const GENERATION: Map<AccountNumber, u64> = Map::new("g/");
pub const ISSUED: Map<(AccountNumber, Vec<u8>), Product> = Map::new("i/");
pub const UNTRADED: Set<(AccountNumber, u64)> = Set::new("u/");
pub const CALLS: Map<Ticket, CallRow> = Map::new("s/");
pub const CALLS_OF: Map<(Vec<u8>, u64), Ticket> = Map::new("o/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CLIENTS.table(),
    REQUESTS.table(),
    NEXT_REQUEST.table(),
    ASKED.table(),
    TOKENS.table(),
    GENERATION.table(),
    ISSUED.table(),
    UNTRADED.table(),
    CALLS.table(),
    CALLS_OF.table(),
    crate::retired::ATTEMPTS.table(),
    crate::retired::READERS.table(),
    crate::retired::NEXT_CLIENT.table(),
];
