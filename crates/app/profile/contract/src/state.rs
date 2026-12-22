use crate::{Entry, GroupId};
use store::{Item, Map};

pub const ENTRIES: Map<String, Entry> = Map::new("e/");
pub const OWNERS: Item<GroupId> = Item::new("owners");
