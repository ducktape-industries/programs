//! A vote that passed, and the one answer to how much of what it was for was done: every reader, valset
//! itself among them, asks `Passed::done`.
use ::program::{AccountNumber, ProgramId};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use programs_contract::Op as Programs;

use crate::{Decision, Motion, Open, Outcome, Part};

/// `at` is the time it passed, `answered` the block of the last answer to an op it sent (the one it
/// passed in where none came), and `left_out` the programs whose changes the programs role left out of an
/// op it applied.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Passed {
    pub motion: Open<Motion>,
    pub asked_by: Option<AccountNumber>,
    pub at: u64,
    pub decision: Decision,
    pub answered: u64,
    pub left_out: Vec<ProgramId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    UnderWay,
    Whole,
    InPart,
    Nothing,
}

/// The op a motion sends to the program that fills the programs role; none for another role's, and for one
/// of a kind the reader was built before.
pub fn programs_op(role: &str, op: &[u8]) -> Option<Programs> {
    let is_for_programs = role == abi::role::PROGRAMS;
    is_for_programs.then(|| abi::decode(op).ok()).flatten()
}

/// The computer a motion's op takes out of the network, where it is halo's `TakeOut`.
pub fn taken_out(role: &str, op: &[u8]) -> Option<Vec<u8>> {
    let is_for_halo = role == abi::role::HALO;
    match is_for_halo.then(|| abi::decode(op))? {
        Ok(halo_contract::Op::TakeOut { node }) => Some(node),
        _ => None,
    }
}

/// The programs such an op changes, by name.
pub fn programs_changed(role: &str, op: &[u8]) -> Vec<ProgramId> {
    let op = programs_op(role, op);
    let changes = op.iter().flat_map(Programs::changes);
    changes.map(|change| change.program().to_owned()).collect()
}

impl Outcome {
    /// By the answers alone, which is all there is of a vote valset kept no motion of. An op of several
    /// changes counts as applied where some of them, or all, were left out: `Passed::done` knows.
    pub fn done(&self) -> Done {
        let each = match self {
            Outcome::Each(each) => each.as_slice(),
            one => std::slice::from_ref(one),
        };
        let is_whole = !each.iter().any(Outcome::is_refused);
        match (self.is_on_its_way(), self.is_refused()) {
            (true, _) => Done::UnderWay,
            (false, true) => Done::Nothing,
            (false, false) if is_whole => Done::Whole,
            (false, false) => Done::InPart,
        }
    }
}

impl Passed {
    /// Each motion the vote carried out, itself or one for each part, with what became of it. Empty for one
    /// of a kind the reader was built before.
    pub fn parts(&self) -> Vec<(Motion, &Outcome)> {
        match (self.motion.read(), &self.decision.outcome) {
            (Some(Motion::Together(parts)), Outcome::Each(outcomes)) => {
                let motions = parts.iter().map(Part::motion);
                motions.zip(outcomes).collect()
            }
            (Some(motion), outcome) => vec![(motion, outcome)],
            (None, _) => Vec::new(),
        }
    }

    fn did(&self, motion: &Motion, outcome: &Outcome) -> bool {
        let changed = match motion {
            Motion::Role { role, op } => programs_changed(role, op),
            _ => Vec::new(),
        };
        let is_left_out = |name: &ProgramId| self.left_out.contains(name);
        let is_all_left_out = !changed.is_empty() && changed.iter().all(is_left_out);
        !outcome.is_refused() && !is_all_left_out
    }

    /// How much of what the vote was for was done. A reader that learned of more changes that came to
    /// nothing, as programs' `Unlanded` tells of them, adds those to `left_out` before it asks.
    pub fn done(&self) -> Done {
        let answered = self.decision.outcome.done();
        let is_all_said = self.left_out.is_empty() || answered == Done::UnderWay;
        if is_all_said {
            return answered;
        }
        let parts = self.parts();
        let is_unread = parts.is_empty();
        let mut did = parts
            .iter()
            .map(|(motion, outcome)| self.did(motion, outcome));
        match is_unread || did.any(|did| did) {
            true => Done::InPart,
            false => Done::Nothing,
        }
    }
}
