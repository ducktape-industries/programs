//! Ordered model events persist at forming-block growth and tool-action boundaries.
use ::program::{Ctx, Error, unauthorized, wrong_state};
use std::future::{Future, poll_fn};
use std::task::Poll;

use crate::calls::{Settled, dispatch, void_reply};
use crate::state::{PASSES, THREADS};
use crate::{Asking, Event, Flow, Forming, Partial, Said, wire};

pub(crate) async fn streamed(ctx: &Ctx, thread: u64, event: Event) -> Result<(), Error> {
    batch(ctx, thread, vec![event]).await
}

pub(crate) async fn batch(ctx: &Ctx, thread: u64, events: Vec<Event>) -> Result<(), Error> {
    let model = crate::model_program::of_conversation(ctx, thread)?;
    let from_model = match &model {
        Some(model) => ctx.sent_by_program(model)?,
        None => false,
    };
    if !from_model {
        let model = model
            .as_deref()
            .unwrap_or("the program that fills the role model");
        return Err(unauthorized(format!(
            "only {model}, which this conversation asks its model by, streams its reply"
        )));
    }
    let mut remaining = events.as_slice();
    let mut pending = Vec::new();
    let mut takes_another_step = false;
    while !remaining.is_empty() {
        let Some(segment) = segment(ctx, thread, remaining)? else {
            remaining = &remaining[1..];
            continue;
        };
        remaining = &remaining[segment.used..];
        takes_another_step |= segment.takes_another_step();
        let mut action = Box::pin(settle(ctx, thread, segment));
        match poll_fn(|context| Poll::Ready(action.as_mut().poll(context))).await {
            Poll::Ready(result) => result?,
            Poll::Pending => pending.push(action),
        }
    }
    if takes_another_step {
        crate::turn_pages::keep_up(ctx, thread)?;
    }
    while !pending.is_empty() {
        let completed = poll_fn(|context| {
            let mut completed = Vec::new();
            for (index, action) in pending.iter_mut().enumerate() {
                if let Poll::Ready(result) = action.as_mut().poll(context) {
                    completed.push((index, result));
                }
            }
            if completed.is_empty() {
                Poll::Pending
            } else {
                Poll::Ready(completed)
            }
        })
        .await;
        for (index, result) in completed.into_iter().rev() {
            drop(pending.remove(index));
            result?;
        }
    }
    Ok(())
}

struct Segment {
    used: usize,
    before: Partial,
    after: Partial,
    step: Step,
}

impl Segment {
    fn takes_another_step(&self) -> bool {
        let more = self.after.said.iter().skip(self.before.said.len());
        more.into_iter().any(crate::turn_pages::opens_a_step)
    }
}

fn segment(ctx: &Ctx, thread: u64, events: &[Event]) -> Result<Option<Segment>, Error> {
    let event = &events[0];
    let row = THREADS.get(ctx, &thread)?;
    let compacting = row.is_some_and(|row| matches!(row.asking, Asking::Compacting { .. }));
    if compacting {
        crate::summaries::streamed(ctx, thread, event)?;
        return Ok(None);
    }
    let asked = THREADS
        .get(ctx, &thread)?
        .is_some_and(|row| matches!(row.asking, Asking::Asked { .. }));
    let read = match asked {
        true => crate::replies::folded(ctx, thread, events)?,
        false => None,
    };
    let Some((partial, folded, used)) = read else {
        return Err(wrong_state(format!(
            "thread {thread} is waiting on no model reply"
        )));
    };
    let restarted = matches!(arrival(partial.next_seq, event.seq), Arrival::Restart);
    let event = &events[used - 1];
    if partial.stop.is_none()
        && folded.stop.is_some()
        && let Some(tokens) = wire::last_pass(&event.data)
    {
        PASSES.put(ctx, &thread, &tokens);
    }
    let stopped_now = partial.stop.is_none() && folded.stop.is_some();
    if stopped_now {
        crate::refusals::stopped(ctx, thread, &event.data);
    }
    crate::replies::keep(ctx, thread, event.seq, &partial, &folded, restarted)?;
    crate::whole_turns::answered(ctx, thread, &events[..used])?;
    crate::whole_turns::fills(ctx, thread, &events[..used]);
    let stepped = match step(&partial, &folded, restarted) {
        Step::Formed { index } => Step::Formed {
            index: crate::turn_pages::before(ctx, thread)?.blocks + index,
        },
        stepped => stepped,
    };
    Ok(Some(Segment {
        used,
        before: partial,
        after: folded,
        step: stepped,
    }))
}

async fn settle(ctx: &Ctx, thread: u64, segment: Segment) -> Result<(), Error> {
    let Segment {
        before: partial,
        after: folded,
        step: stepped,
        ..
    } = segment;
    let called = matches!(stepped, Step::Formed { .. });
    let settled = match stepped {
        Step::Nothing => Settled::default(),
        Step::Restarted => void_reply(ctx, thread, "the model's reply started over").await?,
        Step::Formed { index } => dispatch(ctx, thread, index).await?,
    };
    let ended = !crate::resume::streamed(&partial) && crate::resume::streamed(&folded);
    if settled.carry_on || ended {
        crate::own_runs::go_on(ctx, thread).await;
    } else if called {
        crate::resting::rest(ctx, thread).await?;
    }
    Ok(())
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Nothing,
    Restarted,
    Formed { index: u64 },
}

fn forms_a_call(partial: &Partial) -> bool {
    let is_open = matches!(partial.forming, Forming::Kept { .. });
    is_open && last_call(partial).is_some()
}

fn last_call(partial: &Partial) -> Option<u64> {
    let Some(Said::ToolUse { .. }) = partial.said.last() else {
        return None;
    };
    u64::try_from(partial.said.len()).ok()?.checked_sub(1)
}

pub(crate) fn step(before: &Partial, after: &Partial, restarted: bool) -> Step {
    if restarted {
        return Step::Restarted;
    }
    let goes_on = after.flow == Flow::Open;
    let is_over = forms_a_call(before) && !forms_a_call(after);
    let same_block = after.said.len() == before.said.len();
    let formed = last_call(after).filter(|_| goes_on && is_over && same_block);
    match formed {
        Some(index) => Step::Formed { index },
        None => Step::Nothing,
    }
}

enum Arrival {
    Repeat,
    Restart,
    Next,
    Gap,
}

fn arrival(next: u64, seq: u64) -> Arrival {
    let restarted = seq == 0 && next > 0;
    if restarted {
        return Arrival::Restart;
    }
    match seq.cmp(&next) {
        std::cmp::Ordering::Less => Arrival::Repeat,
        std::cmp::Ordering::Equal => Arrival::Next,
        std::cmp::Ordering::Greater => Arrival::Gap,
    }
}

pub(crate) fn fold(mut partial: Partial, event: &Event) -> Partial {
    match arrival(partial.next_seq, event.seq) {
        Arrival::Repeat => partial,
        Arrival::Restart => {
            let mut restarted = Partial::new(partial.wire);
            grow(&mut restarted, event);
            restarted
        }
        Arrival::Next => {
            grow(&mut partial, event);
            partial
        }
        Arrival::Gap => {
            gapped(&mut partial, event.seq);
            partial
        }
    }
}

fn gapped(partial: &mut Partial, seq: u64) {
    let reason = format!(
        "event {seq} arrived where event {} was due",
        partial.next_seq
    );
    match partial.flow {
        Flow::Open => partial.flow = Flow::Broken { reason },
        Flow::Ended
        | Flow::Overflowed
        | Flow::Broken { .. }
        | Flow::Failed { .. }
        | Flow::Pictures { .. } => {}
    }
}

fn grow(partial: &mut Partial, event: &Event) {
    partial.next_seq = event.seq + 1;
    match partial.flow {
        Flow::Open => wire::fold(partial, &event.data),
        Flow::Ended
        | Flow::Overflowed
        | Flow::Broken { .. }
        | Flow::Failed { .. }
        | Flow::Pictures { .. } => {}
    }
}

#[cfg(test)]
mod tests;
