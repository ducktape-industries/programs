//! Every table quickchat keeps: the quickchats by number, the number the next one takes, each
//! account's quickchats newest first, the one each account has going with each agent, the one opened for
//! each first message, and the names given encrypted.
use ::program::schema::{Table, joined};
use store::{Item, Map, Set};

use crate::{AccountNumber, QuickchatId, QuickchatRow, Title};

pub const QUICKCHATS: Map<QuickchatId, QuickchatRow> = Map::new("q/");
pub const NEXT: Item<QuickchatId> = Item::new("next");
pub const MINE: Set<(AccountNumber, QuickchatId)> = Set::new("m/");

/// The quickchat an opener has going with an agent, none once it was renewed. A pair with no row had
/// none before this was kept, so an upgrade takes the newest it opened (`upgrade`).
pub const GOING: Map<(AccountNumber, AccountNumber), Option<QuickchatId>> = Map::new("going/");

/// The quickchat opened for a message and whether it was asked aside, by opener and message id.
pub const OPENED_FOR: Map<(AccountNumber, String), (QuickchatId, bool)> = Map::new("for/");
/// What a quickchat whose words are encrypted is called, encrypted as they are, and who called it so.
pub const NAMES: Map<QuickchatId, Title> = Map::new("name/");

const OWN: &[Table] = &[
    QUICKCHATS.table(),
    NEXT.table(),
    MINE.table(),
    GOING.table(),
    OPENED_FOR.table(),
    NAMES.table(),
];

pub(crate) const TABLES: &[Table] =
    &joined::<{ OWN.len() + moves::TABLES.len() }>(&[OWN, moves::TABLES]);
