//! Every tool call a request carries is answered: a receipt by what arrived before the next turn, else a Refused note;
//! a server tool use goes only with its result, or while no turn and nothing but tool results follow,
//! and a summary's cut reads which uses go from here.
use std::collections::{BTreeMap, BTreeSet};

use crate::{Body, Frame, Role, Said};

pub(crate) const KEPT_NO_RESULT: &str = "harness kept no result for this call. It may have run: check, and run it again if it is still needed";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Owed {
    seq: u64,
    height: u64,
    time: u64,
    uses: Vec<(String, String)>,
}

pub(crate) fn owed_by(frame: &Frame) -> Owed {
    let uses = match &frame.body {
        Body::Turn { said, .. } => said
            .iter()
            .filter_map(|said| match said {
                Said::ToolUse { id, name, .. } => Some((id.clone(), name.clone())),
                Said::Text(_)
                | Said::Thinking { .. }
                | Said::RedactedThinking(_)
                | Said::ServerToolUse { .. }
                | Said::ServerToolResult(_)
                | Said::Cited { .. } => None,
            })
            .collect(),
        #[allow(deprecated)]
        Body::Post { .. }
        | Body::Heard { .. }
        | Body::Harness { .. }
        | Body::Light { .. }
        | Body::Refused { .. }
        | Body::Result { .. }
        | Body::Receipt { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. } => Vec::new(),
    };
    Owed {
        seq: frame.seq,
        height: frame.height,
        time: frame.time,
        uses,
    }
}

pub(crate) fn paired(before: Owed, frames: Vec<Frame>) -> Vec<Frame> {
    let mut paired = Vec::with_capacity(frames.len());
    let mut owed = before;
    let mut after = Vec::new();
    for frame in frames {
        match frame.body.role() {
            Some(Role::Assistant) => {
                let owed_now = std::mem::replace(&mut owed, owed_by(&frame));
                paired.extend(answered(owed_now, std::mem::take(&mut after)));
                paired.push(frame);
            }
            Some(Role::User) | None => after.push(frame),
        }
    }
    if !after.is_empty() {
        paired.extend(answered(owed, after));
    }
    without_server_uses_that_cannot_run(paired)
}

pub(crate) fn server_uses_kept(frames: Vec<Frame>) -> BTreeSet<String> {
    paired(Owed::default(), frames)
        .iter()
        .flat_map(unanswered_server_uses)
        .collect()
}

pub(crate) fn answered_server_uses(said: &[Said]) -> BTreeSet<String> {
    said.iter()
        .filter_map(|said| {
            let Said::ServerToolResult(block) = said else {
                return None;
            };
            crate::wire::answers(block)
        })
        .collect()
}

pub(crate) fn unanswered_server_uses(frame: &Frame) -> Vec<String> {
    let Body::Turn { said, .. } = &frame.body else {
        return Vec::new();
    };
    let answered = answered_server_uses(said);
    said.iter()
        .filter_map(|said| match said {
            Said::ServerToolUse { id, .. } if !answered.contains(id) => Some(id.clone()),
            _ => None,
        })
        .collect()
}

pub(crate) fn awaits_server_result(frame: &Frame) -> bool {
    !unanswered_server_uses(frame).is_empty()
}

fn only_tool_results(body: &Body) -> bool {
    match body {
        Body::Result { .. }
        | Body::Refused { .. }
        | Body::Receipt { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. } => true,
        #[allow(deprecated)]
        Body::Post { .. }
        | Body::Heard { .. }
        | Body::Harness { .. }
        | Body::Light { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Turn { .. } => false,
    }
}

fn server_use_runs(later: &[Frame], id: &str) -> bool {
    let turns: Vec<&[Said]> = later
        .iter()
        .filter_map(|frame| match &frame.body {
            Body::Turn { said, .. } => Some(said.as_slice()),
            _ => None,
        })
        .collect();
    if turns.is_empty() {
        return later.iter().all(|frame| only_tool_results(&frame.body));
    }
    turns
        .iter()
        .any(|said| answered_server_uses(said).contains(id))
}

fn without_server_uses_that_cannot_run(mut frames: Vec<Frame>) -> Vec<Frame> {
    let left_out: Vec<(usize, Vec<String>)> = frames
        .iter()
        .enumerate()
        .map(|(index, frame)| {
            let later = &frames[index + 1..];
            let stuck = unanswered_server_uses(frame)
                .into_iter()
                .filter(|id| !server_use_runs(later, id))
                .collect();
            (index, stuck)
        })
        .filter(|(_, stuck): &(usize, Vec<String>)| !stuck.is_empty())
        .collect();
    for (index, stuck) in left_out {
        let Body::Turn { said, .. } = &mut frames[index].body else {
            continue;
        };
        said.retain(|said| !matches!(said, Said::ServerToolUse { id, .. } if stuck.contains(id)));
    }
    frames
}

fn answers(body: &Body, call: &str) -> bool {
    match body {
        Body::Result { call: done, .. }
        | Body::Refused { call: done, .. }
        | Body::Receipt { call: done, .. } => done == call,
        #[allow(deprecated)]
        Body::Post { .. }
        | Body::Heard { .. }
        | Body::Harness { .. }
        | Body::Light { .. }
        | Body::Turn { .. }
        | Body::Arrived { .. }
        | Body::Read { .. }
        | Body::Notice { .. }
        | Body::Compaction { .. } => false,
    }
}

fn arrived_for(body: &Body, call: &str) -> bool {
    matches!(body, Body::Arrived { call: done, .. } | Body::Read { call: done, .. } if done == call)
}

fn as_result(frame: Frame) -> Frame {
    let body = match frame.body {
        Body::Arrived {
            call,
            tool,
            text,
            failed,
        } => Body::Result {
            call,
            tool,
            text,
            failed,
        },
        Body::Read {
            call,
            tool,
            blob,
            at,
            ..
        } => Body::Result {
            call,
            tool,
            text: crate::reading::shown(at, &blob),
            failed: false,
        },
        other => other,
    };
    Frame { body, ..frame }
}

pub(crate) fn receipts_by_call(frames: &[Frame]) -> BTreeMap<String, u64> {
    frames
        .iter()
        .filter_map(|frame| {
            let Body::Receipt { call, .. } = &frame.body else {
                return None;
            };
            Some((call.clone(), frame.seq))
        })
        .collect()
}

fn receipt_settled_into(frame: &Frame, receipts_by_call: &BTreeMap<String, u64>) -> Option<u64> {
    let Body::Result { call, .. } = &frame.body else {
        return None;
    };
    receipts_by_call.get(call).copied()
}

pub(crate) fn first_seq_counting_settled_receipts<'a>(
    frames: impl IntoIterator<Item = &'a Frame>,
    receipts_by_call: &BTreeMap<String, u64>,
) -> Option<u64> {
    frames
        .into_iter()
        .flat_map(|frame| {
            [
                Some(frame.seq),
                receipt_settled_into(frame, receipts_by_call),
            ]
        })
        .flatten()
        .min()
}

fn settled(mut after: Vec<Frame>) -> Vec<Frame> {
    let mut index = 0;
    while index < after.len() {
        if let Body::Receipt { call, .. } = &after[index].body {
            let call = call.clone();
            let arrived = after[index + 1..]
                .iter()
                .position(|frame| arrived_for(&frame.body, &call));
            if let Some(at) = arrived {
                after[index] = as_result(after.remove(index + 1 + at));
            }
        }
        index += 1;
    }
    after
}

fn answered(owed: Owed, after: Vec<Frame>) -> Vec<Frame> {
    let mut after = settled(after);
    let unanswered: Vec<(String, String)> = owed
        .uses
        .into_iter()
        .filter(|(call, _)| !after.iter().any(|frame| answers(&frame.body, call)))
        .collect();
    if unanswered.is_empty() {
        return after;
    }
    let seq = after.first().map_or(owed.seq, |frame| frame.seq);
    let mut front = Vec::with_capacity(unanswered.len() + after.len());
    for (call, tool) in unanswered {
        let arrived = after
            .iter()
            .position(|frame| arrived_for(&frame.body, &call));
        let answer = match arrived {
            Some(index) => as_result(after.remove(index)),
            None => Frame {
                seq,
                height: owed.height,
                time: owed.time,
                body: Body::Refused {
                    call,
                    tool,
                    problem: KEPT_NO_RESULT.to_owned(),
                },
            },
        };
        front.push(answer);
    }
    front.extend(after);
    front
}
