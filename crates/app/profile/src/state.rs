//! The one table profile keeps: each entry by its name.
use store::Map;

use crate::Entry;

pub const ENTRIES: Map<String, Entry> = Map::new("e/");

pub(crate) const TABLES: &[::program::schema::Table] = &[ENTRIES.table()];
