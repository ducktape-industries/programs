//! An index of a table that began after the table held rows: the rows before it are noted in it a
//! page at a time, and a reader takes the table itself until all are.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx};

use crate::{Item, KeyCodec, Map, Row};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
enum Reached {
    /// Through the row at this key.
    Through(Vec<u8>),
    /// Every one.
    All,
}

pub struct Indexed(Item<Reached>);

impl Indexed {
    pub const fn new(key: &'static str) -> Indexed {
        Indexed(Item::new(key))
    }

    pub const fn table(&self) -> Table {
        self.0.table()
    }

    pub fn whole(&self, ctx: &QueryCtx) -> Result<bool, Error> {
        Ok(self.0.get(ctx)? == Some(Reached::All))
    }

    pub fn begun(&self, ctx: &ExecCtx) {
        self.0.put(ctx, &Reached::All);
    }

    pub fn page<K: KeyCodec, V: Row>(
        &self,
        ctx: &ExecCtx,
        table: &Map<K, V>,
        limit: u64,
        mut note: impl FnMut(K, V::Value) -> Result<(), Error>,
    ) -> Result<bool, Error> {
        let through = match self.0.get(ctx)? {
            Some(Reached::All) => return Ok(true),
            Some(Reached::Through(key)) => Some(key),
            None => None,
        };
        let batch = table.batch(ctx, through.as_deref(), limit.max(1))?;
        for (key, row) in batch.rows {
            note(key, row)?;
        }
        let whole = batch.next.is_none();
        self.0
            .put(ctx, &batch.next.map_or(Reached::All, Reached::Through));
        Ok(whole)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Set;
    use program::MockHost;

    const ROWS: Map<u64, u64> = Map::new("row/");
    const BY_VALUE: Set<(u64, u64)> = Set::new("by-value/");
    const INDEXED: Indexed = Indexed::new("by-value-whole");

    #[test]
    fn the_rows_before_an_index_are_noted_a_page_at_a_time() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("m"));
        for id in 1..=5 {
            ROWS.put(&ctx, &id, &(id % 2));
        }
        let page = || {
            INDEXED
                .page(&ctx, &ROWS, 2, |id, value| {
                    BY_VALUE.insert(&ctx, &(value, id));
                    Ok(())
                })
                .unwrap()
        };
        assert!(!INDEXED.whole(&ctx).unwrap());
        assert_eq!([page(), page(), page(), page()], [false, false, true, true]);
        assert!(INDEXED.whole(&ctx).unwrap());
        let odd = BY_VALUE.scan(&ctx, BY_VALUE.prefix_of(&1u64)).unwrap();
        assert_eq!(odd, [(1, 1), (1, 3), (1, 5)]);
    }

    #[test]
    fn a_table_with_no_rows_begins_whole() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("m"));
        INDEXED.begun(&ctx);
        assert!(INDEXED.whole(&ctx).unwrap());
    }
}
