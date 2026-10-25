//! The public chat post forming in a turn, retained until its call finishes.
use ::program::{Ctx, QueryCtx};

use crate::state::{CALLS, DRAFTING, Drafted, THREADS};
use crate::{Asking, CallState, Forming, Partial, Place, Said, ThreadRow};

pub(crate) const WRITING: &str = "writing an answer";

fn row(ctx: &QueryCtx, id: u64) -> Option<ThreadRow> {
    THREADS.get(ctx, &id).ok().flatten()
}

fn held(ctx: &QueryCtx, id: u64) -> Option<Drafted> {
    DRAFTING.get(ctx, &id).ok().flatten()
}

pub(crate) fn posting(partial: &Partial) -> Option<(Place, String, String)> {
    let Forming::Kept { .. } = partial.forming else {
        return None;
    };
    let Some(Said::ToolUse { id, name, input }) = partial.said.last() else {
        return None;
    };
    let (channel, reply_to, text) = crate::tools::posting(name, input)?;
    let place = match reply_to {
        Some(root) => Place::Thread { channel, root },
        None => Place::Channel { channel },
    };
    Some((place, text, id.clone()))
}

pub(crate) async fn asking(ctx: &Ctx, id: u64) {
    through(ctx, id).await;
}

pub(crate) async fn ran(ctx: &Ctx, id: u64, call: &str) {
    if held(ctx, id).is_some_and(|held| held.call == call) {
        through(ctx, id).await;
    }
}

pub(crate) async fn wrote(ctx: &Ctx, id: u64, _before: &Partial, after: &Partial, restarted: bool) {
    let Some((place, _, call)) = posting(after) else {
        if restarted {
            take_down(ctx, id).await;
        }
        return;
    };
    DRAFTING.put(
        ctx,
        &id,
        &Drafted {
            place: place.clone(),
            doing: WRITING.to_owned(),
            call,
        },
    );
    crate::public_activity::posting(ctx, id, &place);
}

pub(crate) async fn settled(ctx: &Ctx, id: u64) {
    let Some(row) = row(ctx, id) else {
        return;
    };
    if row.closed {
        take_down(ctx, id).await;
    } else if row.asking == Asking::Idle {
        through(ctx, id).await;
    }
}

async fn through(ctx: &Ctx, id: u64) {
    let Some(held) = held(ctx, id) else {
        return;
    };
    let key = (id, held.call);
    let state = CALLS.get(ctx, &key).ok().flatten().map(|row| row.state);
    match state {
        Some(CallState::Relaying | CallState::Writing | CallState::Showing) => {}
        Some(CallState::Done { failed: false, .. }) => DRAFTING.remove(ctx, &id),
        Some(CallState::Done { failed: true, .. } | CallState::Voided { .. }) | None => {
            take_down(ctx, id).await;
        }
    }
}

async fn take_down(ctx: &Ctx, id: u64) {
    DRAFTING.remove(ctx, &id);
}
