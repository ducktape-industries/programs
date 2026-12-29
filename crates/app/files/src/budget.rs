//! What a page of a grep or of a search by name spends of `store::Budget`, at prices measured in files'
//! own wasm or above them. Of a grep, what it opened and walked counts beside the bytes it read, so a
//! page over many small files or folders ends too, and the next begins at the file, the line of one, the
//! folder or link it ended at. Of a search by name, what counts is each row it sought and the letters
//! it read there; and of an entry it shows, each folder above it, looked up by its whole path, what was
//! asked to tell whether the reader sees it and each page of a folder read, by the entries on it.
use store::Budget;

use crate::folder::Read;
use crate::grep::Spans;
use crate::sight::Asked;

const FUEL_OF_A_STEP: u64 = 30_000;
const FUEL_OF_A_BYTE_OF_A_PATH: u64 = 100;
const FUEL_OF_A_BYTE_OF_A_NAME: u64 = 1_100;
const FUEL_OF_AN_ENTRY_SHOWN: u64 = 70_000;
const FUEL_OF_A_BYTE_LOOKED_UP: u64 = 700;
const FUEL_OF_A_PATH_ASKED: u64 = 45_000;
const FUEL_OF_A_POLICY_ASKED: u64 = 400_000;
const FUEL_OF_AN_ENTRY_PASSED: u64 = 1_200;
const FUEL_OF_A_FOLDER: u64 = 130_000;
const FUEL_OF_AN_ENTRY: u64 = 4_500;
const ENTRIES_OF_A_FOLDERS_PAGE: u64 = 650;
const FUEL_OF_A_FILE: u64 = 145_000;
const FUEL_OF_A_SEARCH: u64 = 1_300;
const FUEL_OF_A_BYTE_READ: u64 = 60;
const FUEL_OF_A_BYTE_SEARCHED: u64 = 45;
// at the prices `words` measured: a text folded, and its lines looked at for the letters of a few texts
const FUEL_OF_A_BYTE_LOOKED_THROUGH: u64 = 600;

pub(crate) struct Spent(Budget);

impl Spent {
    pub(crate) fn nothing() -> Spent {
        Spent(Budget::of_a_page())
    }

    pub(crate) fn moved(&mut self) {
        self.0.moved();
    }

    pub(crate) fn steps(&mut self, steps: u64) {
        self.0.spend(FUEL_OF_A_STEP * steps);
    }

    pub(crate) fn letters(&mut self, path: &str, name: &str) {
        let of_the_path = FUEL_OF_A_BYTE_OF_A_PATH * path.len() as u64;
        self.0
            .spend(of_the_path + FUEL_OF_A_BYTE_OF_A_NAME * name.len() as u64);
    }

    pub(crate) fn shown(&mut self, path: &str, depth: usize) {
        let looked_up = FUEL_OF_A_BYTE_LOOKED_UP * (path.len() * depth) as u64;
        self.0.spend(FUEL_OF_AN_ENTRY_SHOWN + looked_up);
    }

    pub(crate) fn asked(&mut self, asked: Asked) {
        self.0
            .spend(FUEL_OF_A_PATH_ASKED * asked.paths + FUEL_OF_A_POLICY_ASKED * asked.policies);
    }

    pub(crate) fn pages(&mut self, read: Read) {
        self.0
            .spend(FUEL_OF_A_FOLDER * read.pages + FUEL_OF_AN_ENTRY_PASSED * read.entries);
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

    pub(crate) fn text(&mut self, bytes: u64) {
        self.0
            .spend(FUEL_OF_A_FILE + FUEL_OF_A_BYTE_LOOKED_THROUGH * bytes);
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

    pub(crate) fn left(&self) -> u64 {
        self.0.left()
    }

    pub(crate) fn is_all(&self) -> bool {
        self.0.is_spent()
    }
}
