//! What one page of a paged query may spend: three quarters of the fuel a network is founded to give
//! one question. A page whose cost its limit does not tell ends once that is spent, the next goes on
//! from there, and a step it can't pay for it takes only where it began, or the next would begin there.

pub const FUEL_OF_A_PAGE: u64 = 1_500_000_000;

/// The fuel a page has left, and whether it has moved on from where it began.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    left: u64,
    has_moved: bool,
}

impl Budget {
    pub fn of_a_page() -> Budget {
        Budget::of(FUEL_OF_A_PAGE)
    }

    /// What is `left` of a page to one part of it that counts for itself.
    pub fn of(left: u64) -> Budget {
        Budget {
            left,
            has_moved: false,
        }
    }

    pub fn left(&self) -> u64 {
        self.left
    }

    pub fn moved(&mut self) {
        self.has_moved = true;
    }

    pub fn spend(&mut self, fuel: u64) {
        self.left = self.left.saturating_sub(fuel);
    }

    pub fn affords(&self, fuel: u64) -> bool {
        !self.has_moved | (fuel <= self.left)
    }

    pub fn is_spent(&self) -> bool {
        self.left == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_dearer_than_what_is_left_is_taken_only_where_the_page_began() {
        let mut budget = Budget::of_a_page();
        assert!(budget.affords(FUEL_OF_A_PAGE + 1));
        budget.moved();
        assert!(!budget.affords(FUEL_OF_A_PAGE + 1));
        budget.spend(FUEL_OF_A_PAGE - 1);
        assert!(budget.affords(1));
        assert!(!budget.is_spent());
        budget.spend(2);
        assert!(!budget.affords(1));
        assert!(budget.is_spent());
    }
}
