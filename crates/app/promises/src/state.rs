//! Every table promises keeps: each promise, what began under it and is not over, the last few
//! counted, each time it broke, who listens where, and what was heard and not counted yet.
use ::program::schema::Table;
use ::program::{Error, ExecCtx, QueryCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Renamed, Set};

use crate::{Break, Case, Counted, Promise, PromiseId, Which};

/// An address, its program under the id it had when a promise first named it.
pub type Path = String;

/// What the work on a promise is for: one that began under it, or, where none, its breaking.
pub type Work = Option<Path>;

/// What was announced at an address somebody listens at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Heard {
    pub addresses: Vec<Path>,
    pub kind: String,
    pub text: String,
    pub closed: bool,
}

impl Heard {
    /// Each address it happened at, with every path above it that somebody may listen at.
    pub fn places(&self) -> impl Iterator<Item = (&Path, Path)> {
        self.addresses.iter().flat_map(|address| {
            let above = subscriber_trait::lineage(address).unwrap_or_default();
            above.into_iter().map(move |path| (address, path))
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum What {
    Heard(Heard),
    /// The time what began there had to be kept by had come.
    Due {
        promise: PromiseId,
        address: Path,
    },
    Reported {
        promise: PromiseId,
        kept: bool,
        said: String,
    },
}

/// One that waits to be counted, and when it came.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Taken {
    pub time: u64,
    pub what: What,
}

/// How far the first in a line was judged: which of its places that reaches, and the last it was
/// judged for there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Judged {
    pub place: u32,
    pub promise: PromiseId,
    pub work: Option<Work>,
}

/// A line: its first and the number the next in it takes, the block a count is booked for, and
/// whether the last count was refused, so that the next judges one by itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waiting {
    pub first: u64,
    pub next: u64,
    pub judged: Option<Judged>,
    pub booked: u64,
    pub one_by_one: bool,
}

/// A break task assigned by this program, until its holder speaks or somebody chooses another.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub task: crate::TaskId,
    pub holder: crate::AccountNumber,
    pub due: u64,
    pub through: u64,
    pub passed: Vec<crate::AccountNumber>,
}

pub const ASKED: Map<PromiseId, Asked> = Map::new("asked/");
pub const LAST: Item<PromiseId> = Item::new("last");
pub const PROMISES: Map<PromiseId, Promise> = Map::new("promises/");
pub const STANDING: Set<PromiseId> = Set::new("standing/");
pub const ENDED: Set<PromiseId> = Set::new("ended/");

pub const CASES: Map<(PromiseId, Path), Case> = Map::new("cases/");
pub const COUNTED: Map<(PromiseId, u64), Counted> = Map::new("counted/");
pub const BREAKS: Map<(PromiseId, u64), Break> = Map::new("breaks/");
pub const TASK_AT: Map<(PromiseId, u64), Path> = Map::new("task-at/");

/// Who listens at an address: a promise for its measure (none), or for this work of it.
pub const HEARD_AT: Set<(Which, Path, PromiseId, Option<Work>)> = Set::new("heard-at/");
/// Where the work on a promise is heard of now.
pub const WORK_AT: Map<(PromiseId, Work), Vec<Path>> = Map::new("work-at/");
/// The programs those addresses name.
pub const NAMES: Renamed = Renamed::new("heard-name/");

pub const WAITING: Map<Which, Waiting> = Map::new("line/");
pub const TAKEN: Map<(Which, u64), Taken> = Map::new("taken/");
/// The first in the agreed promises' line that is counted for a promise: what came before it was
/// agreed to waited in the proposals'.
pub const JOINED: Map<PromiseId, u64> = Map::new("joined/");

pub const TABLES: &[Table] = &[
    LAST.table(),
    PROMISES.table(),
    STANDING.table(),
    ENDED.table(),
    CASES.table(),
    COUNTED.table(),
    BREAKS.table(),
    TASK_AT.table(),
    HEARD_AT.table(),
    WORK_AT.table(),
    ASKED.table(),
    NAMES.table(),
    WAITING.table(),
    TAKEN.table(),
    JOINED.table(),
];

pub(crate) fn promise(ctx: &QueryCtx, id: PromiseId) -> Result<Promise, Error> {
    PROMISES.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "there is no promise {id}: Promises lists the ones that are kept or proposed"
        ))
    })
}

pub(crate) fn proposed(ctx: &ExecCtx) -> Result<PromiseId, Error> {
    let id = LAST.get(ctx)?.unwrap_or(0) + 1;
    LAST.put(ctx, &id);
    Ok(id)
}

/// What began at an address and counts for a promise: one that began before it was agreed to does not.
pub(crate) fn case(
    ctx: &QueryCtx,
    promise: &Promise,
    address: &Path,
) -> Result<Option<Case>, Error> {
    let case = CASES.get(ctx, &(promise.id, address.clone()))?;
    Ok(case.filter(|case| case.since >= promise.counts_since()))
}
