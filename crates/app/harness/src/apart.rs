//! The tables a conversation was kept in before it was one row (`threads.rs`): the first write of a
//! conversation brings what they hold of it into its row, and an upgrade brings the rest.
use std::collections::BTreeSet;

use ::program::schema::Table;
use ::program::{BlobId, EntryId, Error, ExecCtx, Order, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Set};

use crate::moments::Noted;
use crate::public_activity::Does;
use crate::state::{CALLS, LIVE, Lane, Pick, WATCHES};
use crate::threads::{Clock, LiveCall, ModelAsk, OpenCall, STORED, Stored, Streaming, Turn, past};
use crate::{CallState, Place, Route, Tally, Thinking, ThreadRow, ToolKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct AskKept {
    pub made: u64,
    pub config: BlobId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Flight {
    pub made: u64,
    pub moved: u64,
    pub wait: u64,
    pub config: Option<BlobId>,
    pub watch: Option<EntryId>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct TurnSoFar {
    pub tools: u64,
    pub latest: String,
}

pub(crate) const THREAD: Map<u64, ThreadRow> = Map::new("thread/");
pub(crate) const ASKS: Map<u64, AskKept> = Map::new("model_ask/");
pub(crate) const FLIGHTS: Map<u64, Flight> = Map::new("flight/");
pub(crate) const STREAMS: Map<(u64, u64), Flight> = Map::new("streaming/");
pub(crate) const STREAMS_DO: Map<(u64, u64), Does> = Map::new("activity-stream/");
pub(crate) const WITH_OPEN_CALLS: Set<u64> = Set::new("with-open-calls/");
const RELAYING: Map<u64, Vec<String>> = Map::new("relaying/");
const WAITED: Set<(u64, String)> = Set::new("call-waited/");
const LANES: Map<u64, Lane> = Map::new("asked-lane/");
const THINKING: Map<u64, Thinking> = Map::new("asked-thinking/");
const PICKS: Map<u64, Pick> = Map::new("picked/");
const PREFERRED: Map<u64, (String, String)> = Map::new("preferred-account/");
const ROUTES: Map<u64, Route> = Map::new("route/");
const TALLIES: Map<u64, Tally> = Map::new("tally/");
const NOTED: Map<u64, Noted> = Map::new("noted/");
const LAST_TURNS: Map<u64, u64> = Map::new("last-turn/");
const REPLIES: Map<u64, u64> = Map::new("reply-number/");
const MODEL_CALLS: Map<u64, u64> = Map::new("usage-attempt/");
const PURPOSES: Map<u64, String> = Map::new("usage-purpose/");
const EXECUTIONS: Map<(u64, String), String> = Map::new("usage-execution/");
const STARTS: Map<(u64, String), u64> = Map::new("usage-start/");
const ENDS: Map<(u64, String), u64> = Map::new("usage-end/");
pub(crate) const TURNS: Map<u64, TurnSoFar> = Map::new("activity-turn/");
pub(crate) const KINDS: Map<u64, ToolKind> = Map::new("activity-kind/");
pub(crate) const ICONS: Map<u64, String> = Map::new("activity-icon/");
pub(crate) const INPUTS: Map<u64, (u64, Place)> = Map::new("activity-input/");
pub(crate) const ORIGINS: Map<u64, Place> = Map::new("activity-origin/");

pub(crate) const TABLES: [Table; 27] = [
    THREAD.table(),
    ASKS.table(),
    FLIGHTS.table(),
    STREAMS.table(),
    STREAMS_DO.table(),
    WITH_OPEN_CALLS.table(),
    RELAYING.table(),
    WAITED.table(),
    LANES.table(),
    THINKING.table(),
    PICKS.table(),
    PREFERRED.table(),
    ROUTES.table(),
    TALLIES.table(),
    NOTED.table(),
    LAST_TURNS.table(),
    REPLIES.table(),
    MODEL_CALLS.table(),
    PURPOSES.table(),
    EXECUTIONS.table(),
    STARTS.table(),
    ENDS.table(),
    TURNS.table(),
    KINDS.table(),
    ICONS.table(),
    INPUTS.table(),
    ORIGINS.table(),
];

pub(crate) const PREFIXES: &[&str] = &[
    THREAD.prefix(),
    ASKS.prefix(),
    FLIGHTS.prefix(),
    STREAMS.prefix(),
    STREAMS_DO.prefix(),
    WITH_OPEN_CALLS.prefix(),
    RELAYING.prefix(),
    WAITED.prefix(),
    LANES.prefix(),
    THINKING.prefix(),
    PICKS.prefix(),
    PREFERRED.prefix(),
    ROUTES.prefix(),
    TALLIES.prefix(),
    NOTED.prefix(),
    LAST_TURNS.prefix(),
    REPLIES.prefix(),
    MODEL_CALLS.prefix(),
    PURPOSES.prefix(),
    EXECUTIONS.prefix(),
    STARTS.prefix(),
    ENDS.prefix(),
    TURNS.prefix(),
    KINDS.prefix(),
    ICONS.prefix(),
    INPUTS.prefix(),
    ORIGINS.prefix(),
];

const MODEL_CALL_PURPOSES: [&str; 3] = ["", "summary", "metadata"];

/// The conversations these tables name that have a tool call open or hear a stream.
pub(crate) fn at_work(ctx: &QueryCtx) -> Result<Vec<u64>, Error> {
    let mut at_work = WITH_OPEN_CALLS.all(ctx)?;
    let streaming = STREAMS.all(ctx)?.into_iter();
    at_work.extend(streaming.map(|((id, _), _)| id));
    Ok(at_work)
}

/// Brings a conversation into its row, where it is not one yet.
pub(crate) fn join(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    if let Some(stored) = gathered(ctx, id)? {
        crate::threads::join(ctx, id, &stored);
    }
    Ok(())
}

/// What these tables hold of a conversation, none where it is a row of its own, or none at all.
pub(crate) fn gathered(ctx: &QueryCtx, id: u64) -> Result<Option<Stored>, Error> {
    let Some(thread) = THREAD.get(ctx, &id)? else {
        return Ok(None);
    };
    Ok(Some(Stored {
        ask: ask(ctx, id)?,
        calls: calls(ctx, id)?,
        live: live(ctx, id)?,
        streams: streams(ctx, id)?,
        lane: LANES.get(ctx, &id)?,
        thinking: THINKING.get(ctx, &id)?,
        pick: PICKS.get(ctx, &id)?,
        preferred: PREFERRED.get(ctx, &id)?,
        route: ROUTES.get(ctx, &id)?,
        tally: TALLIES.get(ctx, &id)?,
        noted: NOTED.get(ctx, &id)?,
        last_turn: LAST_TURNS.get(ctx, &id)?,
        replies: REPLIES.get(ctx, &id)?,
        model_calls: MODEL_CALLS.get(ctx, &id)?.unwrap_or_default(),
        purpose: PURPOSES.get(ctx, &id)?,
        clocks: clocks(ctx, id)?,
        turn: turn(ctx, id)?,
        input: INPUTS.get(ctx, &id)?,
        origin: ORIGINS.get(ctx, &id)?,
        thread: Some(thread),
    }))
}

fn ask(ctx: &QueryCtx, id: u64) -> Result<Option<ModelAsk>, Error> {
    let asked = ASKS.get(ctx, &id)?.map(|ask| (ask.made, Some(ask.config)));
    let asked = match asked {
        Some(asked) => Some(asked),
        None => FLIGHTS
            .get(ctx, &id)?
            .map(|flight| (flight.made, flight.config)),
    };
    Ok(asked.map(|(made, config)| ModelAsk { made, config }))
}

fn turn(ctx: &QueryCtx, id: u64) -> Result<Option<Turn>, Error> {
    let Some(turn) = TURNS.get(ctx, &id)? else {
        return Ok(None);
    };
    Ok(Some(Turn {
        tools: turn.tools,
        latest: Does {
            words: turn.latest,
            kind: KINDS.get(ctx, &id)?,
            icon: ICONS.get(ctx, &id)?,
        },
    }))
}

fn calls(ctx: &QueryCtx, id: u64) -> Result<Vec<OpenCall>, Error> {
    let relays = match RELAYING.get(ctx, &id)? {
        Some(relays) => relays,
        None if !WITH_OPEN_CALLS.has(ctx, &id) => Vec::new(),
        None => {
            let calls = CALLS.scan(ctx, CALLS.prefix_of(&id))?.into_iter();
            let relays = calls.filter(|(_, row)| row.state == CallState::Relaying);
            relays.map(|((_, call), _)| call).collect()
        }
    };
    let waited = WAITED.scan(ctx, WAITED.prefix_of(&id))?.into_iter();
    let waited: BTreeSet<String> = waited.map(|(_, call)| call).collect();
    let open: BTreeSet<&String> = relays.iter().chain(&waited).collect();
    let open = open.into_iter().map(|call| OpenCall {
        call: call.clone(),
        relays: relays.contains(call),
        waited: waited.contains(call),
    });
    Ok(open.collect())
}

fn live(ctx: &QueryCtx, id: u64) -> Result<Vec<LiveCall>, Error> {
    let outcomes = LIVE.outcomes();
    let kept = outcomes.scan(ctx, outcomes.prefix_of(&id))?.into_iter();
    let live = kept.map(|((_, index), live)| LiveCall {
        index,
        call: live.call,
        ended: live.outcome.is_some(),
    });
    Ok(live.collect())
}

fn streams(ctx: &QueryCtx, id: u64) -> Result<Vec<Streaming>, Error> {
    let mut streams = Vec::new();
    for ((_, watch), flight) in STREAMS.scan(ctx, STREAMS.prefix_of(&id))? {
        streams.push(Streaming {
            watch,
            call: WATCHES
                .get(ctx, &watch)?
                .map_or_else(String::new, |row| row.call),
            does: STREAMS_DO.get(ctx, &(id, watch))?,
            made: flight.made,
        });
    }
    Ok(streams)
}

fn clocks(ctx: &QueryCtx, id: u64) -> Result<Vec<Clock>, Error> {
    let mut clocks = Vec::new();
    for purpose in MODEL_CALL_PURPOSES {
        let key = (id, purpose.to_owned());
        let clock = Clock {
            purpose: purpose.to_owned(),
            execution: EXECUTIONS.get(ctx, &key)?,
            started: STARTS.get(ctx, &key)?,
            ended: ENDS.get(ctx, &key)?,
        };
        let called = clock.execution.is_some() || clock.started.is_some() || clock.ended.is_some();
        if called {
            clocks.push(clock);
        }
    }
    Ok(clocks)
}

/// Takes a conversation out of these tables, whose row now says all they did.
pub(crate) fn let_go(ctx: &ExecCtx, id: u64) {
    if !THREAD.has(ctx, &id) {
        return;
    }
    let readable = |read: Result<Vec<(u64, u64)>, Error>| match read {
        Ok(keys) => keys,
        Err(fault) => panic!("{fault}"),
    };
    let unended = live(ctx, id).map(|live| {
        let unended = live.into_iter().filter(|call| !call.ended);
        unended.map(|call| (id, call.index)).collect()
    });
    for key in readable(unended) {
        LIVE.outcomes().remove(ctx, &key);
    }
    let streams = STREAMS.scan(ctx, STREAMS.prefix_of(&id));
    let streams = streams.map(|rows| rows.into_iter().map(|(key, _)| key).collect());
    for key in readable(streams) {
        STREAMS.remove(ctx, &key);
        STREAMS_DO.remove(ctx, &key);
    }
    let waited = WAITED.scan(ctx, WAITED.prefix_of(&id)).unwrap_or_default();
    for key in waited {
        WAITED.remove(ctx, &key);
    }
    for purpose in MODEL_CALL_PURPOSES {
        let key = (id, purpose.to_owned());
        EXECUTIONS.remove(ctx, &key);
        STARTS.remove(ctx, &key);
        ENDS.remove(ctx, &key);
    }
    let by_number = [
        THREAD.key(&id),
        ASKS.key(&id),
        FLIGHTS.key(&id),
        WITH_OPEN_CALLS.key(&id),
        RELAYING.key(&id),
        LANES.key(&id),
        THINKING.key(&id),
        PICKS.key(&id),
        PREFERRED.key(&id),
        ROUTES.key(&id),
        TALLIES.key(&id),
        NOTED.key(&id),
        LAST_TURNS.key(&id),
        REPLIES.key(&id),
        MODEL_CALLS.key(&id),
        PURPOSES.key(&id),
        TURNS.key(&id),
        KINDS.key(&id),
        ICONS.key(&id),
        INPUTS.key(&id),
        ORIGINS.key(&id),
    ];
    for key in by_number {
        ctx.delete(key);
    }
}

/// The numbers of the conversations of both, in order.
pub(crate) fn ids(
    ctx: &QueryCtx,
    after: Option<u64>,
    order: Order,
    limit: u64,
) -> Result<Vec<u64>, Error> {
    let every = |prefix: &str| Range {
        order,
        limit: Some(limit),
        ..Range::prefix(prefix)
    };
    let kept = past(every(STORED.prefix()), after, |id| STORED.key(id));
    let apart = past(every(THREAD.prefix()), after, |id| THREAD.key(id));
    let mut ids = BTreeSet::new();
    for entry in STORED.entries(ctx, kept)? {
        ids.insert(STORED.key_of(&entry.key)?);
    }
    for entry in THREAD.entries(ctx, apart)? {
        ids.insert(THREAD.key_of(&entry.key)?);
    }
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    Ok(match order {
        Order::Ascending => ids.into_iter().take(limit).collect(),
        Order::Descending => ids.into_iter().rev().take(limit).collect(),
    })
}

/// Brings a page of conversations into their rows, then lets go of what no conversation claimed.
pub(crate) fn joined_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let every = Range::prefix(THREAD.prefix());
    let left = match &after {
        None => Some(every),
        Some(joined) => every.admits(joined).then(|| every.after(joined)),
    };
    let entries = match left {
        Some(left) => THREAD.entries(ctx, left.limit(limit))?,
        None => Vec::new(),
    };
    let Some(last) = entries.last().map(|entry| entry.key.clone()) else {
        return Ok(moves::clear(ctx, PREFIXES, after, limit));
    };
    for entry in entries {
        join(ctx, THREAD.key_of(&entry.key)?)?;
    }
    Ok(Some(last))
}

#[cfg(test)]
mod tests;
