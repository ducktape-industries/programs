//! Every table triggers keeps: each trigger, which figure has which on it, the things that are beyond a
//! limit or on their way to it, each time one was met with what crossed it then, and which figures were
//! read and not judged yet.
use ::program::schema::Table;
use ::program::{Error, ExecCtx, QueryCtx, not_found};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::{Crossing, Filed, Firing, Question, Trigger, TriggerId};

/// A thing of a trigger that is not plainly within its limits: whether it is taken for crossed, and how
/// many readings in a row say otherwise by now, since which one, and which was the last looked at.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Watched {
    pub crossed: bool,
    pub otherwise: u32,
    pub since: u64,
    pub read: u64,
}

/// The triggers on a figure that was read, judged one after the other: the block the next is booked for,
/// the last that was judged, and whether the figure was read again in the meantime.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Round {
    pub booked: u64,
    pub after: Option<TriggerId>,
    pub again: bool,
}

pub const LAST: Item<TriggerId> = Item::new("last");
pub const TRIGGERS: Map<TriggerId, Trigger> = Map::new("triggers/");
/// What a trigger answers, where whoever set it said.
pub const QUESTIONS: Map<TriggerId, Question> = Map::new("questions/");
/// Where a trigger is filed, from the first time somebody put it in a group.
pub const GROUPS: Map<TriggerId, Filed> = Map::new("groups/");
pub const STANDING: Set<TriggerId> = Set::new("standing/");
pub const ENDED: Set<TriggerId> = Set::new("ended/");

/// The triggers that stand, by when each was judged last.
pub const JUDGED: Set<(u64, TriggerId)> = Set::new("judged/");

/// Which triggers are judged once a figure was read.
pub const ON: Set<(String, TriggerId)> = Set::new("on/");
pub const DUE: Map<String, Round> = Map::new("due/");
pub const WATCHED: Map<(TriggerId, String), Watched> = Map::new("watched/");

/// How far the current recipient had the chance to answer, and who let their turn pass.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub due: Option<u64>,
    pub through: u64,
    pub passed: Vec<::program::AccountNumber>,
}

pub const ASKED: Map<(TriggerId, u64), Asked> = Map::new("asked/");
pub const FIRINGS: Map<(TriggerId, u64), Firing> = Map::new("firings/");
/// Every one of them by when it began.
pub const BEGAN: Set<(u64, TriggerId, u64)> = Set::new("began/");
pub const CROSSED: Map<(TriggerId, u64, String), Crossing> = Map::new("crossed/");

pub const TABLES: &[Table] = &[
    LAST.table(),
    TRIGGERS.table(),
    QUESTIONS.table(),
    GROUPS.table(),
    STANDING.table(),
    ENDED.table(),
    JUDGED.table(),
    ON.table(),
    DUE.table(),
    WATCHED.table(),
    FIRINGS.table(),
    ASKED.table(),
    BEGAN.table(),
    CROSSED.table(),
];

pub(crate) fn trigger(ctx: &QueryCtx, id: TriggerId) -> Result<Trigger, Error> {
    TRIGGERS.get(ctx, &id)?.ok_or_else(|| {
        not_found(format!(
            "there is no trigger {id}: Triggers lists the ones that stand"
        ))
    })
}

/// The group a trigger is in now.
pub(crate) fn group_of(ctx: &QueryCtx, id: TriggerId) -> Result<Option<String>, Error> {
    Ok(GROUPS.get(ctx, &id)?.and_then(|filed| filed.group))
}

pub(crate) fn firing(ctx: &QueryCtx, trigger: TriggerId, n: u64) -> Result<Firing, Error> {
    FIRINGS.get(ctx, &(trigger, n))?.ok_or_else(|| {
        not_found(format!(
            "trigger {trigger} was not met a time {n}: Firings lists each time it was"
        ))
    })
}

pub(crate) fn numbered(ctx: &ExecCtx) -> Result<TriggerId, Error> {
    let id = LAST.get(ctx)?.unwrap_or(0) + 1;
    LAST.put(ctx, &id);
    Ok(id)
}
