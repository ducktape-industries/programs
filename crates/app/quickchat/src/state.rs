//! Every table quickchat keeps: the quickchats by number, the number the next one takes, and each
//! account's quickchats newest first.
use store::{Item, Map, Set};

use crate::{AccountNumber, QuickchatId, QuickchatRow};

pub const QUICKCHATS: Map<QuickchatId, QuickchatRow> = Map::new("q/");
pub const NEXT: Item<QuickchatId> = Item::new("next");
pub const MINE: Set<(AccountNumber, QuickchatId)> = Set::new("m/");

pub(crate) const TABLES: &[::program::schema::Table] =
    &[QUICKCHATS.table(), NEXT.table(), MINE.table()];
