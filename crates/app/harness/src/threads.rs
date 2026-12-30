//! What harness keeps of a conversation, apart by what moves it, since a standing question is answered
//! again each time a row it read changes: `LASTING` what no step moves, `NOW` what each step writes.
//! `LAST_READ` spares decoding `NOW`'s bytes again, which are read every time all the same.
use std::cell::RefCell;

use ::program::schema::Table;
use ::program::{BlobId, Error, ExecCtx, Order, QueryCtx, Range, corrupt};
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use model_wire::pace::Pace;
use store::{Batch, Item, Map, Set};

use crate::moments::Noted;
use crate::payloads::Payloads;
use crate::public_activity::Does;
use crate::state::{Lane, Live, Pick, newest_first};
use crate::{Asking, Context, Place, Route, Stop, Tally, Thinking, ThreadRow, apart};

#[cfg(test)]
mod tests;

/// Every conversation that asks its model, has a tool call open or hears a stream. One that asks no
/// model is listed too, so who asks reads its row.
pub const ASKING: Set<(AccountNumber, u64)> = Set::new("asking-by-agent/");
pub const ASKING_KEPT: Item<bool> = Item::new("asking-kept");
pub const MOVED: Map<AccountNumber, u64> = Map::new("moved-by-agent/");

pub(crate) const LASTING: Map<u64, Lasting> = Map::new("conversation-lasting/");
pub(crate) const NOW: Map<u64, Now> = Map::new("conversation-now/");
pub(crate) const TURNS: Map<u64, Turn> = Map::new("conversation-turn/");

/// What no step of a conversation moves.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Lasting {
    pub id: u64,
    pub agent: AccountNumber,
    pub manager: AccountNumber,
    pub place: String,
    pub title: String,
    pub opened: u64,
    pub closed: bool,
}

/// The rest of a conversation's `ThreadRow`: how far it has come.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Reached {
    pub frames: u64,
    pub last_input: u64,
    pub seen: u64,
    pub last_stop: Option<Stop>,
    pub asking: Asking,
    pub open_calls: u32,
    pub held: u64,
    pub sealed: u64,
    pub base: u64,
    pub tail_from: u64,
    pub summary: Option<u64>,
    pub context: Context,
    pub compact_before: Option<u64>,
    pub last_height: u64,
    pub last_time: u64,
}

#[derive(Clone, Debug, Default, PartialEq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Now {
    pub reached: Option<Reached>,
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
    /// The newest frame somebody said, and where.
    pub input: Option<(u64, Place)>,
    /// Where what the turn answers was said.
    pub origin: Option<Place>,
    pub pace: Later<Option<Pace>>,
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

/// All of a conversation's rows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Rows {
    pub lasting: Option<Lasting>,
    pub now: Now,
    pub turn: Option<Turn>,
}

pub(crate) fn parted(row: ThreadRow) -> (Lasting, Reached) {
    let lasting = Lasting {
        id: row.id,
        agent: row.agent,
        manager: row.manager,
        place: row.place,
        title: row.title,
        opened: row.opened,
        closed: row.closed,
    };
    let reached = Reached {
        frames: row.frames,
        last_input: row.last_input,
        seen: row.seen,
        last_stop: row.last_stop,
        asking: row.asking,
        open_calls: row.open_calls,
        held: row.held,
        sealed: row.sealed,
        base: row.base,
        tail_from: row.tail_from,
        summary: row.summary,
        context: row.context,
        compact_before: row.compact_before,
        last_height: row.last_height,
        last_time: row.last_time,
    };
    (lasting, reached)
}

fn joined(lasting: Lasting, reached: Reached) -> ThreadRow {
    ThreadRow {
        id: lasting.id,
        agent: lasting.agent,
        manager: lasting.manager,
        place: lasting.place,
        title: lasting.title,
        opened: lasting.opened,
        closed: lasting.closed,
        frames: reached.frames,
        last_input: reached.last_input,
        seen: reached.seen,
        last_stop: reached.last_stop,
        asking: reached.asking,
        open_calls: reached.open_calls,
        held: reached.held,
        sealed: reached.sealed,
        base: reached.base,
        tail_from: reached.tail_from,
        summary: reached.summary,
        context: reached.context,
        compact_before: reached.compact_before,
        last_height: reached.last_height,
        last_time: reached.last_time,
    }
}

impl Now {
    fn is_at_work(&self) -> bool {
        self.reached.as_ref().is_some_and(|reached| {
            let asks_or_calls = reached.asking != Asking::Idle || reached.open_calls > 0;
            asks_or_calls || !self.streams.is_empty()
        })
    }
}

thread_local! {
    static LAST_READ: RefCell<Option<(Vec<u8>, Now)>> = const { RefCell::new(None) };
}

fn read(ctx: &QueryCtx, id: u64) -> Result<Option<(Vec<u8>, Now)>, Error> {
    let key = NOW.key(&id);
    let Some(bytes) = ctx.get(&key) else {
        return Ok(None);
    };
    if let Some(last) = LAST_READ.take().filter(|(last, _)| *last == bytes) {
        return Ok(Some(last));
    }
    let decoded = borsh::from_slice(&bytes);
    let now = decoded.map_err(|fault| corrupt(NOW.prefix(), &key, fault))?;
    Ok(Some((bytes, now)))
}

fn ask<T>(ctx: &QueryCtx, id: u64, ask: impl FnOnce(&Now) -> T) -> Result<T, Error> {
    let Some((bytes, now)) = read(ctx, id)? else {
        let before = apart::gathered(ctx, id)?.map(|rows| rows.now);
        return Ok(ask(&before.unwrap_or_default()));
    };
    let answer = ask(&now);
    LAST_READ.set(Some((bytes, now)));
    Ok(answer)
}

fn read_to_change(ctx: &ExecCtx, id: u64) -> Result<(Vec<u8>, Now), Error> {
    if let Some(read) = read(ctx, id)? {
        return Ok(read);
    }
    apart::join(ctx, id)?;
    let joined = read(ctx, id)?;
    Ok(joined.unwrap_or_else(|| {
        let none_yet = Now::default();
        (abi::encode(&none_yet), none_yet)
    }))
}

// as the store's own tables, a row that does not read traps whoever writes over it
fn readable<T>(read: Result<T, Error>) -> T {
    match read {
        Ok(read) => read,
        Err(fault) => panic!("{fault}"),
    }
}

fn change<T>(ctx: &ExecCtx, id: u64, change: impl FnOnce(&mut Now) -> T) -> T {
    let (before, mut now) = readable(read_to_change(ctx, id));
    let was_at_work = now.is_at_work();
    let answer = change(&mut now);
    let after = abi::encode(&now);
    if after != before {
        ctx.set(NOW.key(&id), after.as_slice());
        let is_at_work = now.is_at_work();
        let moved = match is_at_work == was_at_work {
            true => None,
            false => readable(lasting(ctx, id)),
        };
        if let Some(lasting) = moved {
            list_as_at_work(ctx, &lasting, is_at_work);
        }
    }
    LAST_READ.set(Some((after, now)));
    answer
}

fn list_as_at_work(ctx: &ExecCtx, lasting: &Lasting, is_at_work: bool) {
    let key = (lasting.agent, newest_first(lasting.id));
    match (ASKING.has(ctx, &key), is_at_work) {
        (false, true) => ASKING.insert(ctx, &key),
        (true, false) => ASKING.remove(ctx, &key),
        (true, true) | (false, false) => {}
    }
}

pub(crate) fn keep(ctx: &ExecCtx, id: u64, rows: Rows) {
    if let Some(lasting) = &rows.lasting {
        LASTING.put(ctx, &id, lasting);
        list_as_at_work(ctx, lasting, rows.now.is_at_work());
    }
    if let Some(turn) = &rows.turn {
        TURNS.put(ctx, &id, turn);
    }
    NOW.put(ctx, &id, &rows.now);
}

pub(crate) fn lasting(ctx: &QueryCtx, id: u64) -> Result<Option<Lasting>, Error> {
    match LASTING.get(ctx, &id)? {
        Some(lasting) => Ok(Some(lasting)),
        None => Ok(apart::thread(ctx, id)?.map(|row| parted(row).0)),
    }
}

pub(crate) fn turn(ctx: &QueryCtx, id: u64) -> Result<Option<Turn>, Error> {
    match TURNS.get(ctx, &id)? {
        Some(turn) => Ok(Some(turn)),
        None => Ok(apart::gathered(ctx, id)?.and_then(|rows| rows.turn)),
    }
}

pub(crate) fn set_turn(ctx: &ExecCtx, id: u64, turn: &Turn) -> Result<(), Error> {
    apart::join(ctx, id)?;
    TURNS.put(ctx, &id, turn);
    Ok(())
}

pub(crate) fn clear_turn(ctx: &ExecCtx, id: u64) -> Result<(), Error> {
    apart::join(ctx, id)?;
    if TURNS.has(ctx, &id) {
        TURNS.remove(ctx, &id);
    }
    Ok(())
}

pub struct Threads;

impl Threads {
    pub fn get(&self, ctx: &QueryCtx, id: &u64) -> Result<Option<ThreadRow>, Error> {
        let Some(reached) = ask(ctx, *id, |now| now.reached.clone())? else {
            return Ok(None);
        };
        Ok(lasting(ctx, *id)?.map(|lasting| joined(lasting, reached)))
    }

    pub fn put(&self, ctx: &ExecCtx, id: &u64, row: &ThreadRow) {
        let moved = row.last_time == ctx.env().time;
        if moved {
            MOVED.put(ctx, &row.agent, &row.last_time);
        }
        let (lasting, reached) = parted(row.clone());
        let kept = readable(LASTING.get(ctx, id));
        if kept.is_none() {
            readable(apart::join(ctx, *id));
        }
        if kept.as_ref() != Some(&lasting) {
            LASTING.put(ctx, id, &lasting);
        }
        change(ctx, *id, |now| now.reached = Some(reached));
    }

    /// The key a walk over every conversation goes on after.
    pub fn key(&self, id: &u64) -> Vec<u8> {
        LASTING.key(id)
    }

    /// The key such a walk goes on after that has been at none yet.
    pub fn before_all(&self) -> Vec<u8> {
        LASTING.prefix().into()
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

fn walked_to(key: &[u8]) -> Option<u64> {
    let read = LASTING.key_of(key).or_else(|_| apart::key_of(key));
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

/// One value of a conversation's `NOW` row, read and written as a table by the conversation's number is.
pub struct Part<V: 'static> {
    of: fn(&Now) -> &Option<V>,
    of_mut: fn(&mut Now) -> &mut Option<V>,
}

macro_rules! part {
    ($name:ident) => {
        $crate::threads::Part::new(|now| &now.$name, |now| &mut now.$name)
    };
}
pub(crate) use part;

impl<V: Clone + 'static> Part<V> {
    pub(crate) const fn new(
        of: fn(&Now) -> &Option<V>,
        of_mut: fn(&mut Now) -> &mut Option<V>,
    ) -> Part<V> {
        Part { of, of_mut }
    }

    pub fn get(&self, ctx: &QueryCtx, id: &u64) -> Result<Option<V>, Error> {
        ask(ctx, *id, |now| (self.of)(now).clone())
    }

    pub fn has(&self, ctx: &QueryCtx, id: &u64) -> bool {
        self.get(ctx, id).is_ok_and(|value| value.is_some())
    }

    pub fn put(&self, ctx: &ExecCtx, id: &u64, value: &V) {
        change(ctx, *id, |now| {
            *(self.of_mut)(now) = Some(value.clone());
        });
    }

    pub fn remove(&self, ctx: &ExecCtx, id: &u64) {
        change(ctx, *id, |now| *(self.of_mut)(now) = None);
    }
}

pub(crate) fn open_calls(ctx: &QueryCtx, id: u64) -> Result<Vec<OpenCall>, Error> {
    ask(ctx, id, |now| now.calls.clone())
}

/// Notes what is so of an open call, and lets the call out of the row once nothing is.
pub(crate) fn note_call<T>(
    ctx: &ExecCtx,
    id: u64,
    call: &str,
    note: impl FnOnce(&mut OpenCall) -> T,
) -> T {
    change(ctx, id, |now| {
        let at = now.calls.iter().position(|open| open.call == call);
        let at = at.unwrap_or_else(|| {
            now.calls.push(OpenCall {
                call: call.to_owned(),
                relays: false,
                waited: false,
            });
            now.calls.len() - 1
        });
        let open = &mut now.calls[at];
        let noted = note(open);
        let stands = open.relays || open.waited;
        if !stands {
            now.calls.remove(at);
        }
        noted
    })
}

pub(crate) fn streams(ctx: &QueryCtx, id: u64) -> Result<Vec<Streaming>, Error> {
    ask(ctx, id, |now| now.streams.clone())
}

pub(crate) fn listen(ctx: &ExecCtx, id: u64, stream: Streaming) {
    change(ctx, id, |now| {
        now.streams.retain(|open| open.watch != stream.watch);
        now.streams.push(stream);
    });
}

/// The call that hears a stream is made in this block, the one before it cut off or not made yet.
pub(crate) fn called_again(ctx: &ExecCtx, id: u64, watch: u64) {
    change(ctx, id, |now| {
        let mut streams = now.streams.iter_mut();
        if let Some(stream) = streams.find(|open| open.watch == watch) {
            stream.made = ctx.env().height;
        }
    });
}

pub(crate) fn unlisten(ctx: &ExecCtx, id: u64, watch: u64) {
    change(ctx, id, |now| {
        now.streams.retain(|open| open.watch != watch);
    });
}

pub(crate) fn clock(ctx: &QueryCtx, id: u64, purpose: &str) -> Result<Option<Clock>, Error> {
    ask(ctx, id, |now| {
        let mut clocks = now.clocks.iter();
        clocks.find(|clock| clock.purpose == purpose).cloned()
    })
}

fn set_clock(ctx: &ExecCtx, id: u64, clock: Clock) {
    change(ctx, id, |now| {
        now.clocks.retain(|kept| kept.purpose != clock.purpose);
        now.clocks.push(clock);
    });
}

/// Notes that a model call goes out, and names it for the usage records.
pub(crate) fn model_called(ctx: &ExecCtx, id: u64, purpose: &str) {
    let calls = change(ctx, id, |now| {
        now.model_calls += 1;
        now.purpose = Some(purpose.to_owned());
        now.model_calls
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
    ask(ctx, id, |now| now.purpose.clone())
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
        ask(ctx, id, |now| !now.live.is_empty())
    }

    pub(crate) fn index_of(
        &self,
        ctx: &QueryCtx,
        id: u64,
        call: &str,
    ) -> Result<Option<u64>, Error> {
        ask(ctx, id, |now| {
            let mut live = now.live.iter();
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
        let mut calls = ask(ctx, id, |now| now.live.clone())?;
        calls.sort_by_key(|call| call.index);
        let whole = |call: LiveCall| Ok((call.index, self.whole(ctx, id, call)?));
        calls.into_iter().map(whole).collect()
    }

    pub(crate) fn get(&self, ctx: &QueryCtx, key: &(u64, u64)) -> Result<Option<Live>, Error> {
        let (id, index) = *key;
        let call = ask(ctx, id, |now| {
            let mut calls = now.live.iter();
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
        change(ctx, id, |now| {
            now.live.retain(|call| call.index != index);
            now.live.push(LiveCall { index, call, ended });
        });
        Ok(())
    }

    pub(crate) fn remove(&self, ctx: &ExecCtx, key: &(u64, u64)) {
        let (id, index) = *key;
        let ended = change(ctx, id, |now| {
            let ended = now
                .live
                .iter()
                .any(|call| call.index == index && call.ended);
            now.live.retain(|call| call.index != index);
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
