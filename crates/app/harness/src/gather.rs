//! A gather owns child results until every accepted call has an outcome. That of a call that streams is
//! its stream's end, or that it started where it was asked not to be waited for (`detach`).
use ::program::{BlobId, Ctx, Error, ExecCtx, QueryCtx};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Map, Shrunk};

use crate::calls::{self, Placed, Settled};
use crate::state::{CALL_POSITIONS, CALLS, LIVE, THREADS};
use crate::{Body, CallState};

const GROUPS: Map<(u64, String), Group> = Map::new("gathered/");
const CUT_GROUPS: Map<(u64, String), Shrunk<GroupHead>> = Map::new("gather/");
const PARENTS: Map<(u64, String), (String, u64)> = Map::new("gather-parent/");
pub(crate) const GROUPS_TABLE: ::program::schema::Table = GROUPS.table();
pub(crate) const PARENTS_TABLE: ::program::schema::Table = PARENTS.table();
pub(crate) const CUT_GROUPS_TABLE: ::program::schema::Table = CUT_GROUPS.table();

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
struct ChildOutcome {
    text: String,
    read: Option<(BlobId, u64)>,
    failed: bool,
}

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
struct Child {
    call: String,
    tool: String,
    outcome: Option<ChildOutcome>,
}

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
struct Group {
    index: u64,
    children: Vec<Child>,
    delivered: bool,
    undoing: bool,
}

#[derive(BorshDeserialize, BorshSerialize, BorshSchema)]
struct GroupHead {
    index: u64,
}

pub(crate) fn origin(ctx: &QueryCtx, id: u64, call: &str) -> Result<String, Error> {
    let mut origin = call.to_owned();
    while let Some((parent, _)) = PARENTS.get(ctx, &(id, origin.clone()))? {
        origin = parent;
    }
    Ok(origin)
}

pub(crate) fn cancelled(ctx: &ExecCtx, id: u64, call: &str) -> Result<bool, Error> {
    let mut child = call.to_owned();
    while let Some((parent, _)) = PARENTS.get(ctx, &(id, child))? {
        let voided = CALLS
            .get(ctx, &(id, parent.clone()))?
            .is_some_and(|row| matches!(row.state, CallState::Voided { .. }));
        if voided {
            return Ok(true);
        }
        child = parent;
    }
    Ok(false)
}

pub(crate) async fn run(
    ctx: &Ctx,
    id: u64,
    parent: &str,
    calls: Vec<crate::tools::gather::Call>,
) -> Result<Settled, Error> {
    if GROUPS.has(ctx, &(id, parent.to_owned())) {
        return deliver(ctx, id, parent).await;
    }
    let mut owner = crate::agents::thread(ctx, id)?;
    let position = CALL_POSITIONS
        .get(ctx, &(id, parent.to_owned()))?
        .unwrap_or_default();
    let index = LIVE.index_of(ctx, id, parent)?.unwrap_or(0);
    let mut group = Group {
        index,
        children: Vec::new(),
        delivered: false,
        undoing: false,
    };
    let mut accepted = Vec::new();
    for (index, input) in calls.into_iter().enumerate() {
        let child = child_id(ctx, id, parent, index)?;
        PARENTS.put(
            ctx,
            &(id, child.clone()),
            &(parent.to_owned(), index as u64),
        );
        let outcome = match calls::place(
            ctx,
            &mut owner,
            &child,
            &input.tool,
            &input.input.to_string(),
            position,
        )? {
            Placed::Relaying => {
                accepted.push(child.clone());
                None
            }
            Placed::Refused { problem } => Some(ChildOutcome {
                text: problem,
                read: None,
                failed: true,
            }),
        };
        group.children.push(Child {
            call: child,
            tool: input.tool,
            outcome,
        });
    }
    THREADS.put(ctx, &id, &owner);
    GROUPS.put(ctx, &(id, parent.to_owned()), &group);
    let mut settled = deliver(ctx, id, parent).await?;
    for call in accepted {
        settled = settled.and(calls::run_call(ctx, id, 0, call).await?);
    }
    Ok(settled)
}

pub(crate) async fn finished(
    ctx: &Ctx,
    id: u64,
    call: &str,
    body: &Body,
    failed: bool,
) -> Result<Option<Settled>, Error> {
    let Some((parent, index)) = PARENTS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(None);
    };
    let detached = detached(ctx, id, &parent, index)?;
    let has_only_started = !detached && crate::watches::streams(ctx, id, call)?;
    if has_only_started {
        return waits_on(ctx, id).map(Some);
    }
    let (text, read) = match body {
        Body::Arrived { text, .. } => (text.clone(), None),
        Body::Read { blob, at, .. } => (String::new(), Some((*blob, *at))),
        _ => return Err(::program::wrong_state("a gather child has no result")),
    };
    let outcome = ChildOutcome { text, read, failed };
    let settled = came_of(ctx, id, (&parent, index), call, outcome, detached, None).await?;
    Ok(Some(settled.unwrap_or_default()))
}

/// Takes the end of the stream that a call of a gather opened as what came of the call. None where it
/// is to be told by itself: no gather waits for it, or the one that did was taken back, or its
/// conversation closed.
pub(crate) async fn stream_ended(
    ctx: &Ctx,
    id: u64,
    call: &str,
    text: String,
    failed: bool,
    end: Option<&Option<String>>,
) -> Result<Option<Settled>, Error> {
    let Some((parent, index)) = PARENTS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(None);
    };
    let is_heard_here = !cancelled(ctx, id, call)? && !crate::agents::thread(ctx, id)?.closed;
    let read = None;
    let outcome = ChildOutcome { text, read, failed };
    let end = end.filter(|_| is_heard_here);
    let settled = came_of(ctx, id, (&parent, index), call, outcome, true, end).await?;
    Ok(settled.filter(|_| is_heard_here))
}

/// None where the gather knew already what came of the call.
async fn came_of(
    ctx: &Ctx,
    id: u64,
    (parent, index): (&str, u64),
    call: &str,
    outcome: ChildOutcome,
    asks: bool,
    end: Option<&Option<String>>,
) -> Result<Option<Settled>, Error> {
    let key = (id, parent.to_owned());
    let mut group = match GROUPS.get(ctx, &key)? {
        Some(group) => group,
        None => cut(ctx, id, parent, call)?,
    };
    let child = &mut group.children[index as usize];
    if child.outcome.is_some() {
        return Ok(None);
    }
    let part = (id, parent.to_owned(), index);
    if let Some(why) = end {
        crate::stream_ends::ENDS.put(ctx, &part, why);
    } else if child.tool == crate::gathered::GATHER {
        crate::stream_ends::nested(ctx, &part, call)?;
    }
    child.outcome = Some(outcome);
    GROUPS.put(ctx, &key, &group);
    if asks {
        calls::RESTS.remove(ctx, &(id, call.to_owned()));
    }
    for picture in crate::pictures::taken(ctx, id, call)? {
        crate::pictures::added(ctx, id, parent, picture)?;
    }
    deliver(ctx, id, parent).await.map(Some)
}

/// The calls a gather still waits for: none of those that answered it, a detached stream's among them,
/// which goes on. None for a call that gathers none.
pub(crate) fn waits_for(ctx: &QueryCtx, id: u64, call: &str) -> Result<Option<Vec<String>>, Error> {
    let group = GROUPS.get(ctx, &(id, call.to_owned()))?;
    Ok(group.map(|group| {
        let open = group.children.into_iter();
        let open = open.filter(|child| child.outcome.is_none());
        open.map(|child| child.call).collect()
    }))
}

/// Whether all that a gather still waits for is how streams end, which holds no conversation back.
pub(crate) fn waits_for_streams_alone(ctx: &QueryCtx, id: u64, call: &str) -> Result<bool, Error> {
    let waited = waits_for(ctx, id, call)?.unwrap_or_default();
    for child in &waited {
        let is_a_stream = crate::watches::streams(ctx, id, child)?;
        if !is_a_stream && !waits_for_streams_alone(ctx, id, child)? {
            return Ok(false);
        }
    }
    Ok(!waited.is_empty())
}

/// Whether no call of the conversation runs but gathers that wait for streams alone. It rests then, as
/// one does whose streams stand outside a gather: what comes begins a new turn.
pub(crate) fn no_call_runs(ctx: &QueryCtx, row: &crate::ThreadRow) -> Result<bool, Error> {
    let mut running = row.open_calls;
    if running == 0 {
        return Ok(true);
    }
    for ((_, call), group) in GROUPS.scan(ctx, GROUPS.prefix_of(&row.id))? {
        let rests = !group.delivered && waits_for_streams_alone(ctx, row.id, &call)?;
        running = running.saturating_sub(u32::from(rests));
    }
    Ok(running == 0)
}

fn detached(ctx: &ExecCtx, id: u64, parent: &str, index: u64) -> Result<bool, Error> {
    let kept = CALLS.get(ctx, &(id, parent.to_owned()))?;
    let asked: Option<crate::tools::gather::Args> =
        kept.and_then(|row| serde_json::from_str(&row.input).ok());
    let child = asked.and_then(|asked| asked.calls.into_iter().nth(index as usize));
    Ok(child.is_some_and(|child| crate::tools::detached(&child.input)))
}

const LOST: &str = "this call ended before a harness update changed how a gather keeps its results, so its result is lost: make the call again if you still need it";

fn cut(ctx: &ExecCtx, id: u64, parent: &str, ending: &str) -> Result<Group, Error> {
    let key = (id, parent.to_owned());
    let head = CUT_GROUPS
        .get(ctx, &key)?
        .ok_or_else(|| ::program::wrong_state("gather owner is missing"))?;
    CUT_GROUPS.remove(ctx, &key);
    let lost = || Child {
        call: String::new(),
        tool: String::new(),
        outcome: Some(ChildOutcome {
            text: LOST.to_owned(),
            read: None,
            failed: true,
        }),
    };
    let mut children: Vec<Child> = Vec::new();
    for ((_, call), (of, index)) in PARENTS.scan(ctx, PARENTS.prefix_of(&id))? {
        if of != parent {
            continue;
        }
        let at = index as usize;
        if children.len() <= at {
            children.resize_with(at + 1, lost);
        }
        let row = CALLS.get(ctx, &(id, call.clone()))?;
        let runs = row
            .as_ref()
            .is_some_and(|row| matches!(row.state, CallState::Relaying | CallState::Writing));
        let open = call == ending || runs || crate::watches::streams(ctx, id, &call)?;
        let mut child = lost();
        child.tool = row.map(|row| row.tool).unwrap_or_default();
        if open {
            child.outcome = None;
        }
        child.call = call;
        children[at] = child;
    }
    Ok(Group {
        index: head.index,
        children,
        delivered: false,
        undoing: false,
    })
}

/// Where a gather goes on waiting. What a `sync` turn held back for one of its calls is asked once it
/// waits for streams alone, so whatever is unseen is looked at again.
fn waits_on(ctx: &ExecCtx, id: u64) -> Result<Settled, Error> {
    let row = crate::agents::thread(ctx, id)?;
    let carry_on = row.asking == crate::Asking::Idle && row.due();
    Ok(Settled { carry_on })
}

async fn deliver(ctx: &Ctx, id: u64, parent: &str) -> Result<Settled, Error> {
    let key = (id, parent.to_owned());
    let mut group = GROUPS
        .get(ctx, &key)?
        .ok_or_else(|| ::program::wrong_state("gather owner is missing"))?;
    let incomplete = group.children.iter().any(|child| child.outcome.is_none());
    let deliverable = !group.delivered && !incomplete;
    if !deliverable {
        return waits_on(ctx, id);
    }
    group.delivered = true;
    GROUPS.put(ctx, &key, &group);
    let voided = CALLS
        .get(ctx, &key)?
        .is_some_and(|row| matches!(row.state, CallState::Voided { .. }));
    if voided {
        crate::pictures::dropped(ctx, id, parent)?;
        let settled = calls::release(ctx, id)?;
        discarded(ctx, id, parent)?;
        return Ok(settled);
    }
    let has_reads = group.children.iter().any(|child| {
        child
            .outcome
            .as_ref()
            .is_some_and(|outcome| outcome.read.is_some())
    });
    if has_reads {
        return calls::run_read(ctx, id, group.index, parent.to_owned()).await;
    }
    let text = answer(ctx, id, parent)?.to_string();
    let every_child_rests = !group.children.is_empty()
        && group
            .children
            .iter()
            .all(|child| calls::RESTS.has(ctx, &(id, child.call.clone())));
    if every_child_rests {
        return calls::finish_resting(ctx, id, group.index, parent, text).await;
    }
    let failed = failed(ctx, id, parent)?;
    calls::finish(ctx, id, group.index, parent, text, failed).await
}

pub(crate) fn failed(ctx: &QueryCtx, id: u64, call: &str) -> Result<bool, Error> {
    let Some(group) = GROUPS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(false);
    };
    let failed = group
        .children
        .iter()
        .any(|child| child.outcome.as_ref().is_some_and(|outcome| outcome.failed));
    Ok(failed)
}

/// Which of a gather's calls failed, by their place in it: none for a call that gathers none.
pub(crate) fn failed_parts(ctx: &QueryCtx, key: &(u64, String)) -> Result<Vec<u32>, Error> {
    let children = GROUPS.get(ctx, key)?.map(|group| group.children);
    let children = (0..).zip(children.into_iter().flatten());
    let failed = children.filter(|(_, child)| {
        let outcome = child.outcome.as_ref();
        outcome.is_some_and(|outcome| outcome.failed)
    });
    Ok(failed.map(|(nth, _)| nth).collect())
}

pub(crate) fn failed_projection(
    ctx: &QueryCtx,
    id: u64,
    call: &str,
    error: &str,
) -> Result<Option<String>, Error> {
    let Some(group) = GROUPS.get(ctx, &(id, call.to_owned()))? else {
        return Ok(None);
    };
    let complete = group.children.iter().all(|child| child.outcome.is_some());
    if !complete {
        return Ok(None);
    }
    let has_reads = group.children.iter().any(|child| {
        child
            .outcome
            .as_ref()
            .is_some_and(|outcome| outcome.read.is_some())
    });
    if !has_reads {
        return Ok(None);
    }
    let mut results = Vec::new();
    for child in group.children {
        let outcome = child.outcome.expect("completed gather");
        let result = match outcome.read {
            Some((blob, at)) => {
                let digest = ::program::abi::hex(blob.digest());
                let named = match blob {
                    BlobId::Sha256(_) => serde_json::json!({"sha256":digest}),
                    BlobId::Sha1(_) => serde_json::json!({"sha1":digest}),
                };
                serde_json::json!({
                    "tool":child.tool, "failed":outcome.failed,
                    "text":format!("read at h{at}: result retained in blob {digest}"),
                    "blob":named, "read_at":at
                })
            }
            None => {
                serde_json::json!({"tool":child.tool,"text":outcome.text,"failed":outcome.failed})
            }
        };
        results.push(result);
    }
    Ok(Some(
        serde_json::json!({"results":results,"error":error}).to_string(),
    ))
}

pub(crate) fn answer(ctx: &QueryCtx, id: u64, call: &str) -> Result<serde_json::Value, Error> {
    let group = GROUPS
        .get(ctx, &(id, call.to_owned()))?
        .ok_or_else(|| ::program::not_found("the gather's results are not kept"))?;
    let mut results = Vec::new();
    for child in group.children {
        let outcome = child
            .outcome
            .ok_or_else(|| ::program::wrong_state("the gather is not complete"))?;
        let text = match outcome.read {
            Some((blob, at)) => {
                let text = ctx
                    .blob_get(blob)
                    .and_then(|held| crate::reading::unescaped(&held.body))
                    .ok_or_else(|| ::program::wrong_state("a gather read's result is not held"))?;
                format!("read at h{at}: {text}")
            }
            None => outcome.text,
        };
        results.push(serde_json::json!({"tool":child.tool,"text":text,"failed":outcome.failed}));
    }
    Ok(serde_json::json!({ "results": results }))
}

pub(crate) fn calls_within(ctx: &QueryCtx, id: u64, parent: &str) -> Result<Vec<String>, Error> {
    let mut within = Vec::new();
    let mut to_open = vec![parent.to_owned()];
    while let Some(parent) = to_open.pop() {
        let Some(group) = GROUPS.get(ctx, &(id, parent))? else {
            continue;
        };
        let children: Vec<String> = group.children.into_iter().map(|child| child.call).collect();
        to_open.extend(children.iter().cloned());
        within.extend(children);
    }
    Ok(within)
}

pub(crate) fn children(
    ctx: &ExecCtx,
    id: u64,
    parent: &str,
) -> Result<Option<Vec<crate::CallRow>>, Error> {
    let Some(group) = GROUPS.get(ctx, &(id, parent.to_owned()))? else {
        return Ok(None);
    };
    let mut children = Vec::new();
    for child in group.children {
        if let Some(row) = CALLS.get(ctx, &(id, child.call))? {
            children.push(row);
        }
    }
    Ok(Some(children))
}

pub(crate) fn undoing(ctx: &ExecCtx, id: u64, parent: &str, undoing: bool) -> Result<(), Error> {
    let key = (id, parent.to_owned());
    if let Some(mut group) = GROUPS.get(ctx, &key)? {
        group.undoing = undoing;
        GROUPS.put(ctx, &key, &group);
    }
    discarded(ctx, id, parent)
}

pub(crate) fn discarded(ctx: &ExecCtx, id: u64, parent: &str) -> Result<(), Error> {
    let voided = CALLS
        .get(ctx, &(id, parent.to_owned()))?
        .is_some_and(|row| matches!(row.state, CallState::Voided { .. }));
    if voided {
        forget(ctx, id, parent)?;
    }
    Ok(())
}

pub(crate) fn forget(ctx: &ExecCtx, id: u64, parent: &str) -> Result<(), Error> {
    let key = (id, parent.to_owned());
    let Some(group) = GROUPS.get(ctx, &key)? else {
        return Ok(());
    };
    let can_forget = group.delivered && !group.undoing;
    if !can_forget {
        return Ok(());
    }
    GROUPS.remove(ctx, &key);
    for child in group.children {
        forget(ctx, id, &child.call)?;
        PARENTS.remove(ctx, &(id, child.call.clone()));
        calls::RESTS.remove(ctx, &(id, child.call.clone()));
        crate::state::SHOWN.remove(ctx, &(id, child.call));
    }
    Ok(())
}

pub(crate) fn child_of(parent: &str, index: usize) -> String {
    format!("{parent}-gather-{index}")
}

fn child_id(ctx: &ExecCtx, id: u64, parent: &str, index: usize) -> Result<String, Error> {
    let base = child_of(parent, index);
    let mut candidate = base.clone();
    let mut collision = 0u64;
    while CALLS.get(ctx, &(id, candidate.clone()))?.is_some() {
        collision = collision
            .checked_add(1)
            .ok_or_else(|| ::program::wrong_state("call identity sequence exhausted"))?;
        candidate = format!("{base}-{collision}");
    }
    Ok(candidate)
}
