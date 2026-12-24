//! What one page of a search may spend, three quarters of the fuel a network is founded to give one
//! question, at prices measured in a program's wasm. However few hits it holds, it ends once that is
//! spent, and before a text it can't pay for unless it began there; the next goes on from there.

const FUEL_OF_A_PAGE: u64 = 1_500_000_000;
const FUEL_OF_A_STEP: u64 = 21_000;
const FUEL_OF_A_TEXT: u64 = 50_000;
const FUEL_OF_A_BYTE_READ: u64 = 530;
const FUEL_OF_A_BYTE_CUT: u64 = 700;
const CUTS_AT_MOST: u64 = 2;

/// The fuel a page of a search has left, and whether it has moved on from where it began.
pub struct Budget {
    left: u64,
    has_moved: bool,
}

impl Budget {
    pub fn of_a_page() -> Budget {
        Budget {
            left: FUEL_OF_A_PAGE,
            has_moved: false,
        }
    }

    pub fn moved(&mut self) {
        self.has_moved = true;
    }

    pub fn affords(&self, text: &str) -> bool {
        let dearest = fuel_to_read(text) + CUTS_AT_MOST * fuel_to_cut(text);
        !self.has_moved | (dearest <= self.left)
    }

    pub fn steps(&mut self, steps: u64) {
        self.spend(FUEL_OF_A_STEP * steps);
    }

    pub fn read(&mut self, text: &str) {
        self.spend(fuel_to_read(text));
    }

    pub fn cut(&mut self, text: &str) {
        self.spend(fuel_to_cut(text));
    }

    pub fn is_spent(&self) -> bool {
        self.left == 0
    }

    fn spend(&mut self, fuel: u64) {
        self.left = self.left.saturating_sub(fuel);
    }
}

fn fuel_to_read(text: &str) -> u64 {
    FUEL_OF_A_TEXT + FUEL_OF_A_BYTE_READ * text.len() as u64
}

fn fuel_to_cut(text: &str) -> u64 {
    FUEL_OF_A_BYTE_CUT * text.len() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_dearer_than_what_is_left_is_read_only_where_the_page_began() {
        let long = "-".repeat(1_000_000);
        let mut budget = Budget::of_a_page();
        budget.read(&long);
        assert!(budget.affords(&long));
        budget.moved();
        assert!(!budget.affords(&long));
        assert!(budget.affords("short"));
        budget.read(&long);
        budget.read(&long);
        assert!(budget.is_spent());
    }
}
