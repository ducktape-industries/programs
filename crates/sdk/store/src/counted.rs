//! A set of pairs with each owner's pairs counted, so a reader learns how many there are without
//! reading them. An owner whose pairs came before the count is counted from them until the first of
//! its pairs changes.
use program::schema::Table;
use program::{Error, ExecCtx, QueryCtx};

use crate::{KeyCodec, Map, Set};

pub struct Counted<O, I> {
    pairs: Set<(O, I)>,
    counts: Map<O, u64>,
}

impl<O: KeyCodec, I: KeyCodec> Counted<O, I> {
    pub const fn new(pairs: &'static str, counts: &'static str) -> Self {
        Counted {
            pairs: Set::new(pairs),
            counts: Map::new(counts),
        }
    }

    pub const fn pairs(&self) -> &Set<(O, I)> {
        &self.pairs
    }

    pub const fn counts(&self) -> &Map<O, u64> {
        &self.counts
    }

    pub const fn counts_table(&self) -> Table {
        self.counts.table()
    }

    pub const fn pairs_table(&self) -> Table {
        self.pairs.table()
    }

    pub fn count(&self, ctx: &QueryCtx, owner: &O) -> Result<u64, Error> {
        match self.counts.get(ctx, owner)? {
            Some(count) => Ok(count),
            None => Ok(self.pairs.scan(ctx, self.pairs.prefix_of(owner))?.len() as u64),
        }
    }

    pub fn last(&self, ctx: &QueryCtx, owner: &O) -> Result<Option<I>, Error> {
        let last = self.pairs.prefix_of(owner).reverse().limit(1);
        let last = self.pairs.scan(ctx, last)?.into_iter().next();
        Ok(last.map(|(_, id)| id))
    }

    pub fn keep(&self, ctx: &ExecCtx, pair: &(O, I), holds: bool) -> Result<(), Error> {
        if self.pairs.has(ctx, pair) == holds {
            return Ok(());
        }
        let before = self.count(ctx, &pair.0)?;
        let count = match holds {
            true => {
                self.pairs.insert(ctx, pair);
                before + 1
            }
            false => {
                self.pairs.remove(ctx, pair);
                before - 1
            }
        };
        self.counts.put(ctx, &pair.0, &count);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use program::MockHost;

    const OPEN: Counted<u64, u64> = Counted::new("open/", "open-count/");

    #[test]
    fn an_owners_pairs_are_counted_as_they_change_whether_or_not_they_came_before_the_count() {
        let host = MockHost::default();
        let ctx = host.exec(MockHost::env("m"));
        for id in 1..=3 {
            OPEN.pairs().insert(&ctx, &(7, id));
        }
        assert_eq!(OPEN.count(&ctx, &7).unwrap(), 3);
        OPEN.keep(&ctx, &(7, 4), true).unwrap();
        OPEN.keep(&ctx, &(7, 4), true).unwrap();
        OPEN.keep(&ctx, &(7, 1), false).unwrap();
        OPEN.keep(&ctx, &(8, 9), true).unwrap();
        assert_eq!(OPEN.count(&ctx, &7).unwrap(), 3);
        assert_eq!(OPEN.count(&ctx, &8).unwrap(), 1);
        assert_eq!(OPEN.last(&ctx, &7).unwrap(), Some(4));
        assert_eq!(OPEN.last(&ctx, &5).unwrap(), None);
    }
}
