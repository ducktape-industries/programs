//! Runs in each turn, by kind for the next free place and by time for the longest wait. A run a
//! computer gives back keeps its number but begins a new wait, so those orders need not agree.
use ::program::{Error, ExecCtx, QueryCtx};
use store::{Map, Set};

use crate::{AHEAD, FIRST, LAST, LongestWait, Turn, WAITING};

pub(crate) const JOINED: Map<u64, u64> = Map::new("joined/");
pub(crate) const BY_TIME: Set<(String, u64, u64)> = Set::new("by_time/");

pub(crate) struct Line {
    name: &'static str,
    pub(crate) by_kind: Set<(Vec<u8>, u64)>,
}

pub(crate) fn waiting_line(turn: Turn) -> Line {
    let (name, by_kind) = match turn {
        Turn::First => ("first", FIRST),
        Turn::Ahead => ("ahead", AHEAD),
        Turn::Usual => ("usual", WAITING),
        Turn::Last => ("last", LAST),
    };
    Line { name, by_kind }
}

impl Line {
    pub(crate) fn join(self, ctx: &ExecCtx, kind: Vec<u8>, id: u64) {
        self.by_kind.insert(ctx, &(kind, id));
        let since = ctx.env().time;
        JOINED.put(ctx, &id, &since);
        BY_TIME.insert(ctx, &(self.name.to_owned(), since, id));
    }

    pub(crate) fn leave(self, ctx: &ExecCtx, kind: Vec<u8>, id: u64) -> Result<(), Error> {
        self.by_kind.remove(ctx, &(kind, id));
        if let Some(since) = JOINED.get(ctx, &id)? {
            BY_TIME.remove(ctx, &(self.name.to_owned(), since, id));
            JOINED.remove(ctx, &id);
        }
        Ok(())
    }

    fn longest(self, ctx: &QueryCtx) -> Result<LongestWait, Error> {
        let turn = self.name.to_owned();
        let first = BY_TIME.scan(ctx, BY_TIME.prefix_of(&turn).limit(1))?.pop();
        let (id, since) = match first {
            Some((_, since, id)) => (Some(id), since),
            None => (None, ctx.env().time),
        };
        Ok(LongestWait { turn, id, since })
    }
}

pub(crate) fn longest_waits(ctx: &QueryCtx) -> Result<Vec<LongestWait>, Error> {
    Turn::ALL
        .into_iter()
        .map(|turn| waiting_line(turn).longest(ctx))
        .collect()
}
