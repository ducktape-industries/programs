//! Whether more computers should validate.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use validators_role::{Few, LOSES_TWO_AND_SPARES_ONE};

/// Whether more of a network's computers should validate it. `caught_up` counts the residents a vote could
/// seat: the node of each said once that it had caught up, and may be off by now. `refused` is why nobody
/// can be voted in here yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Candidates {
    pub enough: u64,
    pub validators: u64,
    pub caught_up: u64,
    pub refused: Option<String>,
}

impl Candidates {
    pub fn could_validate(&self) -> u64 {
        self.validators + self.caught_up
    }

    pub fn need_no_vote(&self) -> bool {
        self.could_validate() < self.enough
    }

    pub fn could_grow(&self) -> bool {
        self.validators < self.enough && !self.need_no_vote()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stands(validators: u64, caught_up: u64) -> Candidates {
        Candidates {
            enough: LOSES_TWO_AND_SPARES_ONE as u64,
            validators,
            caught_up,
            refused: None,
        }
    }

    #[test]
    fn a_computer_needs_no_vote_until_enough_can_validate() {
        for (validators, caught_up) in [(1, 2), (1, 4), (4, 1)] {
            let few = stands(validators, caught_up);
            assert!(few.need_no_vote() && !few.could_grow(), "{few:?}");
        }
        for (validators, caught_up) in [(1, 5), (3, 9), (5, 1)] {
            let enough = stands(validators, caught_up);
            assert!(enough.could_grow() && !enough.need_no_vote(), "{enough:?}");
        }
        for caught_up in [0, 3] {
            let grown = stands(6, caught_up);
            assert!(!grown.could_grow() && !grown.need_no_vote(), "{grown:?}");
        }
    }
}
