//! The list's sections: one per status in the order the list shows them, each open or folded,
//! an open one reading its status newest first a page at a time, and how many tasks each holds.
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::read::{read_counts, status_page};
use crate::{Listed, Row, Tasks, Word};

pub(crate) const ORDER: [Word; 5] = [
    Word::Active,
    Word::Waiting,
    Word::Todo,
    Word::Done,
    Word::Cancelled,
];

/// The sections folded shut; done and cancelled start folded.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Folded(Vec<Word>);

impl Default for Folded {
    fn default() -> Self {
        Folded(vec![Word::Done, Word::Cancelled])
    }
}

impl Folded {
    pub(crate) fn has(&self, word: Word) -> bool {
        self.0.contains(&word)
    }

    fn flip(&mut self, word: Word) {
        match self.has(word) {
            true => self.0.retain(|folded| *folded != word),
            false => self.0.push(word),
        }
    }
}

impl Tasks {
    pub(crate) fn list_sections(&mut self, cx: &mut Context<Self>) {
        let folded = self.folded.clone();
        self.sections.retain(|(word, _)| !folded.has(*word));
        for word in ORDER {
            let listed = self.sections.iter().any(|(held, _)| *held == word);
            if folded.has(word) || listed {
                continue;
            }
            let host = cx.host();
            let pages = Listed::new(move |after| status_page(host.clone(), word, after), cx);
            self.sections.push((word, pages));
        }
        self.reread_counts(cx);
    }

    pub(crate) fn reread_sections(&mut self, cx: &mut Context<Self>) {
        for (_, pages) in &self.sections {
            pages.reread(cx);
        }
        self.reread_counts(cx);
    }

    pub(crate) fn reread_counts(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.counts,
            |_, cx| read_counts(cx.host()),
            Self::reread_counts,
        );
    }

    pub(crate) fn fold(&mut self, word: Word, cx: &mut Context<Self>) {
        self.folded.flip(word);
        self.list_sections(cx);
        cx.notify();
    }

    pub(crate) fn more_in(&mut self, word: Word, cx: &mut Context<Self>) {
        if let Some((_, pages)) = self.sections.iter().find(|(held, _)| *held == word) {
            pages.more(cx);
        }
    }

    pub(crate) fn section(&self, word: Word) -> Option<&Listed<Row>> {
        let found = self.sections.iter().find(|(held, _)| *held == word);
        found.map(|(_, pages)| pages)
    }

    pub(crate) fn count_of(&self, word: Word) -> Option<u64> {
        let counts = self.counts.ready()?;
        let found = counts.iter().find(|(counted, _)| *counted == word);
        Some(found.map_or(0, |(_, count)| *count))
    }
}
