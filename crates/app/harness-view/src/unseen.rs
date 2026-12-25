//! What is told of the Agents view as it happens, to one who does not see it: how a write goes and what
//! the press that confirms one does, and the answer that lands on the conversation or on the piece of
//! work that is open. Every step an agent takes is on the page to be read, and is never told.
use harness_contract::{Body, Frame, Said as Spoken, Stop};
use view::design::{self, Said};

use crate::read::Transcript;
use crate::sends::Sent;
use crate::words::{closes, removes, revokes};
use crate::{Agents, Arm};

/// The last write that was done here, numbered so that the same words are told again of the next.
#[derive(Clone, Debug, Default)]
pub(crate) struct Done {
    number: u64,
    words: Option<String>,
}

impl Agents {
    pub(crate) fn is_done(&mut self, sent: &Sent) {
        self.done = Done {
            number: self.done.number + 1,
            words: Some(format!("{}: done", sent.doing)),
        };
    }

    pub(crate) fn tells(&self) -> Option<Said> {
        if let Some(notice) = &self.notice {
            return Some(Said::alert(notice.clone()));
        }
        if let Some(sent) = &self.acting {
            return Some(Said::polite(sent.doing.clone()));
        }
        if let Some(asked) = self.arming.and_then(|arm| self.asks(arm)) {
            return Some(Said::polite(asked));
        }
        let done = self.done.words.clone()?;
        Some(Said::polite(done).numbered(self.done.number))
    }

    fn asks(&self, arm: Arm) -> Option<String> {
        match arm {
            Arm::Remove(agent) => Some(removes(&self.agent_name(agent))),
            Arm::Revoke(agent) => Some(revokes(&self.agent_name(agent))),
            Arm::Close(_) => self.transcript().map(|shown| closes(&shown)),
            Arm::Rename(_) | Arm::Suspend(_) | Arm::Resume(_) => None,
        }
    }
}

pub(crate) fn answered(shown: &Transcript, agent: &str) -> Option<Said> {
    let mut newest = shown.frames.iter().rev();
    let (frame, words) = newest.find_map(|frame| Some((frame, answer_of(frame)?)))?;
    let words = design::heard([format!("{agent} answered"), words]);
    Some(Said::polite(words).numbered(frame.seq))
}

fn answer_of(frame: &Frame) -> Option<String> {
    let Body::Turn { said, stop, .. } = &frame.body else {
        return None;
    };
    if *stop == Stop::ToolUse {
        return None;
    }
    let words = said.iter().filter_map(|said| match said {
        Spoken::Text(text) | Spoken::Cited { text, .. } => Some(text.as_str()),
        _ => None,
    });
    let words = words.collect::<Vec<_>>().join(" ");
    (!words.is_empty()).then_some(words)
}
