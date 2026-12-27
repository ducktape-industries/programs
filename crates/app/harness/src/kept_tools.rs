//! The tools a conversation keeps from its first call after each summary: a changed tool file or a new
//! harness rewrites none of its cached context, and reaches it as the tools that changed, beside an
//! input it hears. A change told before that first call is in the list it sent, so it goes no more.
use ::program::{Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::Map;

use crate::payloads::Payloads;
use crate::{Body, Frame, HarnessNotice, ThreadRow, ToolOffer};

/// Which summary the kept tools follow, and the newest frame when they were first sent.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptTools {
    pub summary: Option<u64>,
    pub since: u64,
}

pub(crate) const KEPT: Map<u64, KeptTools> = Map::new("kept-tools/");
pub(crate) const SENT: Payloads<u64, Vec<ToolOffer>> =
    Payloads::new("tools-sent-blob/", "tools-sent/");
pub(crate) const TOLD: Payloads<u64, Vec<ToolOffer>> =
    Payloads::new("tools-told-blob/", "tools-told/");

enum Next {
    Begins,
    Stands,
    Changed {
        fresh: Vec<ToolOffer>,
        change: Change,
    },
}

struct Change {
    defined: Vec<ToolOffer>,
    withdrawn: Vec<String>,
}

pub(crate) struct Planned {
    pub sent: Vec<ToolOffer>,
    kept: KeptTools,
    next: Next,
}

impl Planned {
    pub(crate) fn since(&self) -> u64 {
        self.kept.since
    }
}

// the frames less the changes the tools first sent at `since` hold already
pub(crate) fn still_told(frames: Vec<Frame>, since: u64) -> Vec<Frame> {
    let sent_since = |frame: &Frame| !changes_tools(&frame.body) || frame.seq > since;
    frames.into_iter().filter(sent_since).collect()
}

fn kept(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<KeptTools>, Error> {
    let stored = KEPT.get(ctx, &thread.id)?;
    Ok(stored.filter(|kept| kept.summary == thread.summary))
}

// the newest frame when the tools kept since the last summary were first sent; none before they are
pub(crate) fn since(ctx: &QueryCtx, thread: &ThreadRow) -> Result<Option<u64>, Error> {
    Ok(kept(ctx, thread)?.map(|kept| kept.since))
}

pub(crate) fn planned(
    ctx: &QueryCtx,
    thread: &ThreadRow,
    fresh: Vec<ToolOffer>,
) -> Result<Planned, Error> {
    let (Some(kept), Some(sent)) = (kept(ctx, thread)?, SENT.get(ctx, &thread.id)?) else {
        let kept = KeptTools {
            summary: thread.summary,
            since: thread.frames,
        };
        return Ok(Planned {
            sent: fresh,
            kept,
            next: Next::Begins,
        });
    };
    let told = TOLD.get(ctx, &thread.id)?;
    let next = match changes(told.as_ref().unwrap_or(&sent), &fresh) {
        Some(change) => Next::Changed { fresh, change },
        None => Next::Stands,
    };
    Ok(Planned { sent, kept, next })
}

// whether the conversation now has every tool planned: a change waits for an input it stands beside
pub(crate) fn delivered(
    ctx: &ExecCtx,
    thread: &mut ThreadRow,
    planned: &Planned,
) -> Result<bool, Error> {
    match &planned.next {
        Next::Stands => {}
        Next::Begins => {
            KEPT.put(ctx, &thread.id, &planned.kept);
            TOLD.remove(ctx, &thread.id);
            SENT.put(ctx, &thread.id, &planned.sent)?;
        }
        Next::Changed { fresh, change } => {
            if !crate::turns::ends_with_an_input(ctx, thread)? {
                return Ok(false);
            }
            let notice = HarnessNotice::ToolsChanged {
                defined: change.defined.clone(),
                withdrawn: change.withdrawn.clone(),
            };
            crate::turns::append(ctx, thread, Body::Harness { notice })?;
            TOLD.put(ctx, &thread.id, fresh)?;
        }
    }
    Ok(true)
}

pub(crate) fn let_go(ctx: &ExecCtx, thread: u64) {
    KEPT.remove(ctx, &thread);
    SENT.remove(ctx, &thread);
    TOLD.remove(ctx, &thread);
}

pub(crate) fn changes_tools(body: &Body) -> bool {
    matches!(
        body,
        Body::Harness {
            notice: HarnessNotice::ToolsChanged { .. }
        }
    )
}

fn changes(told: &[ToolOffer], fresh: &[ToolOffer]) -> Option<Change> {
    let defined: Vec<ToolOffer> = fresh
        .iter()
        .filter(|tool| !told.contains(tool))
        .cloned()
        .collect();
    let withdrawn: Vec<String> = told
        .iter()
        .filter(|tool| fresh.iter().all(|now| now.name != tool.name))
        .map(|tool| tool.name.clone())
        .collect();
    let changed = !defined.is_empty() || !withdrawn.is_empty();
    changed.then_some(Change { defined, withdrawn })
}
