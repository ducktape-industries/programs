//! Which rows of a table name each program, so a rename reads only the rows that name its old id.
//! A table kept before its index walks into it a batch at a time, and reads none until that ends.

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, ExecCtx, ProgramId, QueryCtx, invalid, wrong_state};

use crate::key::KeyCodec;
use crate::table::{Item, Map, Row, Set};

pub struct Mentions<K> {
    rows: Set<(ProgramId, K)>,
    walk: Item<MentionsWalk>,
}

#[derive(BorshSerialize, BorshDeserialize, BorshSchema)]
enum MentionsWalk {
    After(Vec<u8>),
    Done,
}

impl<K: KeyCodec + Clone> Mentions<K> {
    pub const fn new(rows: &'static str, walk: &'static str) -> Self {
        Mentions {
            rows: Set::new(rows),
            walk: Item::new(walk),
        }
    }

    pub const fn rows_table(&self) -> program::schema::Table {
        self.rows.table()
    }

    pub const fn walk_table(&self) -> program::schema::Table {
        self.walk.table()
    }

    pub fn note(&self, ctx: &ExecCtx, program: &str, row: &K) {
        self.rows.insert(ctx, &(program.to_owned(), row.clone()));
    }

    pub fn forget(&self, ctx: &ExecCtx, program: &str, row: &K) {
        self.rows.remove(ctx, &(program.to_owned(), row.clone()));
    }

    pub fn moved(&self, ctx: &ExecCtx, from: &str, to: &str, row: &K) {
        self.forget(ctx, from, row);
        self.note(ctx, to, row);
    }

    pub fn walked(&self, ctx: &QueryCtx) -> Result<bool, Error> {
        Ok(matches!(self.walk.get(ctx)?, Some(MentionsWalk::Done)))
    }

    pub fn naming(&self, ctx: &QueryCtx, program: &str) -> Result<Vec<K>, Error> {
        if !self.walked(ctx)? {
            return Err(wrong_state(format!(
                "the rows naming {program} are not all indexed yet: send index until it answers that it is done"
            )));
        }
        let named = self
            .rows
            .scan(ctx, self.rows.prefix_of(&program.to_owned()))?;
        Ok(named.into_iter().map(|(_, row)| row).collect())
    }

    pub fn walk<V: Row>(
        &self,
        ctx: &ExecCtx,
        table: &Map<K, V>,
        limit: u64,
        mut names: impl FnMut(&K, &V::Value) -> Result<Vec<ProgramId>, Error>,
    ) -> Result<bool, Error> {
        if limit == 0 {
            return Err(invalid("an index walk reads at least one row"));
        }
        let after = match self.walk.get(ctx)? {
            Some(MentionsWalk::Done) => return Ok(true),
            Some(MentionsWalk::After(after)) => Some(after),
            None => None,
        };
        let batch = table.batch(ctx, after.as_deref(), limit)?;
        for (row, value) in &batch.rows {
            for program in names(row, value)? {
                self.note(ctx, &program, row);
            }
        }
        let walk = match batch.next {
            Some(next) => MentionsWalk::After(next),
            None => MentionsWalk::Done,
        };
        let done = matches!(walk, MentionsWalk::Done);
        self.walk.put(ctx, &walk);
        Ok(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::{MockHost, code};

    const USED: Map<(u64, ProgramId), u64> = Map::new("u/");
    const NAMING: Mentions<(u64, ProgramId)> = Mentions::new("n/", "walk");

    fn named(row: &(u64, ProgramId), _: &u64) -> Result<Vec<ProgramId>, Error> {
        Ok(vec![row.1.clone()])
    }

    #[test]
    fn a_walk_indexes_every_row_a_batch_at_a_time_and_reads_none_before_it_ends() {
        let ctx = MockHost::default().exec(MockHost::env("test"));
        for (account, program) in [(1, "chat"), (2, "files"), (3, "chat")] {
            USED.put(&ctx, &(account, program.to_owned()), &1);
        }
        assert!(!NAMING.walk(&ctx, &USED, 2, named).unwrap());
        let early = NAMING.naming(&ctx, "chat").unwrap_err();
        assert_eq!(early.code, code::WRONG_STATE);
        assert!(NAMING.walk(&ctx, &USED, 2, named).unwrap());
        assert!(NAMING.walk(&ctx, &USED, 2, named).unwrap());
        let chat = NAMING.naming(&ctx, "chat").unwrap();
        assert_eq!(chat, [(1, "chat".to_owned()), (3, "chat".to_owned())]);
        NAMING.moved(&ctx, "chat", "o/chat", &(1, "chat".to_owned()));
        assert_eq!(
            NAMING.naming(&ctx, "o/chat").unwrap(),
            [(1, "chat".to_owned())]
        );
        assert_eq!(
            NAMING.naming(&ctx, "chat").unwrap(),
            [(3, "chat".to_owned())]
        );
    }

    #[test]
    fn a_walk_reads_at_least_one_row() {
        let ctx = MockHost::default().exec(MockHost::env("test"));
        let refused = NAMING.walk(&ctx, &USED, 0, named).unwrap_err();
        assert_eq!(refused.code, code::INVALID_INPUT);
    }
}
