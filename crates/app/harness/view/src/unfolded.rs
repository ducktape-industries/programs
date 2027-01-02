//! What one call took and what came back, read as it is unfolded: how it ended is often said long after
//! the frame that made it.
use harness_contract::gathered::{GATHER, calls_of};
use harness_contract::{
    BlobId, Body, CallRow, CallSaid, CallState, Frame, HarnessNotice, WhenNoted,
};
use serde_json::Value;
use view::prelude::*;

use crate::entries::{Call, CameBack, is_streaming, said_at_its_end};
use crate::results::{Kept, Results};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Unfolded {
    made: Option<CallRow>,
    end: WhenNoted<Option<Frame>>,
    pub(crate) came_back: Option<CameBack>,
}

pub(crate) async fn unfolded(host: Host, thread: u64, call: String) -> Result<Unfolded, Error> {
    let made = harness_contract::ask::Call {
        thread,
        call: call.clone(),
    };
    let end = harness_contract::ask::CallEnd { thread, call };
    let (made, end) = futures::try_join!(host.query(made), host.query(end))?;
    let came_back = match &end {
        WhenNoted::Noted(Some(frame)) if needs_outcome(&frame.body) => {
            let gists = crate::steps::gists(host, thread, (frame.seq, frame.seq)).await?;
            let told: Vec<_> = gists
                .iter()
                .flat_map(|gist| &gist.told)
                .filter_map(|one| one.read())
                .collect();
            CameBack::of(frame, &told)
        }
        _ => None,
    };
    Ok(Unfolded {
        made,
        end,
        came_back,
    })
}

fn needs_outcome(body: &Body) -> bool {
    match body {
        Body::Harness {
            notice: HarnessNotice::Call { .. },
        } => true,
        Body::Read { tool, .. } | Body::Arrived { tool, .. } | Body::Result { tool, .. } => {
            tool == GATHER
        }
        _ => false,
    }
}

/// What a call came back with, as far as it is known.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Back {
    Reading,
    /// It has not come back.
    StillRuns,
    /// Harness took it back before it was made.
    Voided,
    /// It ended, and harness has yet to note in which frame.
    ToCome,
    /// It ended well, and harness kept no more of it.
    Well,
    Answered(String),
    Refused(String),
}

impl Unfolded {
    pub(crate) fn ended(&self) -> Option<&Frame> {
        match &self.end {
            WhenNoted::Noted(end) => end.as_ref(),
            WhenNoted::NotYet => None,
        }
    }

    pub(crate) fn or_as_held(mut self, held: impl FnOnce() -> Option<Frame>) -> Unfolded {
        if self.end == WhenNoted::NotYet {
            let held = held().map(|end| WhenNoted::Noted(Some(end)));
            self.end = held.unwrap_or(WhenNoted::NotYet);
        }
        self
    }

    pub(crate) fn result(&self) -> Option<BlobId> {
        match self.ended()?.body {
            Body::Read { blob, .. } => Some(blob),
            _ => None,
        }
    }

    pub(crate) fn took(&self, call: &Call) -> Option<String> {
        if let Some(took) = &call.took {
            return Some(took.clone());
        }
        let made = self.made.as_ref()?;
        if !self.is_gathered(call) {
            return Some(made.input.clone());
        }
        let input: Value = serde_json::from_str(&made.input).ok()?;
        let (_, held) = calls_of(&input).nth(call.part.nth as usize)?;
        Some(held.to_string())
    }

    fn is_gathered(&self, call: &Call) -> bool {
        let made = self.made.as_ref();
        call.is_gathered || made.is_some_and(|made| made.tool != call.tool)
    }

    pub(crate) fn back(&self, call: &Call, results: &Results, badly: bool) -> Back {
        let Some(end) = self.ended() else {
            let state = self.made.as_ref().map(|made| &made.state);
            let is_noted = self.end != WhenNoted::NotYet;
            return match state {
                Some(CallState::Done { .. }) | None if !is_noted => Back::ToCome,
                Some(CallState::Done { failed: false, .. }) => Back::Well,
                Some(CallState::Done { failed: true, .. }) => Back::Refused(String::new()),
                Some(CallState::Voided { .. }) => Back::Voided,
                _ => Back::StillRuns,
            };
        };
        let (text, is_refused) = match &end.body {
            Body::Refused { problem, .. } => (problem.clone(), true),
            Body::Result { text, failed, .. } | Body::Arrived { text, failed, .. } => {
                (text.clone(), *failed)
            }
            Body::Read { blob, .. } => match results.get(blob) {
                Kept::Reading => return Back::Reading,
                kept => (kept.words().to_owned(), kept.failed()),
            },
            Body::Harness {
                notice: HarnessNotice::Call { said, .. },
            } => match said_at_its_end(said) {
                Some(text) => {
                    let failed = !matches!(said, CallSaid::Ended { .. });
                    (text.to_owned(), failed)
                }
                None => return Back::StillRuns,
            },
            _ => return Back::Well,
        };
        let started = !matches!(end.body, Body::Harness { .. }) && is_streaming(&text);
        if started {
            return Back::StillRuns;
        }
        let is_gathered = self.is_gathered(call);
        let part = is_gathered.then(|| part_of(&text, call.part.nth));
        let (text, is_refused) = match part.flatten() {
            Some(part) => part,
            None => (text, is_refused),
        };
        match is_refused || badly {
            true => Back::Refused(text),
            false => Back::Answered(text),
        }
    }
}

pub(crate) fn part_of(text: &str, nth: u32) -> Option<(String, bool)> {
    let answer: Value = serde_json::from_str(text).ok()?;
    let part = answer["results"].get(nth as usize)?;
    let text = part["text"].as_str().unwrap_or_default().to_owned();
    Some((text, part["failed"] == true))
}

#[cfg(test)]
mod tests {
    use harness_contract::GistPart;

    use super::*;

    const GATHERED: &str = r#"{"calls":[{"tool":"files_read","input":{"path":"/a"}},{"tool":"forge_log","input":{"repo":"payments"}}]}"#;
    const ANSWER: &str = r#"{"results":[{"tool":"files_read","failed":false,"text":"a"},{"tool":"forge_log","failed":true,"text":"no such repository"}]}"#;

    fn gathered(answer: &str) -> Unfolded {
        let body = Body::Result {
            call: "g".into(),
            tool: "gather".into(),
            text: answer.into(),
            failed: false,
        };
        Unfolded {
            came_back: None,
            made: Some(CallRow {
                thread: 7,
                id: "g".into(),
                tool: "gather".into(),
                input: GATHERED.into(),
                made: 1,
                state: CallState::Done {
                    height: 2,
                    failed: false,
                },
            }),
            end: WhenNoted::Noted(Some(Frame {
                seq: 2,
                height: 2,
                time: 2,
                body,
            })),
        }
    }

    #[test]
    fn a_call_a_gather_held_is_told_by_its_own_part_though_only_its_refusal_is_read() {
        let refused = Call {
            part: GistPart {
                call: "g".into(),
                nth: 1,
            },
            is_gathered: false,
            is_unsent: false,
            tool: "forge_log".into(),
            doing: "reading a log".into(),
            kind: None,
            took: None,
            answered: None,
            why: Some("no such repository".into()),
            own: None,
        };
        let (read, results) = (gathered(ANSWER), Results::default());
        assert_eq!(
            read.took(&refused).as_deref(),
            Some(r#"{"repo":"payments"}"#)
        );
        let back = Back::Refused("no such repository".into());
        assert_eq!(read.back(&refused, &results, false), back);

        let exit = r#"{"exit_code":2}"#;
        let answer = serde_json::json!({"results": [{"failed":false,"text":exit}]}).to_string();
        let ended = gathered(&answer);
        let mut part = refused.clone();
        part.part.nth = 0;
        part.why = None;
        assert_eq!(
            ended.back(&part, &results, true),
            Back::Refused(exit.into())
        );
        assert_eq!(
            ended.back(&part, &results, false),
            Back::Answered(exit.into())
        );

        let WhenNoted::Noted(end) = read.end.clone() else {
            panic!("its end is noted")
        };
        let unnoted = Unfolded {
            end: WhenNoted::NotYet,
            ..read
        };
        let as_held = |end: Option<Frame>| unnoted.clone().or_as_held(|| end);
        assert_eq!(as_held(None).back(&refused, &results, false), Back::ToCome);
        assert_eq!(as_held(end).back(&refused, &results, false), back);
    }
}
