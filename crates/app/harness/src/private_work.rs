//! Which frames of a conversation are work of a private one, a place only some may read by its own
//! program's word (the `resource` trait's `Readers::Peers`). What wakes an agent at rest says where
//! it was asked, and all it then says and does until it rests again belongs there. Each frame is
//! noted as it is kept, a row only where those places change; `sight.rs` asks them what a reader sees.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use ::program::{AccountNumber, Error, ExecCtx, Principal, QueryCtx, Range};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::Resource;
use resource_trait::Readers;
use store::Map;

use crate::bookings::NOT_DELIVERED;
use crate::calls::ANSWERED_LATE;
use crate::gists::Toolbox;
use crate::state::{BOOKINGS, CALLS, FRAMES, READ_LATER, WORK};
use crate::threads::lasting;
use crate::{
    Body, Booking, EndOf, Frame, HarnessNotice, Place, ThreadRow, Waiter, end_told, said_in,
};

pub(crate) const WALK: &str = "work of private conversations noted";
pub(crate) const WALK_AGAIN: &str = "private work told by notices kept as words noted";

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
pub(crate) const NOTED_AGAIN: Map<u64, NotedAgain> = Map::new("private-work-again/");
/// The conversation that made each call whose end another one was told, by the one told and the call.
pub(crate) const MADE_IN: Map<(u64, String), u64> = Map::new("call-made-in/");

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

/// A conversation as it stands after the last of its frames `WALK_AGAIN` has noted once more.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct NotedAgain {
    work: PrivateWork,
    /// The places that frame was noted as work of before.
    before: Places,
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
    let named = lasting(ctx, thread)?.and_then(|one| Place::of_key(&one.place));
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

/// What a notice the conversation never heard tells of, by the words it is kept as: it is work of that
/// beside what it stands among. None where nothing says whose that is, so that nobody is let in by them.
pub(crate) fn of_unheard(
    ctx: &QueryCtx,
    thread: u64,
    body: &Body,
) -> Result<Option<Places>, Error> {
    let Body::Notice { text } = body else {
        return Ok(Some(Places::new()));
    };
    let row = crate::agents::thread(ctx, thread)?;
    let work = PRIVATE_WORK.get(ctx, &thread)?.unwrap_or_default();
    Origins::of(ctx, &row).of_unheard(&work, text)
}

pub(crate) fn topic_set(ctx: &ExecCtx, thread: u64) {
    TOPIC_SET.put(ctx, &thread, &ctx.env().height);
}

/// A notice meant for one conversation may reach another, and names the call it tells the end of alone.
pub(crate) fn told(ctx: &ExecCtx, thread: u64, meant_for: Option<u64>, notice: &HarnessNotice) {
    let made = match notice {
        HarnessNotice::Call { call, .. } => meant_for.map(|made_in| (made_in, call)),
        HarnessNotice::WorkEnded { of, .. } => match &of.waiter {
            Waiter::Call { thread, call, .. } => Some((*thread, call)),
            Waiter::Run { .. } => None,
        },
        _ => None,
    };
    if let Some((made_in, call)) = made.filter(|(made_in, _)| *made_in != thread) {
        MADE_IN.put(ctx, &(thread, call.clone()), &made_in);
    }
}

pub(crate) fn begun(ctx: &ExecCtx, row: &ThreadRow) {
    PRIVATE_WORK.put(ctx, &row.id, &PrivateWork::of(ctx, row));
}

impl PrivateWork {
    /// One no place was given names the place it first heard at, which is not its home.
    fn of(ctx: &QueryCtx, row: &ThreadRow) -> PrivateWork {
        let kept_at = match crate::external::is_external(ctx, row.id) {
            true => Place::of_key(&row.place),
            false => crate::channels::opened_bound(&row.place, &row.title),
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

    /// As a walk begins at one, with none of its frames noted.
    fn before_the_first(ctx: &QueryCtx, row: &ThreadRow) -> PrivateWork {
        PrivateWork {
            walked: Some(0),
            ..PrivateWork::of(ctx, row)
        }
    }
}

/// One whose program can't say is noted too, since `sight.rs` asks who reads it each time it is read.
fn is_private(ctx: &QueryCtx, at: &Resource) -> bool {
    match crate::messages::access(ctx, at) {
        Ok(Some(access)) => access.is_some_and(|access| access.readers != Readers::Anyone),
        Ok(None) | Err(_) => true,
    }
}

pub(crate) fn kept(ctx: &ExecCtx, owner: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    let work = PRIVATE_WORK.get(ctx, &owner.id)?;
    let Some(before) = work.filter(|work| work.walked.is_none()) else {
        return Ok(());
    };
    let origins = Origins::of(ctx, owner);
    let frame = std::slice::from_ref(frame);
    let work = note_each(ctx, owner, &origins, before.clone(), frame, &[])?;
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
    let work = note_each(ctx, owner, &origins, work, frames, &[])?;
    PRIVATE_WORK.put(ctx, &owner.id, &work);
    Ok(())
}

/// `before` is what each frame was noted as work of already, and goes on being: empty where none was.
fn note_each(
    ctx: &ExecCtx,
    owner: &ThreadRow,
    origins: &Origins,
    mut work: PrivateWork,
    frames: &[Frame],
    before: &[Places],
) -> Result<PrivateWork, Error> {
    let mut toolbox = Toolbox::of_agent(ctx, owner);
    let nowhere = Places::new();
    for (at, frame) in frames.iter().enumerate() {
        work.walked = work.walked.map(|_| frame.seq);
        let brings = origins.brings(&work, &frame.body)?;
        let before = before.get(at).unwrap_or(&nowhere);
        let is_all_open = work.ever.is_empty() && brings.is_empty() && before.is_empty();
        if is_all_open {
            continue;
        }
        let mut here = work_at(origins, &mut work, frame, brings)?;
        here.extend(before.iter().cloned());
        note(ctx, owner.id, frame, &here)?;
        if let Body::Turn { said, stop, .. } = &frame.body {
            work.rests_since = match toolbox.ends(said, *stop) {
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

/// What a frame is work of, and how the conversation stands after it.
fn work_at(
    origins: &Origins,
    work: &mut PrivateWork,
    frame: &Frame,
    brings: Places,
) -> Result<Places, Error> {
    work.ever.extend(brings.iter().cloned());
    if origins.wakes(work, frame)? {
        work.places = work.home.iter().cloned().collect();
        work.rests_since = None;
    }
    work.places.extend(brings);
    Ok(match &frame.body {
        Body::Compaction { .. } => work.ever.clone(),
        _ => work.places.clone(),
    })
}

fn note(ctx: &ExecCtx, thread: u64, frame: &Frame, here: &Places) -> Result<(), Error> {
    let at = (thread, frame.height, frame.seq);
    let goes_on = newest(ctx, thread, frame.height, frame.seq - 1)? == *here;
    if !goes_on {
        PRIVATE_FROM.put(ctx, &at, here);
    } else if PRIVATE_FROM.has(ctx, &at) {
        PRIVATE_FROM.remove(ctx, &at);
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

    /// Whether it gives an agent at rest a turn: any input does but one that is read later, and the
    /// good end of a call of the turn it rests after, which waited for none.
    fn wakes(&self, work: &PrivateWork, frame: &Frame) -> Result<bool, Error> {
        let is_read_later = READ_LATER.has(self.ctx, &(self.calls_of, frame.seq));
        let may_wake = frame.body.input() && !is_read_later;
        let Some(since) = work.rests_since.filter(|_| may_wake) else {
            return Ok(false);
        };
        let ended_well = match &frame.body {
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
            Body::Post { author, text } if *author == Principal::Root => {
                let places = self.of_words(work, text)?;
                Ok(places.unwrap_or_else(|| self.private(&channels_named(text))))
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
            HarnessNotice::Call { call, .. } => self.of_told(work, call),
            HarnessNotice::WorkEnded { of, .. } => match &of.waiter {
                Waiter::Call { thread, call, .. } => self.of_call(work, *thread, call),
                Waiter::Run { entry } => self.of_booking(work, *entry),
            },
            HarnessNotice::Ran { entry, .. } => self.of_booking(work, *entry),
            HarnessNotice::Unanswered { calls } => {
                Ok(self.private(calls.iter().map(|call| &call.place.resource)))
            }
            HarnessNotice::NotTaken { place, .. }
            | HarnessNotice::TakenBack { place, .. }
            | HarnessNotice::Status { place, .. } => {
                let resource = place.as_ref().map(|place| place.address().resource);
                Ok(self.private(&resource))
            }
            HarnessNotice::SaidByAnother { place, .. } | HarnessNotice::HandedOn { place, .. } => {
                Ok(self.private([&place.address().resource]))
            }
            HarnessNotice::OnlyPosted | HarnessNotice::Resting { .. } => Ok(work.places.clone()),
            HarnessNotice::WaitOver { .. }
            | HarnessNotice::WakeOver { .. }
            | HarnessNotice::WaitsGone { .. }
            | HarnessNotice::WrittenDown { .. }
            | HarnessNotice::Notes { .. }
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

    /// What a notice kept as words tells of, none where they name nothing: as `notice_words` writes them,
    /// or as each was kept before `HarnessNotice`, when the first of them named it.
    fn of_words(&self, work: &PrivateWork, text: &str) -> Result<Option<Places>, Error> {
        let mut words = text.split_whitespace();
        let named = [words.next(), words.next(), words.next()];
        let number = named[2].and_then(|word| word.trim_end_matches(',').parse().ok());
        if let Some(call) = call_told(text) {
            return self.of_told(work, call).map(Some);
        }
        let places = match (end_told(text), named, number) {
            (Some(EndOf::Run(entry)), ..) => self.of_booking(work, entry)?,
            (Some(EndOf::Work(closed)), ..) => of_topic(self.ctx, closed)?,
            (Some(EndOf::Wait), ..) => work.ever.clone(),
            (_, [Some("Your"), Some("run"), _], Some(entry)) => self.of_booking(work, entry)?,
            (_, [Some("Work"), Some("conversation"), _], Some(closed)) => {
                of_topic(self.ctx, closed)?
            }
            (_, [Some("Wait" | "Wake"), _, Some("is")], _) => {
                let waited_for = self.private(&channels_named(text));
                work.ever.union(&waited_for).cloned().collect()
            }
            _ => return Ok(None),
        };
        Ok(Some(places))
    }

    fn of_unheard(&self, work: &PrivateWork, text: &str) -> Result<Option<Places>, Error> {
        let late = text.strip_prefix("call ");
        if let Some((call, _)) = late.and_then(|late| late.split_once(ANSWERED_LATE)) {
            return of_call(self.ctx, self.made_in(call)?, call);
        }
        let Some(notice) = text.strip_prefix(NOT_DELIVERED) else {
            return Ok(Some(Places::new()));
        };
        match (said_in(notice), call_told(notice)) {
            (Some(places), _) => Ok(Some(self.private(&places))),
            (None, Some(call)) => of_call(self.ctx, self.made_in(call)?, call),
            (None, None) => self.of_words(work, notice),
        }
    }

    /// The conversation that made a call whose end a notice tells: this one, or the one it was meant for.
    fn made_in(&self, call: &str) -> Result<u64, Error> {
        let elsewhere = MADE_IN.get(self.ctx, &(self.calls_of, call.to_owned()))?;
        Ok(elsewhere.unwrap_or(self.calls_of))
    }

    fn of_told(&self, work: &PrivateWork, call: &str) -> Result<Places, Error> {
        self.of_call(work, self.made_in(call)?, call)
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

/// The call whose end a notice kept as words tells, as `notice_words` names it or as each did before.
fn call_told(words: &str) -> Option<&str> {
    if let Some(EndOf::Call(call)) = end_told(words) {
        return Some(call);
    }
    let mut words = words.split_whitespace().skip(1);
    words.next().filter(|word| *word == "call")?;
    words.next()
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
        Some(harness_contract::rooms::room(named.trim_end_matches(':')))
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
        let work = note_each(ctx, row, &Origins::of(ctx, row), work, frames, &[])?;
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
        && crate::channels::opened_bound(&row.place, &row.title).is_some()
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

/// Each conversation that ever worked for a private place once more, since an earlier build took every
/// notice kept as words for everyone's. What a frame was noted as work of it stays, so none is told to
/// more people than it was.
pub(crate) fn note_again_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let note = |row: &ThreadRow, frames: &[Frame]| {
        let NotedAgain { work, mut before } = NOTED_AGAIN.get(ctx, &row.id)?.unwrap_or_default();
        let mut each = Vec::new();
        for frame in frames {
            if let Some(noted) = PRIVATE_FROM.get(ctx, &(row.id, frame.height, frame.seq))? {
                before = noted;
            }
            each.push(before.clone());
        }
        let work = note_each(ctx, row, &Origins::of(ctx, row), work, frames, &each)?;
        NOTED_AGAIN.put(ctx, &row.id, &NotedAgain { work, before });
        Ok(())
    };
    let next = |row: &ThreadRow, limit| not_noted_again(ctx, row, limit);
    crate::transcript::unnoted_page(ctx, after, limit, next, note)
}

/// The next frames to note once more, none once all are. A conversation `WALK` is in the middle of begins
/// anew there instead.
fn not_noted_again(ctx: &ExecCtx, row: &ThreadRow, limit: u64) -> Result<Vec<Frame>, Error> {
    let Some(noted) = PRIVATE_WORK.get(ctx, &row.id)? else {
        return Ok(Vec::new());
    };
    if noted.walked.is_some() {
        begin_to_note(ctx, row)?;
        return Ok(Vec::new());
    }
    if noted.ever.is_empty() {
        return Ok(Vec::new());
    }
    let again = match NOTED_AGAIN.get(ctx, &row.id)? {
        Some(again) => again,
        None => {
            let again = NotedAgain {
                work: PrivateWork::before_the_first(ctx, row),
                before: Places::new(),
            };
            NOTED_AGAIN.put(ctx, &row.id, &again);
            again
        }
    };
    let mut work = again.work;
    let next = FRAMES.after(ctx, row.id, work.walked.unwrap_or_default(), limit)?;
    if !next.is_empty() {
        return Ok(next);
    }
    work.walked = None;
    work.places.extend(noted.places);
    work.ever.extend(noted.ever);
    PRIVATE_WORK.put(ctx, &row.id, &work);
    NOTED_AGAIN.remove(ctx, &row.id);
    Ok(next)
}

fn begin_to_note(ctx: &ExecCtx, row: &ThreadRow) -> Result<PrivateWork, Error> {
    let work = PrivateWork::before_the_first(ctx, row);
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
    let stood = lasting(ctx, opened)?.is_some_and(|work| row.opened <= work.opened);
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
