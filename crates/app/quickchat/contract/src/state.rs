use crate::{AccountNumber, QuickchatId, QuickchatRow};
use store::{Map, Set};

pub const QUICKCHATS: Map<QuickchatId, QuickchatRow> = Map::new("q/");
pub const MINE: Set<(AccountNumber, QuickchatId)> = Set::new("m/");
