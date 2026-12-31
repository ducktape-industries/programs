//! The frames of a conversation a person follows it by, and how many steps it had taken by each time,
//! noted as each frame is kept. What a moment says stays in its frame, told as `Gists` tells it.
use std::collections::BTreeSet;

use ::program::{Error, ExecCtx, QueryCtx, Range, invalid};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Set};

use crate::gists::Toolbox;
use crate::sight::Sight;
use crate::state::{CALL_ENDS, FRAMES, THREADS};
use crate::threads::{Part, part};
use crate::{
    Frame, GistTold, Moment, MomentKind, PageRequest, PageRows, StepsBy, ThreadRow, WhenNoted,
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

fn kind_of(told: &GistTold) -> Option<MomentKind> {
    match told {
        GistTold::Asked(_) => Some(MomentKind::Asked),
        GistTold::Posted { .. } => Some(MomentKind::Posted),
        GistTold::CameBack { links, .. } => (!links.is_empty()).then_some(MomentKind::Made),
        GistTold::Refused { .. } => Some(MomentKind::Refused),
        GistTold::Ended { text } => text.is_some().then_some(MomentKind::Ended),
        GistTold::Called { .. } => None,
    }
}

fn is_a_step(told: &GistTold) -> bool {
    matches!(told, GistTold::Called { .. } | GistTold::Posted { .. })
}

pub(crate) fn kept(ctx: &ExecCtx, owner: &ThreadRow, frame: &Frame) -> Result<(), Error> {
    let noted = NOTED.get(ctx, &owner.id)?.unwrap_or_default();
    match frame.seq == noted.through + 1 {
        true => note_each(ctx, owner, noted, [frame]),
        false => ended(ctx, owner.id, frame),
    }
    Ok(())
}

pub(crate) fn copied(ctx: &ExecCtx, owner: &ThreadRow, frames: &[Frame]) {
    note_each(ctx, owner, Noted::default(), frames);
}

fn note_each<'a>(
    ctx: &ExecCtx,
    owner: &ThreadRow,
    noted: Noted,
    frames: impl IntoIterator<Item = &'a Frame>,
) {
    let mut toolbox = Toolbox::of_agent(ctx, owner);
    let noted = frames.into_iter().fold(noted, |noted, frame| {
        ended(ctx, owner.id, frame);
        note(ctx, &mut toolbox, noted, frame)
    });
    NOTED.put(ctx, &owner.id, &noted);
}

fn ended(ctx: &ExecCtx, thread: u64, frame: &Frame) {
    if let Some(call) = frame.body.ends() {
        CALL_ENDS.put(ctx, &(thread, call.to_owned()), &frame.seq);
    }
}

fn note(ctx: &ExecCtx, toolbox: &mut Toolbox, noted: Noted, frame: &Frame) -> Noted {
    let thread = toolbox.thread;
    let told = toolbox.told(frame.body.clone());
    for kind in told.iter().filter_map(kind_of) {
        MOMENTS.insert(ctx, &(thread, kind as u8, frame.time, frame.seq));
    }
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
        |row, frames| {
            note_each(ctx, row, noted(row)?, frames);
            Ok(())
        },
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
            let told = toolbox.told(later.body);
            steps = steps.saturating_sub(told.iter().filter(|item| is_a_step(item)).count() as u64);
        }
    }
    let told = match frame.body {
        body @ crate::Body::Turn { .. } => toolbox.told(body),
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

pub(crate) fn moments(
    ctx: &QueryCtx,
    sight: &Sight,
    thread: u64,
    kinds: &[MomentKind],
    page: &PageRequest,
) -> Result<PageRows<Open<Moment>>, Error> {
    let listing = page.listing(ctx, PageRequest::scope_of(&(thread, kinds)))?;
    let resumed: Option<At> = (listing.after().map(abi::decode).transpose())
        .map_err(|_| invalid("a page cursor of Moments names a time and a frame"))?;
    let kinds: BTreeSet<MomentKind> = match kinds {
        [] => MomentKind::EVERY.into(),
        kinds => kinds.iter().copied().collect(),
    };
    let ahead = listing.limit().saturating_add(1);
    let mut found = newest(ctx, thread, &kinds, resumed.unwrap_or(LATEST), ahead)?;
    let is_more = found.len() as u64 == ahead;
    if is_more {
        found.pop();
    }
    let next = found.last().filter(|_| is_more).map(abi::encode);
    let mut toolbox = Toolbox::of(ctx, sight, thread)?;
    let mut moments = Vec::new();
    for (time, seq) in found {
        let Some(frame) = FRAMES.get(ctx, &(thread, seq))? else {
            continue;
        };
        let frame = toolbox.seen(frame)?;
        let refused = match kinds.contains(&MomentKind::Refused) {
            true => toolbox.refused(&frame.body)?,
            false => Vec::new(),
        };
        let mut told = toolbox.told_to_date(frame)?;
        told.retain(|told| kind_of(told).is_some_and(|kind| kinds.contains(&kind)));
        if told.is_empty() {
            continue;
        }
        moments.push(Open::of(&Moment {
            seq,
            time,
            told: told.iter().map(Open::of).collect(),
            refused,
        }));
    }
    Ok(listing.page(moments, next).into())
}
