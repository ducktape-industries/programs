//! Every table connect keeps: registered clients, connection requests and the one each sign-in
//! (client and PKCE challenge) made, token hashes, each account's generation, which Disconnect
//! bumps to void every token and code issued before it, and the reader keys its doors made.
pub(crate) use connect_contract::{CLIENTS, GENERATION, REQUESTS, TOKENS};
use store::{Item, Map, Set};

use crate::AccountNumber;

pub const NEXT_CLIENT: Item<u64> = Item::new("k");
pub const NEXT_REQUEST: Item<u64> = Item::new("q");
pub const ATTEMPTS: Map<(String, String), u64> = Map::new("a/");
pub const READERS: Set<(AccountNumber, Vec<u8>)> = Set::new("d/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CLIENTS.table(),
    NEXT_CLIENT.table(),
    REQUESTS.table(),
    NEXT_REQUEST.table(),
    ATTEMPTS.table(),
    TOKENS.table(),
    GENERATION.table(),
    READERS.table(),
];
