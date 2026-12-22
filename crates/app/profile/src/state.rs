//! Every table profile keeps: each entry by its name, and the owners group.
pub(crate) use profile_contract::{ENTRIES, OWNERS};

pub(crate) const TABLES: &[::program::schema::Table] = &[ENTRIES.table(), OWNERS.table()];
