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
            Section::Of(Word::Active) => says!("under way", "진행 중"),
            Section::Of(Word::Waiting) => says!("waiting", "기다리는 중"),
            Section::Of(Word::Todo) => says!("not started", "시작 전"),
            Section::Of(Word::Done) => says!("All finished", "완료한 일 전체"),
            Section::Of(Word::Cancelled) => says!("Cancelled", "취소됨"),
            Section::Finished => says!("finished", "완료"),
            Section::Found => says!("found", "할 일 검색 결과"),
        }
    }

    pub(crate) fn says_nothing(self) -> &'static str {
        match self {
            Section::Of(Word::Active) => says!("Nothing is under way.", "진행 중인 일이 없습니다."),
            Section::Of(Word::Waiting) => {
                says!("Nothing else waits.", "그 밖에 대기 중인 일은 없습니다.")
            }
            Section::Of(Word::Todo) => {
                says!("Everything is started.", "시작하지 않은 일이 없습니다.")
            }
            Section::Of(Word::Done) => {
                says!("Nothing is finished yet.", "아직 완료한 일이 없습니다.")
            }
            Section::Of(Word::Cancelled) => {
                says!("Nothing was cancelled.", "취소한 일이 없습니다.")
            }
            Section::Finished => says!(
                "Nothing finished in the last 24 hours.",
                "최근 24시간 동안 완료한 일이 없습니다."
            ),
            Section::Found => says!("No task holds these words.", "일치하는 할 일이 없습니다."),
        }
    }

    pub(crate) fn row_id(self, task: u32) -> String {
        match self {
            Section::Of(Word::Done | Word::Cancelled) => format!("older-{task}"),
            _ => format!("task-{task}"),
        }
    }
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

    pub(crate) fn unfold(&mut self, word: Word, cx: &mut Context<Self>) {
        match self.unfolded.contains(&word) {
            true => self.unfolded.retain(|open| *open != word),
            false => self.unfolded.push(word),
        }
        self.list_sections(cx);
        cx.notify();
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
            Word::Waiting => self.yours.rows().len() as u64,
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
                    true => says!(
                        format!("{count} being worked on now"),
                        format!("지금 {count}개 작업 중")
                    ),
                    false => says!(format!("{count} now"), format!("지금 {count}개")),
                };
                (at_work > 0).then_some(said)
            }
            Beside::SomeAreYours => {
                Some(says!("for something else", "내 답을 기다리는 일 제외").to_owned())
            }
            Beside::Nothing => None,
        }
    }
}
