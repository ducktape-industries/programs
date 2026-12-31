//! What a conversation had done by each frame a person follows it by, noted as each frame is kept. A row
//! holds the sums from its first frame on, so what it did between two moments is the difference of two
//! rows, however many frames lie between and whichever kinds of moment are asked for.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::moments::{kinds_of, walked, was_never_made};
use crate::state::{FRAMES, THREADS};
use crate::{Body, Frame, GistTold, HarnessNotice, Said, ThreadRow, ToolKind, Work};

pub(crate) const WALK: &str = "work by each moment noted";

/// How a conversation stood at each frame of it that `Moments` tells, by the conversation and the frame.
pub(crate) const STOOD: Map<(u64, u64), Stood> = Map::packed("stood-at/", "stood-ats/");
pub(crate) const STANDS: Map<u64, WorkThrough> = Map::new("stands-at/");

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct Stood {
    /// Whether it was in the middle of a turn as the frame came.
    pub was_at_work: bool,
    /// All it had done until the frame says what makes it a moment.
    pub work: Work,
}

/// How a conversation stands after the last of its frames that is noted.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub(crate) struct WorkThrough {
    pub through: u64,
    is_at_work: bool,
    pub work: Work,
}

/// What was done from one of these sums to a later one.
pub(crate) fn between(from: &Work, to: &Work) -> Work {
    let work = Work {
        runs: to.runs.saturating_sub(from.runs),
        writes: to.writes.saturating_sub(from.writes),
        looks: to.looks.saturating_sub(from.looks),
        others: to.others.saturating_sub(from.others),
        thoughts: to.thoughts.saturating_sub(from.thoughts),
        refused: to.refused.saturating_sub(from.refused),
        failed: to.failed.saturating_sub(from.failed),
        guided: to.guided.saturating_sub(from.guided),
        until: 0,
    };
    let took_no_time = work.is_none() || to.until <= from.until;
    match took_no_time {
        true => work,
        false => Work {
            until: to.until,
            ..work
        },
    }
}

pub(crate) fn note(
    ctx: &ExecCtx,
    thread: u64,
    stands: &WorkThrough,
    frame: &Frame,
    told: &[GistTold],
) -> WorkThrough {
    let mut work = stands.work;
    count_said(&mut work, frame, told);
    let mut until_told = None;
    for (at, one) in told.iter().enumerate() {
        let kinds = kinds_of(&frame.body, one);
        let is_a_nod = matches!(told.get(at + 1), Some(GistTold::Nodded { .. }));
        let is_told_here = !kinds.is_empty() || is_a_nod;
        if is_told_here {
            until_told.get_or_insert(work);
        }
        let is_told_alone = is_a_nod || was_never_made(&frame.body);
        if !is_told_alone {
            count(&mut work, one, told);
        }
    }
    if let Some(work) = until_told {
        let stood = Stood {
            was_at_work: stands.is_at_work,
            work,
        };
        STOOD.put(ctx, &(thread, frame.seq), &stood);
    }
    let is_at_work = match &frame.body {
        Body::Turn { .. } => !matches!(told.last(), Some(GistTold::Ended { .. })),
        Body::Heard { .. } | Body::Post { .. } => true,
        _ => stands.is_at_work,
    };
    WorkThrough {
        through: frame.seq,
        is_at_work,
        work,
    }
}

/// What a frame says of its conversation's work beside what is told of it: that it was at it then, what it
/// thought in words, with what it wrote beside its calls, which nobody was sent either, and that its rules
/// were told to it.
fn count_said(work: &mut Work, frame: &Frame, told: &[GistTold]) {
    let is_of_a_call = frame.body.ends().is_some();
    match &frame.body {
        Body::Turn { said, .. } => {
            work.until = frame.time;
            let says = |text: &String| !text.trim().is_empty();
            let in_words = |said: &&Said| matches!(said, Said::Thinking { text, .. } if says(text));
            work.thoughts += said.iter().filter(in_words).count() as u64;
            let wrote = |said: &Said| matches!(said, Said::Text(text) | Said::Cited { text, .. } if says(text));
            let ends_on_it = matches!(told.last(), Some(GistTold::Ended { text: Some(_), .. }));
            let wrote_beside_its_calls = said.iter().any(wrote) && !ends_on_it;
            work.thoughts += u64::from(wrote_beside_its_calls);
        }
        Body::Harness {
            notice: HarnessNotice::Call { .. },
        } => work.until = frame.time,
        Body::Harness { notice } => work.guided += u64::from(notice.guides()),
        _ if is_of_a_call => work.until = frame.time,
        _ => {}
    }
}

fn count(work: &mut Work, told: &GistTold, all: &[GistTold]) {
    match told {
        GistTold::Called { kind, .. } => {
            let of_its_kind = match kind {
                Some(ToolKind::Runs) => &mut work.runs,
                Some(ToolKind::Writes) => &mut work.writes,
                Some(ToolKind::Looks) => &mut work.looks,
                Some(ToolKind::Other(_)) | None => &mut work.others,
            };
            *of_its_kind += 1;
        }
        GistTold::Refused { parts, .. } => work.refused += parts.len().max(1) as u64,
        GistTold::CameBack { ended_badly, .. } if !ended_badly.0.is_empty() => {
            let refused = all.iter().find_map(|one| match one {
                GistTold::Refused { parts, .. } => Some(parts),
                _ => None,
            });
            let also_refused = |(nth, _): &&(u32, String)| {
                refused.is_some_and(|parts| parts.binary_search(nth).is_ok())
            };
            let bad = &ended_badly.0;
            work.failed += (bad.len() - bad.iter().filter(also_refused).count()) as u64;
        }
        _ => {}
    }
}

pub(crate) fn note_page(
    ctx: &ExecCtx,
    after: Option<Vec<u8>>,
    limit: u64,
) -> Result<Option<Vec<u8>>, Error> {
    let stands = |row: &ThreadRow| -> Result<WorkThrough, Error> {
        Ok(STANDS.get(ctx, &row.id)?.unwrap_or_default())
    };
    crate::transcript::unnoted_page(
        ctx,
        after,
        limit,
        |row, limit| FRAMES.after(ctx, row.id, stands(row)?.through, limit),
        |row, frames| walked(ctx, row, frames, None, Some(stands(row)?)),
    )
}

/// The sums of a conversation as they stand now, none while some of its frames are not noted yet.
pub(crate) fn now(ctx: &QueryCtx, thread: u64) -> Result<Option<Work>, Error> {
    let stands = STANDS.get(ctx, &thread)?.unwrap_or_default();
    let frames = THREADS.get(ctx, &thread)?.map_or(0, |row| row.frames);
    let is_noted = stands.through >= frames;
    Ok(is_noted.then_some(stands.work))
}
