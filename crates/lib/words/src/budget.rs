//! What one page of a search spends of `store::Budget`, at prices measured in a program's wasm.
//! However few hits it holds, it ends once that is spent, and before a text it can't pay for unless
//! it began there; the next goes on from there.

const FUEL_OF_A_STEP: u64 = 21_000;
const FUEL_OF_A_TEXT: u64 = 50_000;
// what a text of decomposed letters costs, more than twice what a composed one does
const FUEL_OF_A_BYTE_READ: u64 = 400;
const FUEL_OF_A_BYTE_CUT: u64 = 700;
const FUEL_OF_A_WAITING_TEXT: u64 = 10_000;
const FUEL_OF_A_WAITING_BYTE: u64 = 40;
const CUTS_AT_MOST: u64 = 2;

/// What `Sought::held_by` costs for each byte it looks through, beside the lines it cuts: a text
/// folded, and searched for the letters of a few texts.
pub const FUEL_OF_A_BYTE_LOOKED_THROUGH: u64 = 420;

/// The fuel a page of a search has left, and whether it has moved on from where it began.
pub struct Budget(store::Budget);

impl Budget {
    pub fn of_a_page() -> Budget {
        Budget(store::Budget::of_a_page())
    }

    /// What is `left` of a page that has paid for more than the search.
    pub fn of(left: u64) -> Budget {
        Budget(store::Budget::of(left))
    }

    pub fn left(&self) -> u64 {
        self.0.left()
    }

    pub fn moved(&mut self) {
        self.0.moved();
    }

    pub fn affords(&self, text: &str) -> bool {
        self.0
            .affords(fuel_to_read(text) + CUTS_AT_MOST * fuel_to_cut(text))
    }

    pub fn steps(&mut self, steps: u64) {
        self.0.spend(FUEL_OF_A_STEP * steps);
    }

    pub fn read(&mut self, text: &str) {
        self.0.spend(fuel_to_read(text));
    }

    pub fn cut(&mut self, text: &str) {
        self.0.spend(fuel_to_cut(text));
    }

    /// A row that holds the words of a text, looked through for those a search wants. Each one found
    /// there is a step.
    pub fn waited(&mut self, words: &str) {
        let looked_through = FUEL_OF_A_WAITING_BYTE * words.len() as u64;
        self.0.spend(FUEL_OF_A_WAITING_TEXT + looked_through);
    }

    pub fn is_spent(&self) -> bool {
        self.0.is_spent()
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
        let mut budget = Budget::of_a_page();
        let half_a_page = budget.left() / 2 / FUEL_OF_A_BYTE_READ;
        let long = "-".repeat(half_a_page as usize);
        budget.read(&long);
        assert!(budget.affords(&long));
        budget.moved();
        assert!(!budget.affords(&long));
        assert!(budget.affords("short"));
        budget.read(&long);
        assert!(budget.is_spent());
    }
}
