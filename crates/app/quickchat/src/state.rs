//! Every table quickchat keeps: the quickchats by number, the number the next one takes, each
//! account's quickchats newest first, and the one each account has going with each agent.
use ::program::schema::{Table, joined};
use store::{Item, Map, Set};

use crate::{AccountNumber, QuickchatId, QuickchatRow};

pub const QUICKCHATS: Map<QuickchatId, QuickchatRow> = Map::new("q/");
pub const NEXT: Item<QuickchatId> = Item::new("next");
pub const MINE: Set<(AccountNumber, QuickchatId)> = Set::new("m/");

/// The quickchat an opener has going with an agent, none once it was renewed. A pair with no row had
/// none before this was kept, so an upgrade takes the newest it opened (`upgrade`).
pub const GOING: Map<(AccountNumber, AccountNumber), Option<QuickchatId>> = Map::new("going/");

const OWN: &[Table] = &[
    QUICKCHATS.table(),
    NEXT.table(),
    MINE.table(),
    GOING.table(),
];

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);
