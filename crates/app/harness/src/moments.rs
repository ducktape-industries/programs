//! The frames of a conversation a person follows it by, and how many steps it had taken by each time,
//! noted as each frame is kept. What a moment says stays in its frame, told as `Gists` tells it.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, invalid};
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Set};

use crate::gists::Toolbox;
use crate::sight::Sight;
use crate::state::{CALL_ENDS, FRAMES, THREADS};
use crate::stood::{self, STANDS, STOOD, WorkThrough};
use crate::threads::{Part, part};
use crate::{
    Body, CallSaid, Frame, GistTold, HarnessNotice, Moment, MomentKind, PageRequest, PageRows,
    StepsBy, ThreadRow, WhenNoted, Work,
};

pub(crate) const WALK: &str = "moments and steps noted";

pub(crate) const MOMENTS: Set<(u64, u8, u64, u64)> = Set::packed("moment/", "moments/");
pub(crate) const STEPS: Map<(u64, u64), StepsBy> = Map::packed("steps-by/", "steps-bys/");
pub(crate) const NOTED: Part<Noted> = part!(noted);

/// The last frame of a conversation whose moments and steps are noted, and its steps up to it.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub(crate) struct Noted {
    through: u64,
    steps: u64,
}

type At = (u64, u64);

const LATEST: At = (u64::MAX, u64::MAX);

/// Whether a frame says that harness could not make a call at all, which is told by itself and not as work
/// that went wrong.
pub(crate) fn was_never_made(body: &Body) -> bool {
    matches!(body, Body::Refused { .. })
}

/// The kinds of moment that something told of a frame with this body makes it.
pub(crate) fn kinds_of(body: &Body, told: &GistTold) -> &'static [MomentKind] {
    match told {
        GistTold::Asked(_) => &[MomentKind::Asked],
        GistTold::Posted { .. } | GistTold::Nodded { .. } => &[MomentKind::Posted],
        GistTold::CameBack {
            links, ended_badly, ..
        } => match (links.is_empty(), ended_badly.0.is_empty()) {
            (true, true) => &[],
            (false, true) => &[MomentKind::Made],
            (true, false) => &[MomentKind::Refused],
            (false, false) => &[MomentKind::Made, MomentKind::Refused],
        },
        GistTold::Refused { .. } if was_never_made(body) => {
            &[MomentKind::Refused, MomentKind::News]
        }
        GistTold::Refused { .. } => &[MomentKind::Refused],
        GistTold::Ended { text: Some(_), .. } => &[MomentKind::Ended],
        GistTold::Noticed { .. } | GistTold::Noted { .. } | GistTold::SummedUp => {
            &[MomentKind::News]
        }
        GistTold::Called { .. } | GistTold::Unsent { .. } | GistTold::Ended { text: None, .. } => {
            &[]
        }
    }
}

fn is_a_step(told: &GistTold) -> bool {
    matches!(told, GistTold::Called { .. } | GistTold::Posted { .. })
}

pub(crate) fn kept(ctx: &ExecCtx, owner: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    ended(ctx, owner.id, frame);
    let noted = NOTED.get(ctx, &owner.id)?.unwrap_or_default();
    let stands = STANDS.get(ctx, &owner.id)?.unwrap_or_default();
    let noted = (frame.seq == noted.through + 1).then_some(noted);
    let stands = (frame.seq == stands.through + 1).then_some(stands);
    let advances = noted.is_some() || stands.is_some();
    if advances {
        note_each(ctx, owner, std::slice::from_ref(frame), noted, stands)?;
    }
    Ok(())
}

pub(crate) fn copied(ctx: &ExecCtx, owner: &ThreadRow, frames: &[Frame]) -> Result<(), Error> {
    for frame in frames {
        ended(ctx, owner.id, frame);
    }
    note_each(
        ctx,
        owner,
        frames,
        Some(Noted::default()),
        Some(WorkThrough::default()),
    )
}

/// A new frame advances both counts. A walk over older frames advances its own, which may be behind
/// the other one, and never replaces the end of a stream with its earlier answer that it started.
pub(crate) fn walked(
    ctx: &ExecCtx,
    owner: &ThreadRow,
    frames: &[Frame],
    noted: Option<Noted>,
    stands: Option<WorkThrough>,
) -> Result<(), Error> {
    for frame in frames {
        let Some(call) = ends(&frame.body) else {
            continue;
        };
        let key = (owner.id, call.to_owned());
        if CALL_ENDS.get(ctx, &key)?.is_none_or(|seq| seq < frame.seq) {
            CALL_ENDS.put(ctx, &key, &frame.seq);
        }
    }
    note_each(ctx, owner, frames, noted, stands)
}

fn note_each(
    ctx: &ExecCtx,
    owner: &ThreadRow,
    frames: &[Frame],
    mut noted: Option<Noted>,
    mut stands: Option<WorkThrough>,
) -> Result<(), Error> {
    let mut toolbox = Toolbox::of_agent(ctx, owner);
    for frame in frames {
        let told = toolbox.told(frame.body.clone())?;
        let kinds: BTreeSet<_> = told
            .iter()
            .flat_map(|one| kinds_of(&frame.body, one))
            .collect();
        for kind in kinds {
            MOMENTS.insert(ctx, &(owner.id, *kind as u8, frame.time, frame.seq));
        }
        noted = noted.map(|at| note(ctx, owner.id, at, frame, &told));
        stands = stands.map(|at| stood::note(ctx, owner.id, &at, frame, &told));
    }
    if let Some(noted) = noted {
        NOTED.put(ctx, &owner.id, &noted);
    }
    if let Some(stands) = stands {
        STANDS.put(ctx, &owner.id, &stands);
    }
    Ok(())
}

/// The call whose end a frame says. One that streams is answered as it starts, and its end is what the
/// notice says of it later.
fn ends(body: &Body) -> Option<&str> {
    match body {
        Body::Harness {
            notice: HarnessNotice::Call { call, said, .. },
        } => (!matches!(said, CallSaid::Notes { .. } | CallSaid::Replaced)).then_some(call),
        body => body.ends(),
    }
}

fn ended(ctx: &ExecCtx, thread: u64, frame: &Frame) {
    if let Some(call) = ends(&frame.body) {
        CALL_ENDS.put(ctx, &(thread, call.to_owned()), &frame.seq);
    }
}

fn note(ctx: &ExecCtx, thread: u64, noted: Noted, frame: &Frame, told: &[GistTold]) -> Noted {
    let taken = told.iter().filter(|told| is_a_step(told)).count() as u64;
    let steps = noted.steps + taken;
    if taken > 0 {
        let by = StepsBy {
            steps,
            frame: frame.seq,
        };
        STEPS.put(ctx, &(thread, frame.time), &by);
    }
    Noted {
        through: frame.seq,
        steps,
    }
}

pub(crate) fn note_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let noted = |row: &ThreadRow| -> Result<Noted, Error> {
        Ok(NOTED.get(ctx, &row.id)?.unwrap_or_default())
    };
    crate::transcript::unnoted_page(
        ctx,
        after,
        limit,
        |row, limit| FRAMES.after(ctx, row.id, noted(row)?.through, limit),
        |row, frames| walked(ctx, row, frames, Some(noted(row)?), None),
    )
}

pub(crate) fn when_noted<T>(
    ctx: &QueryCtx,
    thread: u64,
    answer: impl FnOnce() -> Result<T, Error>,
) -> Result<WhenNoted<T>, Error> {
    match is_every_one_noted(ctx)? || is_noted(ctx, thread)? {
        true => Ok(WhenNoted::Noted(answer()?)),
        false => Ok(WhenNoted::NotYet),
    }
}

fn is_every_one_noted(ctx: &QueryCtx) -> Result<bool, Error> {
    let reached = store::REACHED.get(ctx, &WALK.to_owned())?;
    Ok(matches!(reached, Some(store::MoveReached::End)))
}

fn is_noted(ctx: &QueryCtx, thread: u64) -> Result<bool, Error> {
    let row = THREADS.get(ctx, &thread)?;
    row.map_or(Ok(true), |row| are_noted(ctx, &row))
}

pub(crate) fn are_noted(ctx: &QueryCtx, row: &ThreadRow) -> Result<bool, Error> {
    let noted = NOTED.get(ctx, &row.id)?.unwrap_or_default();
    Ok(noted.through >= row.frames)
}

/// The next frames after this one that ask the conversation something, the oldest first.
pub(crate) fn asked_after(
    ctx: &QueryCtx,
    thread: u64,
    seq: u64,
    limit: u64,
) -> Result<Vec<Frame>, Error> {
    let kind = MomentKind::Asked as u8;
    let time = FRAMES
        .get(ctx, &(thread, seq))?
        .map_or(0, |frame| frame.time);
    let next = MOMENTS.key(&(thread, kind, time, seq + 1));
    let next = Range::new(next, MOMENTS.prefix_of(&(thread, kind)).end);
    let next = MOMENTS.scan(ctx, next.limit(limit))?.into_iter();
    let mut asked = next.filter_map(|(_, _, _, seq)| {
        let at = (thread, seq);
        let read = FRAMES.get(ctx, &at).transpose()?;
        Some(read.map(|frame| (at, frame)))
    });
    let page = crate::transcript::a_page_of(&mut asked)?;
    Ok(page.into_iter().map(|(_, frame)| frame).collect())
}

fn steps_at(ctx: &QueryCtx, thread: u64, time: u64) -> Result<StepsBy, Error> {
    let start = STEPS.prefix_of(&thread).start;
    let past = STEPS.key(&(thread, time.saturating_add(1)));
    let newest = Range::new(start, Some(past)).reverse().limit(1);
    let row = STEPS.scan(ctx, newest)?.pop();
    Ok(row.map_or_else(StepsBy::default, |(_, by)| by))
}

pub(crate) fn before_time(ctx: &QueryCtx, thread: u64, time: u64) -> Result<u64, Error> {
    match time.checked_sub(1) {
        None => Ok(0),
        Some(earlier) => steps_at(ctx, thread, earlier).map(|by| by.steps),
    }
}

pub(crate) fn before(
    ctx: &QueryCtx,
    row: &ThreadRow,
    seq: u64,
    post: Option<&str>,
) -> Result<Option<u64>, Error> {
    let Some(frame) = FRAMES.get(ctx, &(row.id, seq))? else {
        return Ok(None);
    };
    let by = steps_at(ctx, row.id, frame.time)?;
    let mut steps = by.steps;
    let mut toolbox = Toolbox::of_agent(ctx, row);
    let mut back = FRAMES.back_from(row.id, by.frame);
    for _ in seq..by.frame {
        let Some(later) = back.next(ctx)? else {
            return Ok(None);
        };
        if let crate::Body::Turn { .. } = &later.body {
            let told = toolbox.told(later.body)?;
            steps = steps.saturating_sub(told.iter().filter(|item| is_a_step(item)).count() as u64);
        }
    }
    let told = match frame.body {
        body @ crate::Body::Turn { .. } => toolbox.told(body)?,
        _ => Vec::new(),
    };
    for item in told.iter().rev().filter(|item| is_a_step(item)) {
        steps = steps.saturating_sub(1);
        let found =
            matches!(item, GistTold::Posted { message, .. } if post == Some(message.as_str()));
        if found {
            return Ok(Some(steps));
        }
    }
    Ok(post.is_none().then_some(steps))
}

pub(crate) fn total(ctx: &QueryCtx, thread: u64) -> Result<u64, Error> {
    Ok(NOTED.get(ctx, &thread)?.unwrap_or_default().steps)
}

pub(crate) fn steps_at_each(
    ctx: &QueryCtx,
    thread: u64,
    times: &[u64],
) -> Result<Vec<Open<StepsBy>>, Error> {
    let each = times.iter().map(|time| steps_at(ctx, thread, *time));
    each.map(|by| by.map(|by| Open::of(&by))).collect()
}

fn newest(
    ctx: &QueryCtx,
    thread: u64,
    kinds: &BTreeSet<MomentKind>,
    past: At,
    limit: u64,
) -> Result<Vec<At>, Error> {
    let mut found: BTreeSet<At> = BTreeSet::new();
    for kind in kinds {
        let kind = *kind as u8;
        let start = MOMENTS.prefix_of(&(thread, kind)).start;
        let end = MOMENTS.key(&(thread, kind, past.0, past.1));
        let rows = Range::new(start, Some(end)).reverse().limit(limit);
        let rows = MOMENTS.scan(ctx, rows)?.into_iter();
        found.extend(rows.map(|(_, _, time, seq)| (time, seq)));
    }
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    Ok(found.into_iter().rev().take(limit).collect())
}

/// Resume the scan after the last frame examined, but count work up to the last moment actually
/// told. A page may end on a refused post, or consist entirely of refused posts. The original
/// cursor, a time and frame alone, names both when they coincide.
fn cursor(past: At, boundary: Option<u64>) -> Vec<u8> {
    match boundary == Some(past.1) {
        true => abi::encode(&past),
        false => abi::encode(&(past, boundary)),
    }
}

fn resume(bytes: &[u8]) -> Result<(At, Option<u64>), Error> {
    if let Ok(at) = abi::decode::<At>(bytes) {
        return Ok((at, Some(at.1)));
    }
    abi::decode(bytes).map_err(|_| invalid("a page cursor of Moments names a time and a frame"))
}

/// The moments of a conversation, once each kind asked for is noted. The older ones of a conversation
/// kept before harness noted what it did between them are told without that until it is.
pub(crate) fn moments(
    ctx: &QueryCtx,
    sight: &Sight,
    thread: u64,
    kinds: &[MomentKind],
    page: &PageRequest,
) -> Result<WhenNoted<PageRows<Open<Moment>>>, Error> {
    let wants_news = kinds.is_empty() || kinds.contains(&MomentKind::News);
    let now = stood::now(ctx, thread)?;
    if wants_news && now.is_none() {
        return Ok(WhenNoted::NotYet);
    }
    when_noted(ctx, thread, || told(ctx, sight, thread, kinds, page, now))
}

fn told(
    ctx: &QueryCtx,
    sight: &Sight,
    thread: u64,
    kinds: &[MomentKind],
    page: &PageRequest,
    now: Option<Work>,
) -> Result<PageRows<Open<Moment>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&(thread, kinds)))?;
    let (past, mut boundary) = match listing.after() {
        None => (LATEST, None),
        Some(bytes) => resume(bytes)?,
    };
    let kinds: BTreeSet<MomentKind> = match kinds {
        [] => MomentKind::EVERY.into(),
        kinds => kinds.iter().copied().collect(),
    };
    let ahead = listing.limit().saturating_add(1);
    let mut found = newest(ctx, thread, &kinds, past, ahead)?;
    let is_more = found.len() as u64 == ahead;
    if is_more {
        found.pop();
    }
    let stood = |seq: u64| STOOD.get(ctx, &(thread, seq));
    let mut until = match (now, boundary) {
        (Some(_), Some(newer)) => stood(newer)?.map(|stood| stood.work),
        (now, _) => now,
    };
    let sees_all = sight.of_conversation(thread).sees_whatever_it_did()?;
    let past = found.last().copied().filter(|_| is_more);
    let mut toolbox = Toolbox::of(ctx, sight, thread)?;
    let mut moments = Vec::new();
    for (time, seq) in found {
        let Some(frame) = FRAMES.get(ctx, &(thread, seq))? else {
            continue;
        };
        let frame = toolbox.seen(frame)?;
        let is_asked_for = |told: &GistTold| {
            let is = kinds_of(&frame.body, told);
            is.iter().any(|kind| kinds.contains(kind))
        };
        let mut told = toolbox.told_to_date(frame.clone())?;
        told.retain(is_asked_for);
        if told.is_empty() {
            continue;
        }
        let tells_what_went_wrong = told.iter().any(|told| match told {
            GistTold::Refused { .. } => true,
            GistTold::CameBack { ended_badly, .. } => !ended_badly.0.is_empty(),
            _ => false,
        });
        let refused = match tells_what_went_wrong {
            true => toolbox.went_wrong(&frame.body, &told)?,
            false => Vec::new(),
        };
        let stood = stood(seq)?;
        let work = until.zip(stood.as_ref()).map(|(until, stood)| {
            let work = stood::between(&stood.work, &until);
            let failed = if sees_all { work.failed } else { 0 };
            Work { failed, ..work }
        });
        moments.push(Open::of(&Moment {
            seq,
            time,
            told: told.iter().map(Open::of).collect(),
            refused,
            work: Later(work.as_ref().map(Open::of)),
            came_at_work: Later(stood.as_ref().is_some_and(|stood| stood.was_at_work)),
        }));
        until = until.and(stood).map(|stood| stood.work);
        boundary = Some(seq);
    }
    let next = past.map(|at| cursor(at, boundary));
    Ok(listing.page(moments, next).into())
}
