//! A conversation's row, and beside it what a reader asks of all its agent's: which ask their model
//! now (`ASKING`) and when any last moved (`MOVED`), written as the row is.
use std::ops::Deref;

use ::program::schema::Table;
use ::program::{ExecCtx, QueryCtx};
use identity_contract::AccountNumber;
use store::{Item, Map, Set};

use crate::state::newest_first;
use crate::{Asking, ThreadRow};

pub const ASKING: Set<(AccountNumber, u64)> = Set::new("asking-by-agent/");
pub const ASKING_KEPT: Item<bool> = Item::new("asking-kept");
pub const MOVED: Map<AccountNumber, u64> = Map::new("moved-by-agent/");

pub struct Threads(Map<u64, ThreadRow>);

impl Threads {
    pub const fn new(prefix: &'static str) -> Threads {
        Threads(Map::new(prefix))
    }

    pub const fn table(&self) -> Table {
        self.0.table()
    }

    pub fn put(&self, ctx: &ExecCtx, id: &u64, row: &ThreadRow) {
        note(ctx, row);
        let moved = row.last_time == ctx.env().time;
        if moved {
            MOVED.put(ctx, &row.agent, &row.last_time);
        }
        self.0.put(ctx, id, row);
    }
}

impl Deref for Threads {
    type Target = Map<u64, ThreadRow>;

    fn deref(&self) -> &Map<u64, ThreadRow> {
        &self.0
    }
}

pub(crate) fn note(ctx: &ExecCtx, row: &ThreadRow) {
    let key = (row.agent, newest_first(row.id));
    let asks = row.asking != Asking::Idle;
    match (ASKING.has(ctx, &key), asks) {
        (false, true) => ASKING.insert(ctx, &key),
        (true, false) => ASKING.remove(ctx, &key),
        _ => {}
    }
}

pub(crate) fn asking_kept(ctx: &QueryCtx) -> Result<bool, ::program::Error> {
    Ok(ASKING_KEPT.get(ctx)?.unwrap_or(false))
}
