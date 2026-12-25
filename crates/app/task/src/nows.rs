//! What was said of a task in its NOW, newest first: each such step's number is kept as the step is
//! written, so its story is read without the steps between, whose text stays its one copy.
use ::program::{Error, ExecCtx, QueryCtx, corrupt};
use abi::open::Open;
use store::said::{Line, Said};

use crate::state::{NOWS, STEPS};
use crate::{PageRequest, Step, TaskId, What};

const STEPS_A_PAGE: u64 = 400;

fn newest_first(seq: u32) -> u32 {
    u32::MAX - seq
}

pub(crate) fn keep(ctx: &ExecCtx, step: &Step) {
    let says_something = matches!(&step.what, What::Now(now) if !now.is_empty());
    if says_something {
        NOWS.insert(ctx, &(step.task, newest_first(step.seq)));
    }
}

pub(crate) fn keep_a_page(ctx: &ExecCtx, after: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, Error> {
    let walked = STEPS.range(ctx, &PageRequest::resume(after, STEPS_A_PAGE))?;
    for (_, step) in &walked.items {
        keep(ctx, step);
    }
    Ok(walked.next)
}

pub(crate) fn said(ctx: &QueryCtx, task: TaskId, page: &PageRequest) -> Result<Said, Error> {
    NOWS.range_of(ctx, &task, page)?
        .try_map(|(task, newest)| Ok(Open::from(line(ctx, (task, newest_first(newest)))?)))
}

fn line(ctx: &QueryCtx, at: (TaskId, u32)) -> Result<Line, Error> {
    match STEPS.get(ctx, &at)? {
        Some(Step {
            seq,
            at,
            what: What::Now(text),
            ..
        }) => Ok(Line {
            seq: seq.into(),
            by: at.by,
            time: at.time,
            text,
        }),
        _ => Err(corrupt(
            STEPS.prefix(),
            &STEPS.key(&at),
            "is listed as a NOW and holds none",
        )),
    }
}
