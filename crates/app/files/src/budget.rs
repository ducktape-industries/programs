//! What a page of a grep spends of `store::Budget`, at prices measured in files' own wasm or above
//! them: what it opened and walked counts beside the bytes it read, so a page over many small files or
//! folders ends too, and the next begins at the file, the line of one, the folder or link it ended at.
use store::Budget;

use crate::grep::Spans;

const FUEL_OF_A_FOLDER: u64 = 130_000;
const FUEL_OF_AN_ENTRY: u64 = 4_500;
const ENTRIES_OF_A_FOLDERS_PAGE: u64 = 650;
const FUEL_OF_A_FILE: u64 = 145_000;
const FUEL_OF_A_SEARCH: u64 = 1_300;
const FUEL_OF_A_BYTE_READ: u64 = 60;
const FUEL_OF_A_BYTE_SEARCHED: u64 = 45;

pub(crate) struct Spent(Budget);

impl Spent {
    pub(crate) fn nothing() -> Spent {
        Spent(Budget::of_a_page())
    }

    pub(crate) fn moved(&mut self) {
        self.0.moved();
    }

    pub(crate) fn folder(&mut self) {
        self.0.spend(FUEL_OF_A_FOLDER);
    }

    pub(crate) fn entry(&mut self) {
        self.0.spend(FUEL_OF_AN_ENTRY);
    }

    pub(crate) fn file(&mut self) {
        self.0.spend(FUEL_OF_A_FILE);
    }

    pub(crate) fn line<At: Clone>(&mut self, bytes: usize, spans: &Spans<At>) {
        let searches = FUEL_OF_A_SEARCH * spans.searches_a_line() as u64;
        let searched = FUEL_OF_A_BYTE_SEARCHED * spans.lines_searched_a_line() as u64;
        self.0
            .spend(searches + (FUEL_OF_A_BYTE_READ + searched) * bytes as u64);
    }

    pub(crate) fn affords_a_folder(&self, entries: u64) -> bool {
        let first_read = entries.min(ENTRIES_OF_A_FOLDERS_PAGE);
        self.0
            .affords(FUEL_OF_A_FOLDER + FUEL_OF_AN_ENTRY * first_read)
    }

    pub(crate) fn affords_a_file(&self) -> bool {
        self.0.affords(FUEL_OF_A_FILE)
    }

    pub(crate) fn is_all(&self) -> bool {
        self.0.is_spent()
    }
}
