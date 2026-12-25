//! The list's sections: one per status in the order the list shows them, each open or folded,
//! an open one reading its status newest first a page at a time, and how many tasks each holds.
use serde::{Deserialize, Serialize};
use view::Paged;
use view::prelude::*;

use crate::Word;
use crate::list::{List, Listing};
use crate::read::{read_counts, status_page, status_word};
use crate::ui::counted;

pub(crate) const ORDER: [Word; 5] = [
    Word::Active,
    Word::Waiting,
    Word::Todo,
    Word::Done,
    Word::Cancelled,
];

/// A part of the list under a head of its own: the tasks that wait on the reader, or a status's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Yours,
    Of(Word),
}

impl Section {
    pub(crate) fn named(self) -> &'static str {
        match self {
            Section::Yours => "yours",
            Section::Of(word) => status_word(word),
        }
    }

    pub(crate) fn title(self) -> &'static str {
        match self {
            Section::Yours => "Waiting on you",
            Section::Of(word) => status_word(word),
        }
    }

    pub(crate) fn more_id(self) -> &'static str {
        match self {
            Section::Yours => "more-yours",
            Section::Of(Word::Active) => "more-Active",
            Section::Of(Word::Waiting) => "more-Waiting",
            Section::Of(Word::Todo) => "more-Todo",
            Section::Of(Word::Done) => "more-Done",
            Section::Of(Word::Cancelled) => "more-Cancelled",
        }
    }
}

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

impl List {
    pub(crate) fn list_sections(&mut self, cx: &mut Context<Self>) {
        let Self {
            sections, folded, ..
        } = self;
        sections.retain(|(word, _)| !folded.has(*word));
        for word in ORDER {
            if self.folded.has(word) || self.section(word).is_some() {
                continue;
            }
            let pages = Paged::new(
                move |reading, after| status_page(reading.host(), word, after),
                move |list: &mut List| {
                    let mut sections = list.sections.iter_mut();
                    let found = sections.find(|(held, _)| *held == word);
                    found.map(|(_, listing)| &mut listing.pages)
                },
                cx,
            );
            self.sections.push((word, Listing::new(pages)));
        }
    }

    pub(crate) fn count(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |list| &mut list.counts,
            |_, reading| read_counts(reading.host()),
            Self::count,
        );
    }

    pub(crate) fn is_folded(&self, section: Section) -> bool {
        match section {
            Section::Yours => self.yours_folded,
            Section::Of(word) => self.folded.has(word),
        }
    }

    pub(crate) fn fold(&mut self, section: Section, cx: &mut Context<Self>) {
        match section {
            Section::Yours => self.yours_folded = !self.yours_folded,
            Section::Of(word) => {
                self.folded.flip(word);
                self.list_sections(cx);
            }
        }
        cx.notify();
    }

    pub(crate) fn more_in(&mut self, section: Section, cx: &mut Context<Self>) {
        let listing = match section {
            Section::Yours => self.yours.as_mut(),
            Section::Of(word) => {
                let mut sections = self.sections.iter_mut();
                let found = sections.find(|(held, _)| *held == word);
                found.map(|(_, listing)| listing)
            }
        };
        if let Some(listing) = listing {
            listing.pages.more(cx);
        }
    }

    pub(crate) fn listing(&self, section: Section) -> Option<&Listing> {
        match section {
            Section::Yours => self.yours.as_ref(),
            Section::Of(word) => self.section(word),
        }
    }

    pub(crate) fn counted(&self, section: Section) -> Option<String> {
        match section {
            Section::Yours => {
                let yours = self.yours.as_ref();
                let yours = yours.filter(|yours| yours.pages.failed().is_none());
                yours.map(|yours| counted(&yours.pages))
            }
            Section::Of(word) => self.count_of(word).map(|count| count.to_string()),
        }
    }

    pub(crate) fn section(&self, word: Word) -> Option<&Listing> {
        let found = self.sections.iter().find(|(held, _)| *held == word);
        found.map(|(_, listing)| listing)
    }

    pub(crate) fn count_of(&self, word: Word) -> Option<u64> {
        let counts = self.counts.ready()?;
        let found = counts.iter().find(|(counted, _)| *counted == word);
        Some(found.map_or(0, |(_, count)| *count))
    }
}
