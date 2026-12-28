//! Which frames of a conversation are work of a private one, a place only some may read by its own
//! program's word (conversations' `Readers::Peers`). What wakes an agent at rest says where it was
//! asked, and all it then says and does until it rests again belongs there. Each frame is noted as it
//! is kept, a row only where those places change; `sight.rs` asks them what a reader sees.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::{Readers, Resource};
use store::Map;

use crate::gists::Toolbox;
use crate::state::{BOOKINGS, CALLS, FRAMES, THREADS, WORK};
use crate::{Body, Booking, Frame, HarnessNotice, Place, ThreadRow, Waiter};

pub(crate) const WALK: &str = "work of private conversations noted";

const CHAT_CHANNEL: &str = " in chat channel ";
const DROPPED: &str = "harness reports: agent ";

pub(crate) type Places = BTreeSet<Resource>;

/// The private places the frames of a conversation are work of, from this block and frame on.
pub(crate) const PRIVATE_FROM: Map<(u64, u64, u64), Places> = Map::new("private-from/");
pub(crate) const PRIVATE_WORK: Map<u64, PrivateWork> = Map::new("private-work/");
/// The block each conversation's topic was last set at.
pub(crate) const TOPIC_SET: Map<u64, u64> = Map::new("topic-set/");
/// The conversation that wrote the handoff each conversation of `open_work` began with.
pub(crate) const HANDOFF_FROM: Map<u64, u64> = Map::new("handoff-from/");

/// How a conversation stands after the last of its frames that is noted.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct PrivateWork {
    /// The last of its older frames that is noted; none once each is noted as it is kept.
    walked: Option<u64>,
    /// Where it rests, the block its last turn was asked by; none while it works.
    rests_since: Option<u64>,
    /// The private place it is bound to.
    home: Option<Resource>,
    /// The ones it works for now, or did until it rested.
    places: Places,
    /// Every one it ever worked for.
    ever: Places,
}

fn newest(ctx: &QueryCtx, thread: u64, height: u64, seq: u64) -> Result<Places, Error> {
    let first = PRIVATE_FROM.prefix_of(&thread).start;
    let past = [PRIVATE_FROM.key(&(thread, height, seq)), vec![0]].concat();
    let row = Range::new(first, Some(past)).reverse().limit(1);
    let row = PRIVATE_FROM.scan(ctx, row)?.pop();
    Ok(row.map(|(_, places)| places).unwrap_or_default())
}

pub(crate) fn of_frame(ctx: &QueryCtx, thread: u64, frame: &Frame) -> Result<Places, Error> {
    newest(ctx, thread, frame.height, frame.seq)
}

pub(crate) fn now(ctx: &QueryCtx, thread: u64) -> Result<Places, Error> {
    newest(ctx, thread, u64::MAX, u64::MAX)
}

/// The place an older conversation names, until the walk has noted all of it: whose work each frame is
/// is not known before, so everything there is told as if it was asked at that place.
pub(crate) fn place_till_noted(ctx: &QueryCtx, thread: u64) -> Result<Option<Resource>, Error> {
    let work = PRIVATE_WORK.get(ctx, &thread)?;
    if work.is_some_and(|work| work.walked.is_none()) {
        return Ok(None);
    }
    let row = THREADS.get(ctx, &thread)?;
    let named = row.and_then(|row| Place::of_key(&row.place));
    Ok(named.map(|place| place.address().resource))
}

/// What a conversation did in a block, as work of what it was at when the block began and when it
/// ended: a turn may end and the next begin in one.
pub(crate) fn in_block(ctx: &QueryCtx, thread: u64, height: u64) -> Result<Places, Error> {
    let mut places = newest(ctx, thread, height, 0)?;
    places.extend(newest(ctx, thread, height, u64::MAX)?);
    Ok(places)
}

pub(crate) fn ever(ctx: &QueryCtx, thread: u64) -> Result<Places, Error> {
    let work = PRIVATE_WORK.get(ctx, &thread)?;
    Ok(work.map(|work| work.ever).unwrap_or_default())
}

pub(crate) fn of_call(ctx: &QueryCtx, thread: u64, call: &str) -> Result<Option<Places>, Error> {
    let made = CALLS.get(ctx, &(thread, call.to_owned()))?;
    made.map(|row| in_block(ctx, thread, row.made)).transpose()
}

/// The work a run was booked in, none where it names no conversation.
pub(crate) fn of_booking(ctx: &QueryCtx, booking: &Booking) -> Result<Option<Places>, Error> {
    let places = booking
        .thread
        .map(|thread| in_block(ctx, thread, booking.booked));
    places.transpose()
}

pub(crate) fn of_topic(ctx: &QueryCtx, thread: u64) -> Result<Places, Error> {
    let mut places = match TOPIC_SET.get(ctx, &thread)? {
        Some(height) => in_block(ctx, thread, height)?,
        None => Places::new(),
    };
    let work = PRIVATE_WORK.get(ctx, &thread)?;
    places.extend(work.and_then(|work| work.home));
    Ok(places)
}

/// What an input that no frame holds yet is work of.
pub(crate) fn of_input(ctx: &QueryCtx, row: &ThreadRow, body: &Body) -> Result<Places, Error> {
    let work = PRIVATE_WORK.get(ctx, &row.id)?.unwrap_or_default();
    Origins::of(ctx, row).brings(&work, body)
}

pub(crate) fn topic_set(ctx: &ExecCtx, thread: u64) {
    TOPIC_SET.put(ctx, &thread, &ctx.env().height);
}

pub(crate) fn begun(ctx: &ExecCtx, row: &ThreadRow) {
    PRIVATE_WORK.put(ctx, &row.id, &PrivateWork::of(ctx, row));
}

impl PrivateWork {
    /// One no place was given names the place it first heard at, which is not its home.
    fn of(ctx: &QueryCtx, row: &ThreadRow) -> PrivateWork {
        let kept_at = match crate::external::is_external(ctx, row.id) {
            true => Place::of_key(&row.place),
            false => crate::channels::opened_bound(row),
        };
        let home = kept_at.map(|place| place.address().resource);
        let home = home.filter(|at| is_private(ctx, at));
        let places: Places = home.iter().cloned().collect();
        PrivateWork {
            home,
            ever: places.clone(),
            places,
            ..PrivateWork::default()
        }
    }
}

fn is_private(ctx: &QueryCtx, at: &Resource) -> bool {
    !crate::sight::readers(ctx, at).is_ok_and(|readers| readers == Readers::Anyone)
}

pub(crate) fn kept(ctx: &ExecCtx, owner: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    let work = PRIVATE_WORK.get(ctx, &owner.id)?;
    let Some(before) = work.filter(|work| work.walked.is_none()) else {
        return Ok(());
    };
    let origins = Origins::of(ctx, owner);
    let frame = std::slice::from_ref(frame);
    let work = note_each(ctx, owner, &origins, before.clone(), frame)?;
    if work != before {
        PRIVATE_WORK.put(ctx, &owner.id, &work);
    }
    Ok(())
}

pub(crate) fn copied(
    ctx: &ExecCtx,
    from: u64,
    owner: &ThreadRow,
    frames: &[Frame],
) -> Result<(), Error> {
    if let Some(set) = TOPIC_SET.get(ctx, &from)? {
        TOPIC_SET.put(ctx, &owner.id, &set);
    }
    let mut work = PrivateWork::of(ctx, owner);
    work.ever.extend(ever(ctx, from)?);
    let origins = Origins {
        calls_of: from,
        ..Origins::of(ctx, owner)
    };
    let work = note_each(ctx, owner, &origins, work, frames)?;
    PRIVATE_WORK.put(ctx, &owner.id, &work);
    Ok(())
}

fn note_each(
    ctx: &ExecCtx,
    owner: &ThreadRow,
    origins: &Origins,
    mut work: PrivateWork,
    frames: &[Frame],
) -> Result<PrivateWork, Error> {
    let mut toolbox = Toolbox::of_agent(ctx, owner);
    for (at, frame) in frames.iter().enumerate() {
        work.walked = work.walked.map(|_| frame.seq);
        let brings = origins.brings(&work, &frame.body)?;
        let is_all_open = work.ever.is_empty() && brings.is_empty();
        if is_all_open {
            continue;
        }
        note(ctx, origins, owner.id, &mut work, frame, brings)?;
        if let Body::Turn { said, .. } = &frame.body {
            work.rests_since = match toolbox.ends(said) {
                true => Some(height_before(ctx, owner.id, frames, at)?),
                false => None,
            };
        }
    }
    Ok(work)
}

/// The block the frame before one was kept at: a turn was asked by then.
fn height_before(ctx: &QueryCtx, thread: u64, frames: &[Frame], at: usize) -> Result<u64, Error> {
    if let Some(before) = at.checked_sub(1) {
        return Ok(frames[before].height);
    }
    let before = FRAMES.get(ctx, &(thread, frames[at].seq - 1))?;
    Ok(before.map_or(0, |frame| frame.height))
}

fn note(
    ctx: &ExecCtx,
    origins: &Origins,
    thread: u64,
    work: &mut PrivateWork,
    frame: &Frame,
    brings: Places,
) -> Result<(), Error> {
    work.ever.extend(brings.iter().cloned());
    if origins.wakes(work, &frame.body)? {
        work.places = work.home.iter().cloned().collect();
        work.rests_since = None;
    }
    work.places.extend(brings);
    let here = match &frame.body {
        Body::Compaction { .. } => &work.ever,
        _ => &work.places,
    };
    if now(ctx, thread)? != *here {
        PRIVATE_FROM.put(ctx, &(thread, frame.height, frame.seq), here);
    }
    Ok(())
}

/// Where what a conversation hears comes from.
struct Origins<'a> {
    ctx: &'a QueryCtx,
    agent: AccountNumber,
    /// The conversation whose calls its frames name: another where they are copied of that one.
    calls_of: u64,
    private: RefCell<BTreeMap<Resource, bool>>,
}

impl<'a> Origins<'a> {
    fn of(ctx: &'a QueryCtx, row: &ThreadRow) -> Origins<'a> {
        Origins {
            ctx,
            agent: row.agent,
            calls_of: row.id,
            private: RefCell::default(),
        }
    }

    fn private<'r>(&self, at: impl IntoIterator<Item = &'r Resource>) -> Places {
        let mut known = self.private.borrow_mut();
        let at = at.into_iter().filter(|at| {
            let asked = || is_private(self.ctx, at);
            *known.entry((*at).clone()).or_insert_with(asked)
        });
        at.cloned().collect()
    }

    /// Whether it gives an agent at rest a turn: any input does but the good end of a call of the
    /// turn it rests after, which waited for none.
    fn wakes(&self, work: &PrivateWork, body: &Body) -> Result<bool, Error> {
        let Some(since) = work.rests_since.filter(|_| body.input()) else {
            return Ok(false);
        };
        let ended_well = match body {
            Body::Result { call, failed, .. } | Body::Arrived { call, failed, .. } => {
                (!failed).then_some(call)
            }
            Body::Read { call, .. } => Some(call),
            _ => None,
        };
        let Some(call) = ended_well else {
            return Ok(true);
        };
        let made = CALLS.get(self.ctx, &(self.calls_of, call.clone()))?;
        Ok(made.is_some_and(|row| row.made <= since))
    }

    fn brings(&self, work: &PrivateWork, body: &Body) -> Result<Places, Error> {
        if let Some(call) = body.ends() {
            return self.of_call(work, self.calls_of, call);
        }
        match body {
            Body::Heard { items } => {
                let said = items.iter().flat_map(|item| {
                    let names = item.envelope.names.iter().map(|named| &named.place);
                    names.chain([&item.envelope.place])
                });
                Ok(self.private(said.map(|spot| &spot.resource)))
            }
            Body::Harness { notice } => self.of_notice(work, notice),
            Body::Post { author, .. } if *author == Principal::Account(self.agent) => {
                Ok(Places::new())
            }
            #[allow(deprecated)]
            Body::Post { text, .. } | Body::Light { text, .. } => {
                Ok(self.private(&channels_named(text)))
            }
            _ => Ok(Places::new()),
        }
    }

    fn of_notice(&self, work: &PrivateWork, notice: &HarnessNotice) -> Result<Places, Error> {
        match notice {
            HarnessNotice::Call { call, .. } => self.of_call(work, self.calls_of, call),
            HarnessNotice::WorkEnded { of, .. } => match &of.waiter {
                Waiter::Call { thread, call, .. } => self.of_call(work, *thread, call),
                Waiter::Run { entry } => self.of_booking(work, *entry),
            },
            HarnessNotice::Ran { entry, .. } => self.of_booking(work, *entry),
            HarnessNotice::Unanswered { calls } => {
                Ok(self.private(calls.iter().map(|call| &call.place.resource)))
            }
            HarnessNotice::NotTaken { place, .. } | HarnessNotice::TakenBack { place, .. } => {
                let resource = place.as_ref().map(|place| place.address().resource);
                Ok(self.private(&resource))
            }
            HarnessNotice::OnlyPosted | HarnessNotice::Resting { .. } => Ok(work.places.clone()),
            HarnessNotice::WaitOver { .. }
            | HarnessNotice::WakeOver { .. }
            | HarnessNotice::WaitsGone { .. }
            | HarnessNotice::WrittenDown { .. }
            | HarnessNotice::LeftOut { .. } => Ok(work.ever.clone()),
            HarnessNotice::WorkClosed { .. }
            | HarnessNotice::Handed { .. }
            | HarnessNotice::Rules { .. }
            | HarnessNotice::Context { .. }
            | HarnessNotice::ContextChanged { .. }
            | HarnessNotice::SystemChanged { .. }
            | HarnessNotice::SystemRestored
            | HarnessNotice::Renewed { .. }
            | HarnessNotice::ModelChange { .. }
            | HarnessNotice::RoomForWork { .. }
            | HarnessNotice::ToolsChanged { .. } => Ok(Places::new()),
        }
    }

    fn of_call(&self, work: &PrivateWork, thread: u64, call: &str) -> Result<Places, Error> {
        let made_here = thread == self.calls_of;
        if made_here && work.ever.is_empty() {
            return Ok(Places::new());
        }
        let places = of_call(self.ctx, thread, call)?;
        Ok(places.unwrap_or_else(|| match work.rests_since {
            Some(_) => work.ever.clone(),
            None => Places::new(),
        }))
    }

    fn of_booking(&self, work: &PrivateWork, entry: u64) -> Result<Places, Error> {
        let places = match BOOKINGS.get(self.ctx, &entry)? {
            Some(booking) => of_booking(self.ctx, &booking)?,
            None => None,
        };
        Ok(places.unwrap_or_else(|| work.ever.clone()))
    }
}

/// The rooms a post kept before what is heard was kept in fields names: the one it was said in, in its
/// first line, and in a report of dropped messages the one of each, in a line of its own.
fn channels_named(text: &str) -> Vec<Resource> {
    let first = text
        .lines()
        .next()
        .filter(|line| !line.starts_with(DROPPED));
    let said_in = first.and_then(|line| {
        let (_, rest) = line.split_once(CHAT_CHANNEL)?;
        let named = rest.split([',', ' ']).next()?;
        Some(chat_contract::room(named.trim_end_matches(':')))
    });
    let reports = text.lines().filter(|line| line.starts_with(DROPPED));
    let dropped_in = reports.filter_map(|line| {
        let (_, rest) = line.split_once(CHAT_CHANNEL)?;
        let (named, _) = rest.split_once(", message ")?;
        let place = Place::at(named, None).ok()?;
        Some(place.address().resource)
    });
    said_in.into_iter().chain(dropped_in).collect()
}

/// The older frames a page at a time, the newest conversation first.
pub(crate) fn note_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let note = |row: &ThreadRow, frames: &[Frame]| {
        for frame in frames {
            note_handoff(ctx, row, frame)?;
        }
        let work = PRIVATE_WORK.get(ctx, &row.id)?.unwrap_or_default();
        let work = note_each(ctx, row, &Origins::of(ctx, row), work, frames)?;
        PRIVATE_WORK.put(ctx, &row.id, &work);
        if work.ever.is_empty() {
            return Ok(());
        }
        let mut each = frames.iter();
        each.try_for_each(|frame| note_topic(ctx, row.id, frame))
    };
    let next = |row: &ThreadRow, limit| unnoted(ctx, row, limit);
    crate::transcript::unnoted_page(ctx, after, limit, next, note)
}

/// The next frames to note, none once all are. One opened bound to a place everyone reads works for
/// all until it is asked something in private, so up to there what it was asked is read and no other
/// frame.
fn unnoted(ctx: &ExecCtx, row: &ThreadRow, limit: u64) -> Result<Vec<Frame>, Error> {
    let work = match PRIVATE_WORK.get(ctx, &row.id)? {
        Some(work) => work,
        None => begin_to_note(ctx, row)?,
    };
    let Some(walked) = work.walked else {
        return Ok(Vec::new());
    };
    let works_for_all = work.ever.is_empty()
        && crate::channels::opened_bound(row).is_some()
        && crate::moments::are_noted(ctx, row)?;
    let next = match works_for_all {
        true => crate::moments::asked_after(ctx, row.id, walked, limit)?,
        false => FRAMES.after(ctx, row.id, walked, limit)?,
    };
    if next.is_empty() {
        let walked = None;
        PRIVATE_WORK.put(ctx, &row.id, &PrivateWork { walked, ..work });
        return Ok(next);
    }
    if !works_for_all {
        return Ok(next);
    }
    let origins = Origins::of(ctx, row);
    let mut asked = Vec::new();
    for frame in next {
        let is_private = !origins.brings(&work, &frame.body)?.is_empty();
        asked.push(frame);
        if is_private {
            break;
        }
    }
    Ok(asked)
}

fn begin_to_note(ctx: &ExecCtx, row: &ThreadRow) -> Result<PrivateWork, Error> {
    let work = PrivateWork {
        walked: Some(0),
        ..PrivateWork::of(ctx, row)
    };
    PRIVATE_WORK.put(ctx, &row.id, &work);
    if let Some(opener) = WORK.get(ctx, &row.id)? {
        HANDOFF_FROM.put(ctx, &row.id, &opener);
    }
    Ok(work)
}

/// The conversation an earlier build opened from this one is named by the answer of its `open_work`,
/// and by the word that it closed, which an heir of the opener may have heard instead.
fn note_handoff(ctx: &ExecCtx, row: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    let opened = match &frame.body {
        Body::Result {
            tool,
            text,
            failed: false,
            ..
        }
        | Body::Arrived {
            tool,
            text,
            failed: false,
            ..
        } if tool == crate::tools::OPENS_WORK => crate::tools::work_opened(text),
        Body::Harness {
            notice: HarnessNotice::WorkClosed { conversation, .. },
        } if !HANDOFF_FROM.has(ctx, conversation) => Some(*conversation),
        _ => None,
    };
    let Some(opened) = opened else {
        return Ok(());
    };
    let stood = THREADS
        .get(ctx, &opened)?
        .is_some_and(|work| row.opened <= work.opened);
    if stood {
        HANDOFF_FROM.put(ctx, &opened, &row.id);
    }
    Ok(())
}

fn note_topic(ctx: &ExecCtx, thread: u64, frame: &Frame) -> Result<(), Error> {
    let Body::Turn { said, .. } = &frame.body else {
        return Ok(());
    };
    let is_newer = TOPIC_SET
        .get(ctx, &thread)?
        .is_none_or(|set| set < frame.height);
    let sets_it = is_newer && crate::gists::calls(said, crate::tools::SETS_TOPIC);
    if sets_it {
        TOPIC_SET.put(ctx, &thread, &frame.height);
    }
    Ok(())
}
