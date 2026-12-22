//! Every table secrets keeps: each owner's secrets, owned rows keyed by (owner, name), the offers
//! made of them, which vault slot holds each value, and the asks with each one's open choice.
pub(crate) use secrets_contract::{
    ASK_KEY, ASKS, ASKS_OF_SECRET, HELD, HELD_BY, HOLDERS, Key, Name, OFFERS_OF_SECRET,
    OFFERS_TO_ACCOUNT, SECRETS, STORED, STORED_FOR,
};
use store::{Item, Set};

pub const NEXT_ASK: Item<u64> = Item::new("n");
pub const CHOSEN: Set<u64> = Set::new("c/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    SECRETS.table(),
    OFFERS_OF_SECRET.table(),
    OFFERS_TO_ACCOUNT.table(),
    HELD.table(),
    HELD_BY.table(),
    STORED.table(),
    STORED_FOR.table(),
    ASKS.table(),
    ASK_KEY.table(),
    NEXT_ASK.table(),
    ASKS_OF_SECRET.table(),
    HOLDERS.table(),
    CHOSEN.table(),
];
