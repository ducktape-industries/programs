//! Every table connect keeps: registered clients, connection requests and the one each sign-in
//! (client and PKCE challenge) made, token hashes, each account's generation, which Disconnect
//! bumps to void every token and code issued before it, and the reader keys its doors made.
use store::{Item, Map, Set};

use crate::{AccountNumber, ClientRow, RequestRow, TokenRow};

pub const CLIENTS: Map<String, ClientRow> = Map::new("c/");
pub const NEXT_CLIENT: Item<u64> = Item::new("k");
pub const REQUESTS: Map<u64, RequestRow> = Map::new("r/");
pub const NEXT_REQUEST: Item<u64> = Item::new("q");
pub const ATTEMPTS: Map<(String, String), u64> = Map::new("a/");
pub const TOKENS: Map<Vec<u8>, TokenRow> = Map::new("t/");
pub const GENERATION: Map<AccountNumber, u64> = Map::new("g/");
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
