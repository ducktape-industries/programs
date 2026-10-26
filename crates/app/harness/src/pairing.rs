//! Every tool_use a model request carries is answered in the user message right after it: a call
//! whose Receipt, Result or Refused frame is missing is answered there by its Arrived or Read result
//! moved to the front as a tool_result, or by a Refused note that harness kept no result for it.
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
        Body::Post { .. }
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
    paired
}

fn answers(body: &Body, call: &str) -> bool {
    match body {
        Body::Result { call: done, .. }
        | Body::Refused { call: done, .. }
        | Body::Receipt { call: done, .. } => done == call,
        Body::Post { .. }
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

fn answered(owed: Owed, mut after: Vec<Frame>) -> Vec<Frame> {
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
