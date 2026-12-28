//! A conversation's one row (`Stored`): what its readers are told of it (`ThreadRow`) and, beside
//! that, whatever a step of it writes each time, so a step writes this row once. Each part is read
//! and written by itself, through the name it has in `state.rs`: whoever holds a `ThreadRow` over
//! other writes puts back that part alone. Beside the row stand the conversations at work
//! (`ASKING`) and when each agent's last moved (`MOVED`). A run asks for one conversation's parts many
//! times over, so what the last bytes it read hold stays decoded beside them (`LAST_READ`).
use std::cell::RefCell;

use ::program::schema::Table;
use ::program::{BlobId, Error, ExecCtx, Order, QueryCtx, Range, corrupt};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use store::{Batch, Item, Map, Set};

use crate::moments::Noted;
use crate::payloads::Payloads;
use crate::public_activity::Does;
use crate::state::{Lane, Live, Pick, newest_first};
use crate::{Asking, Place, Route, Tally, Thinking, ThreadRow, apart};

#[cfg(test)]
mod tests;

/// Every conversation that asks its model, has a tool call open or hears a stream. One that asks no
/// model is listed too, so who asks reads its row.
pub const ASKING: Set<(AccountNumber, u64)> = Set::new("asking-by-agent/");
pub const ASKING_KEPT: Item<bool> = Item::new("asking-kept");
pub const MOVED: Map<AccountNumber, u64> = Map::new("moved-by-agent/");

pub(crate) const STORED: Map<u64, Stored> = Map::new("conversation/");

#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Stored {
    pub thread: Option<ThreadRow>,
    pub ask: Option<ModelAsk>,
    pub calls: Vec<OpenCall>,
    pub live: Vec<LiveCall>,
    pub streams: Vec<Streaming>,
    pub lane: Option<Lane>,
    pub thinking: Option<Thinking>,
    pub pick: Option<Pick>,
    pub preferred: Option<(String, String)>,
    pub route: Option<Route>,
    pub tally: Option<Tally>,
    pub noted: Option<Noted>,
    pub last_turn: Option<u64>,
    pub replies: Option<u64>,
    pub model_calls: u64,
    pub purpose: Option<String>,
    pub clocks: Vec<Clock>,
    pub turn: Option<Turn>,
    /// The newest frame somebody said, and where.
    pub input: Option<(u64, Place)>,
    /// Where what the turn answers was said.
    pub origin: Option<Place>,
}

/// The model call a conversation waits on, made at block `made` with the configuration `config`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct ModelAsk {
    pub made: u64,
    pub config: Option<BlobId>,
}

/// A tool call that did not end yet, as long as one of these is so of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct OpenCall {
    pub call: String,
    /// It has done nothing yet that stays: it is to run, or it reads.
    pub relays: bool,
    /// The conversation goes on once it ended.
    pub waited: bool,
}

/// A call made as the reply that makes it still streams, by its place in the reply. How it ended
/// waits beside the row (`Lives`) until the reply is a frame.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct LiveCall {
    pub index: u64,
    pub call: String,
    pub ended: bool,
}

/// A stream a tool call opened at block `made`, by its number in `watched/`, and what the call does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Streaming {
    pub watch: u64,
    pub call: String,
    pub does: Option<Does>,
    pub made: u64,
}

/// How many tools a turn has called so far, and what the last one does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Turn {
    pub tools: u64,
    pub latest: Does,
}

/// When the last model call of one purpose went out and ended, and its name in the usage records.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Clock {
    pub purpose: String,
    pub execution: Option<String>,
    pub started: Option<u64>,
    pub ended: Option<u64>,
}

impl Stored {
    fn at_work(&self) -> Option<&ThreadRow> {
        let row = self.thread.as_ref()?;
        let works = row.asking != Asking::Idle || row.open_calls > 0 || !self.streams.is_empty();
        works.then_some(row)
    }
}

thread_local! {
    static LAST_READ: RefCell<Option<(Vec<u8>, Stored)>> = const { RefCell::new(None) };
}

// The row's bytes, none where the conversation is not a row yet, and what they hold. They are read
// each time: an op undone, or whoever wrote while this run waited, may have changed them.
fn read(ctx: &QueryCtx, id: u64) -> Result<(Option<Vec<u8>>, Stored), Error> {
    let key = STORED.key(&id);
    let Some(bytes) = ctx.get(&key) else {
        return Ok((None, apart::gathered(ctx, id)?.unwrap_or_default()));
    };
    if let Some((_, stored)) = LAST_READ.take().filter(|(last, _)| *last == bytes) {
        return Ok((Some(bytes), stored));
    }
    let decoded = borsh::from_slice(&bytes);
    let stored = decoded.map_err(|fault| corrupt(STORED.prefix(), &key, fault))?;
    Ok((Some(bytes), stored))
}

fn ask<T>(ctx: &QueryCtx, id: u64, ask: impl FnOnce(&Stored) -> T) -> Result<T, Error> {
    let (bytes, stored) = read(ctx, id)?;
    let answer = ask(&stored);
    LAST_READ.set(bytes.map(|bytes| (bytes, stored)));
    Ok(answer)
}

// as the store's own tables, a row that does not read traps whoever writes over it
fn change<T>(ctx: &ExecCtx, id: u64, change: impl FnOnce(&mut Stored) -> T) -> T {
    let (bytes, mut stored) = match read(ctx, id) {
        Ok(read) => read,
        Err(fault) => panic!("{fault}"),
    };
    let is_a_row = bytes.is_some();
    let before = bytes.unwrap_or_else(|| abi::encode(&stored));
    let answer = change(&mut stored);
    let after = abi::encode(&stored);
    if after != before {
        if !is_a_row {
            apart::let_go(ctx, id);
        }
        write(ctx, id, &after, &stored);
    }
    LAST_READ.set(Some((after, stored)));
    answer
}

/// Keeps a conversation the tables before held as its row.
pub(crate) fn join(ctx: &ExecCtx, id: u64, stored: &Stored) {
    apart::let_go(ctx, id);
    write(ctx, id, &abi::encode(stored), stored);
}

fn write(ctx: &ExecCtx, id: u64, bytes: &[u8], stored: &Stored) {
    if let Some(row) = &stored.thread {
        let key = (row.agent, newest_first(row.id));
        match (ASKING.has(ctx, &key), stored.at_work().is_some()) {
            (false, true) => ASKING.insert(ctx, &key),
            (true, false) => ASKING.remove(ctx, &key),
            (true, true) | (false, false) => {}
        }
    }
    ctx.set(STORED.key(&id), bytes);
}

pub struct Threads;

impl Threads {
    pub fn get(&self, ctx: &QueryCtx, id: &u64) -> Result<Option<ThreadRow>, Error> {
        ask(ctx, *id, |stored| stored.thread.clone())
    }

    pub fn put(&self, ctx: &ExecCtx, id: &u64, row: &ThreadRow) {
        let moved = row.last_time == ctx.env().time;
        if moved {
            MOVED.put(ctx, &row.agent, &row.last_time);
        }
        change(ctx, *id, |stored| stored.thread = Some(row.clone()));
    }

    /// The key a walk over every conversation goes on after.
    pub fn key(&self, id: &u64) -> Vec<u8> {
        STORED.key(id)
    }

    /// The key such a walk goes on after that has been at none yet.
    pub fn before_all(&self) -> Vec<u8> {
        STORED.prefix().into()
    }

    pub fn batch(
        &self,
        ctx: &QueryCtx,
        after: Option<&[u8]>,
        limit: u64,
    ) -> Result<Batch<u64, ThreadRow>, Error> {
        let ids = apart::ids(ctx, after.and_then(walked_to), Order::Ascending, limit)?;
        let full = limit > 0 && ids.len() as u64 == limit;
        let next = ids.last().filter(|_| full).map(|id| self.key(id));
        let rows = rows_of(ctx, ids)?;
        Ok(Batch { rows, next })
    }

    /// At most `limit` conversations in the order of their numbers, or against it, past the key one of
    /// them has here or had in the table before this one.
    pub fn page(
        &self,
        ctx: &QueryCtx,
        after: Option<&[u8]>,
        order: Order,
        limit: u64,
    ) -> Result<Vec<(u64, ThreadRow)>, Error> {
        rows_of(
            ctx,
            apart::ids(ctx, after.and_then(walked_to), order, limit)?,
        )
    }
}

fn rows_of(ctx: &QueryCtx, ids: Vec<u64>) -> Result<Vec<(u64, ThreadRow)>, Error> {
    let one = |id: u64| {
        let row = Threads.get(ctx, &id).transpose()?;
        Some(row.map(|row| (id, row)))
    };
    ids.into_iter().filter_map(one).collect()
}

// none for the key of a walk that has been at no conversation yet, here or in the table before
fn walked_to(key: &[u8]) -> Option<u64> {
    let read = apart::THREAD.key_of(key).or_else(|_| STORED.key_of(key));
    read.ok()
}

pub(crate) fn past(range: Range, id: Option<u64>, key: impl Fn(&u64) -> Vec<u8>) -> Range {
    match (id, range.order) {
        (Some(id), Order::Ascending) => range.after(key(&id)),
        (Some(id), Order::Descending) => Range {
            end: Some(key(&id)),
            ..range
        },
        (None, _) => range,
    }
}

/// One value of a conversation's row, read and written as a table by the conversation's number is.
pub struct Part<V: 'static> {
    of: fn(&Stored) -> &Option<V>,
    of_mut: fn(&mut Stored) -> &mut Option<V>,
}

macro_rules! part {
    ($name:ident) => {
        $crate::threads::Part::new(|stored| &stored.$name, |stored| &mut stored.$name)
    };
}
pub(crate) use part;

impl<V: Clone + 'static> Part<V> {
    pub(crate) const fn new(
        of: fn(&Stored) -> &Option<V>,
        of_mut: fn(&mut Stored) -> &mut Option<V>,
    ) -> Part<V> {
        Part { of, of_mut }
    }

    pub fn get(&self, ctx: &QueryCtx, id: &u64) -> Result<Option<V>, Error> {
        ask(ctx, *id, |stored| (self.of)(stored).clone())
    }

    pub fn has(&self, ctx: &QueryCtx, id: &u64) -> bool {
        self.get(ctx, id).is_ok_and(|value| value.is_some())
    }

    pub fn put(&self, ctx: &ExecCtx, id: &u64, value: &V) {
        change(ctx, *id, |stored| {
            *(self.of_mut)(stored) = Some(value.clone());
        });
    }

    pub fn remove(&self, ctx: &ExecCtx, id: &u64) {
        change(ctx, *id, |stored| *(self.of_mut)(stored) = None);
    }
}

pub(crate) fn open_calls(ctx: &QueryCtx, id: u64) -> Result<Vec<OpenCall>, Error> {
    ask(ctx, id, |stored| stored.calls.clone())
}

/// Notes what is so of an open call, and lets the call out of the row once nothing is.
pub(crate) fn note_call<T>(
    ctx: &ExecCtx,
    id: u64,
    call: &str,
    note: impl FnOnce(&mut OpenCall) -> T,
) -> T {
    change(ctx, id, |stored| {
        let at = stored.calls.iter().position(|open| open.call == call);
        let at = at.unwrap_or_else(|| {
            stored.calls.push(OpenCall {
                call: call.to_owned(),
                relays: false,
                waited: false,
            });
            stored.calls.len() - 1
        });
        let open = &mut stored.calls[at];
        let noted = note(open);
        let stands = open.relays || open.waited;
        if !stands {
            stored.calls.remove(at);
        }
        noted
    })
}

pub(crate) fn streams(ctx: &QueryCtx, id: u64) -> Result<Vec<Streaming>, Error> {
    ask(ctx, id, |stored| stored.streams.clone())
}

pub(crate) fn listen(ctx: &ExecCtx, id: u64, stream: Streaming) {
    change(ctx, id, |stored| {
        stored.streams.retain(|open| open.watch != stream.watch);
        stored.streams.push(stream);
    });
}

/// The call that hears a stream is made in this block, the one before it cut off or not made yet.
pub(crate) fn called_again(ctx: &ExecCtx, id: u64, watch: u64) {
    change(ctx, id, |stored| {
        let mut streams = stored.streams.iter_mut();
        if let Some(stream) = streams.find(|open| open.watch == watch) {
            stream.made = ctx.env().height;
        }
    });
}

pub(crate) fn unlisten(ctx: &ExecCtx, id: u64, watch: u64) {
    change(ctx, id, |stored| {
        stored.streams.retain(|open| open.watch != watch);
    });
}

pub(crate) fn clock(ctx: &QueryCtx, id: u64, purpose: &str) -> Result<Option<Clock>, Error> {
    ask(ctx, id, |stored| {
        let mut clocks = stored.clocks.iter();
        clocks.find(|clock| clock.purpose == purpose).cloned()
    })
}

fn set_clock(ctx: &ExecCtx, id: u64, clock: Clock) {
    change(ctx, id, |stored| {
        stored.clocks.retain(|kept| kept.purpose != clock.purpose);
        stored.clocks.push(clock);
    });
}

/// Notes that a model call goes out, and names it for the usage records.
pub(crate) fn model_called(ctx: &ExecCtx, id: u64, purpose: &str) {
    let calls = change(ctx, id, |stored| {
        stored.model_calls += 1;
        stored.purpose = Some(purpose.to_owned());
        stored.model_calls
    });
    let clock = Clock {
        purpose: purpose.to_owned(),
        execution: Some(format!("model/{calls}")),
        started: Some(ctx.env().time),
        ended: None,
    };
    set_clock(ctx, id, clock);
}

/// What the last model call that went out was for.
pub(crate) fn last_purpose(ctx: &QueryCtx, id: u64) -> Result<Option<String>, Error> {
    ask(ctx, id, |stored| stored.purpose.clone())
}

pub(crate) fn model_call_ended(ctx: &ExecCtx, id: u64, purpose: &str) -> Result<(), Error> {
    let clock = clock(ctx, id, purpose)?.unwrap_or_else(|| Clock {
        purpose: purpose.to_owned(),
        execution: None,
        started: None,
        ended: None,
    });
    let ended = Some(ctx.env().time);
    set_clock(ctx, id, Clock { ended, ..clock });
    Ok(())
}

/// The calls a streaming reply made, in its conversation's row, and how each that ended did, in
/// rows of their own as such an answer may be long.
pub(crate) struct Lives(Payloads<(u64, u64), Live>);

impl Lives {
    pub(crate) const fn new(prefix: &'static str, inline: &'static str) -> Lives {
        Lives(Payloads::new(prefix, inline))
    }

    pub(crate) const fn outcomes(&self) -> &Payloads<(u64, u64), Live> {
        &self.0
    }

    pub(crate) const fn tables(&self) -> [Table; 2] {
        [self.0.blob_ids_table(), self.0.inline_table()]
    }

    pub(crate) fn any(&self, ctx: &QueryCtx, id: u64) -> Result<bool, Error> {
        ask(ctx, id, |stored| !stored.live.is_empty())
    }

    pub(crate) fn index_of(
        &self,
        ctx: &QueryCtx,
        id: u64,
        call: &str,
    ) -> Result<Option<u64>, Error> {
        ask(ctx, id, |stored| {
            let mut live = stored.live.iter();
            live.find(|live| live.call == call).map(|live| live.index)
        })
    }

    fn whole(&self, ctx: &QueryCtx, id: u64, call: LiveCall) -> Result<Live, Error> {
        let kept = match call.ended {
            true => self.0.get(ctx, &(id, call.index))?,
            false => None,
        };
        Ok(kept.unwrap_or(Live {
            call: call.call,
            outcome: None,
        }))
    }

    pub(crate) fn of(&self, ctx: &QueryCtx, id: u64) -> Result<Vec<(u64, Live)>, Error> {
        let mut calls = ask(ctx, id, |stored| stored.live.clone())?;
        calls.sort_by_key(|call| call.index);
        let whole = |call: LiveCall| Ok((call.index, self.whole(ctx, id, call)?));
        calls.into_iter().map(whole).collect()
    }

    pub(crate) fn get(&self, ctx: &QueryCtx, key: &(u64, u64)) -> Result<Option<Live>, Error> {
        let (id, index) = *key;
        let call = ask(ctx, id, |stored| {
            let mut calls = stored.live.iter();
            calls.find(|call| call.index == index).cloned()
        })?;
        call.map(|call| self.whole(ctx, id, call)).transpose()
    }

    pub(crate) fn put(&self, ctx: &ExecCtx, key: &(u64, u64), live: &Live) -> Result<(), Error> {
        let (id, index) = *key;
        self.remove(ctx, key);
        let ended = live.outcome.is_some();
        if ended {
            self.0.put(ctx, key, live)?;
        }
        let call = live.call.clone();
        change(ctx, id, |stored| {
            stored.live.retain(|call| call.index != index);
            stored.live.push(LiveCall { index, call, ended });
        });
        Ok(())
    }

    pub(crate) fn remove(&self, ctx: &ExecCtx, key: &(u64, u64)) {
        let (id, index) = *key;
        let ended = change(ctx, id, |stored| {
            let ended = stored
                .live
                .iter()
                .any(|call| call.index == index && call.ended);
            stored.live.retain(|call| call.index != index);
            ended
        });
        if ended {
            self.0.remove(ctx, key);
        }
    }
}

pub(crate) fn asking_kept(ctx: &QueryCtx) -> Result<bool, Error> {
    Ok(ASKING_KEPT.get(ctx)?.unwrap_or(false))
}
