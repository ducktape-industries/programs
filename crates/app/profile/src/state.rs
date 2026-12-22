//! Every table profile keeps: each entry by its name, and the owners group.
use store::{Item, Map};

use crate::{Entry, GroupId};

pub const ENTRIES: Map<String, Entry> = Map::new("e/");
pub const OWNERS: Item<GroupId> = Item::new("owners");

pub(crate) const TABLES: &[::program::schema::Table] = &[ENTRIES.table(), OWNERS.table()];
