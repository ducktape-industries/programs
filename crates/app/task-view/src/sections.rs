//! The list's sections: what is under way, waiting and not started, what was finished in the last day,
//! and at its end the older ones, folded until a person asks for them; or, while a search is open, what
//! it found. What each is called, how many it holds, and the reads that fill it.
use std::rc::Rc;

use view::Paged;
use view::prelude::*;
use working_view::lists::Look;

use crate::Word;
use crate::list::{List, Listing};
use crate::read::{read_counts, status_page};
use crate::ui::count;

const FOLDED: &str = "list/folded/";

pub(crate) const OPEN: [Word; 3] = [Word::Active, Word::Waiting, Word::Todo];
pub(crate) const CLOSED: [Word; 2] = [Word::Done, Word::Cancelled];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Section {
    Of(Word),
    Finished,
    Found,
}

/// What stands beside the count of a section.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Beside {
    /// How many of those listed someone is at.
    AtWork {
        listed: Rc<[u32]>,
        goes_on: bool,
    },
    Count(u64),
    SomeAreYours,
    Nothing,
}

impl Section {
    pub(crate) fn named(self) -> &'static str {
        match self {
            Section::Of(Word::Active) => "active",
            Section::Of(Word::Waiting) => "waiting",
            Section::Of(Word::Todo) => "todo",
            Section::Of(Word::Done) => "done",
            Section::Of(Word::Cancelled) => "cancelled",
            Section::Finished => "finished",
            Section::Found => "found",
        }
    }

    pub(crate) fn more_id(self) -> &'static str {
        match self {
            Section::Of(Word::Active) => "more-active",
            Section::Of(Word::Waiting) => "more-waiting",
            Section::Of(Word::Todo) => "more-todo",
            Section::Of(Word::Done) => "more-done",
            Section::Of(Word::Cancelled) => "more-cancelled",
            Section::Finished => "more-finished",
            Section::Found => "more-found",
        }
    }

    pub(crate) fn said(self) -> &'static str {
        match self {
            Section::Of(Word::Active) => say!(under_way_in_text),
            Section::Of(Word::Waiting) => say!(waiting_in_text),
            Section::Of(Word::Todo) => say!(not_started_in_text),
            Section::Of(Word::Done) => say!(all_finished),
            Section::Of(Word::Cancelled) => say!(cancelled),
            Section::Finished => say!(finished_in_text),
            Section::Found => say!(found),
        }
    }

    pub(crate) fn says_nothing(self) -> &'static str {
        match self {
            Section::Of(Word::Active) => say!(nothing_is_under_way),
            Section::Of(Word::Waiting) => {
                say!(nothing_else_waits)
            }
            Section::Of(Word::Todo) => {
                say!(everything_is_started)
            }
            Section::Of(Word::Done) => {
                say!(nothing_is_finished_yet)
            }
            Section::Of(Word::Cancelled) => {
                say!(nothing_was_cancelled)
            }
            Section::Finished => say!(nothing_finished_in_last_24_hours),
            Section::Found => say!(no_task_holds_these_words),
        }
    }

    pub(crate) fn row_id(self, task: u32) -> String {
        match self {
            Section::Of(Word::Done | Word::Cancelled) => format!("older-{task}"),
            _ => format!("task-{task}"),
        }
    }
}

fn fold_key(word: Word) -> String {
    format!("{FOLDED}{}", Section::Of(word).named())
}

impl List {
    pub(crate) fn list_sections(&mut self, cx: &mut Context<Self>) {
        let Self {
            sections, unfolded, ..
        } = self;
        sections.retain(|(word, _)| OPEN.contains(word) || unfolded.contains(word));
        let listed = OPEN.iter().chain(&self.unfolded).copied();
        let unread: Vec<Word> = listed
            .filter(|word| self.section(*word).is_none())
            .collect();
        for word in unread {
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

    pub(crate) fn read_folds(&mut self, cx: &mut Context<Self>) {
        if !self.folded.is_empty() {
            self.folded.clear();
            cx.notify();
        }
        let keys = cx.store().list(FOLDED);
        self.reading_folds = Some(cx.land(keys, |list, keys, cx| {
            list.reading_folds = None;
            match keys {
                Ok(keys) if keys.is_empty() => {}
                Ok(keys) => {
                    for word in OPEN {
                        if keys.contains(&fold_key(word)) {
                            list.folded.entry(word).or_insert(true);
                        }
                    }
                    cx.notify();
                }
                Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {}
                Err(refused) => cx.host().log(format!("Tasks: folded sections: {refused}")),
            }
        }));
    }

    pub(crate) fn is_open(&self, word: Word) -> bool {
        match OPEN.contains(&word) {
            true => self.folded.get(&word) != Some(&true),
            false => self.unfolded.contains(&word),
        }
    }

    pub(crate) fn toggle(&mut self, word: Word, cx: &mut Context<Self>) {
        let fold = self.is_open(word);
        if OPEN.contains(&word) {
            self.folded.insert(word, fold);
            let key = fold_key(word);
            match fold {
                true => cx.store().set(&key, &true),
                false => cx.store().remove(&key),
            }
            return;
        }
        match fold {
            true => self.unfolded.retain(|open| *open != word),
            false => self.unfolded.push(word),
        }
        self.list_sections(cx);
    }

    /// What a listing that failed is asked again by: a page that did not come is read as the next is.
    pub(crate) fn read_again(&mut self, section: Section, cx: &mut Context<Self>) {
        match section {
            Section::Finished => self.read_the_day_again(cx),
            Section::Of(_) | Section::Found => self.more_in(section, cx),
        }
    }

    pub(crate) fn listing(&self, section: Section) -> Option<&Listing> {
        match section {
            Section::Of(word) => self.section(word),
            Section::Found => self.finding.as_ref()?.found.as_ref(),
            Section::Finished => None,
        }
    }

    pub(crate) fn more_in(&mut self, section: Section, cx: &mut Context<Self>) {
        let pages = match section {
            Section::Of(word) => {
                let mut sections = self.sections.iter_mut();
                let found = sections.find(|(held, _)| *held == word);
                found.map(|(_, listing)| &mut listing.pages)
            }
            Section::Found => {
                let finding = self.finding.as_mut();
                let found = finding.and_then(|finding| finding.found.as_mut());
                found.map(|found| &mut found.pages)
            }
            Section::Finished => return self.more_finished(cx),
        };
        if let Some(pages) = pages {
            pages.more(cx);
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

    pub(crate) fn count_in(&self, word: Word) -> Option<u64> {
        let count = self.count_of(word)?;
        let apart = match word {
            Word::Waiting => self.yours.tasks() as u64,
            _ => 0,
        };
        Some(count.saturating_sub(apart))
    }

    /// What stands beside the count of a section, but for how many someone is at.
    pub(crate) fn beside_the_count(&self, word: Word) -> Beside {
        match word {
            Word::Active => match self.section(word).map(|listing| &listing.pages) {
                Some(pages) => Beside::AtWork {
                    listed: pages.rows().iter().map(|row| row.id).collect(),
                    goes_on: pages.goes_on(),
                },
                None => Beside::Nothing,
            },
            Word::Waiting if self.yours.rows().len() > 0 => Beside::SomeAreYours,
            _ => Beside::Nothing,
        }
    }

    pub(crate) fn says_beside(&self, beside: &Beside, look: &Look) -> Option<String> {
        match beside {
            Beside::AtWork { listed, goes_on } => {
                let at_work = self.count_at_work(listed.clone());
                let count = count(at_work, *goes_on);
                let said = match look.sizes.touch || look.sizes.wide {
                    true => say!(count_being_worked_on_now, count),
                    false => say!(count_now, count),
                };
                (at_work > 0).then_some(said)
            }
            Beside::Count(count) => Some(design::grouped(*count)),
            Beside::SomeAreYours => Some(say!(for_something_else).to_owned()),
            Beside::Nothing => None,
        }
    }
}
