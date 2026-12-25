//! What goes up by the validators' vote itself, beside the apps programs lands: the web app every node
//! serves. It is one of the updates, with the vote already open for it (README).
use serde::{Deserialize, Serialize};
use valset_contract::{Motion, Op, Waiting};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByVote {
    pub goes: Option<String>,
    pub voters: Option<Vec<Vec<u8>>>,
}

impl ByVote {
    pub fn new(goes: Option<String>) -> Self {
        Self { goes, voters: None }
    }

    pub fn takes(&mut self, waiting: &Waiting) -> bool {
        let motion = self.motion();
        let is_for_it = motion.is_some() && waiting.motion.read() == motion;
        if is_for_it {
            self.voters = Some(waiting.voters.clone());
        }
        is_for_it
    }

    pub fn vote(&self) -> Option<Op> {
        self.motion().map(Op::Vote)
    }

    fn motion(&self) -> Option<Motion> {
        let archive = schedule_view::code_of(self.goes.as_ref()?)?;
        Some(Motion::Web { archive })
    }
}
