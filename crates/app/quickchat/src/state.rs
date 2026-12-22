//! Every table quickchat keeps: the quickchats by number, the number the next one takes, and each
//! account's quickchats newest first.
use crate::QuickchatId;
pub(crate) use quickchat_contract::{MINE, QUICKCHATS};
use store::Item;

pub const NEXT: Item<QuickchatId> = Item::new("next");

pub(crate) const TABLES: &[::program::schema::Table] =
    &[QUICKCHATS.table(), NEXT.table(), MINE.table()];
