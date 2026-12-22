//! The list's sections: one per status in the order the list shows them, each open or folded,
//! an open one reading its status newest first a page at a time, and how many tasks each holds.
use serde::{Deserialize, Serialize};
use view::Paged;
use view::prelude::*;

use crate::read::{numbered, read_counts, status_page};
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
            let ask = move |after| status_page(host.clone(), word, after);
            let pages = Listed::newest_first(
                ask,
                |row: &Row| row.id,
                move |view: &mut Tasks| view.section_pages(word),
                cx,
            );
            self.sections.push((word, pages));
        }
        self.reread_counts(cx);
    }

    pub(crate) fn reread_sections(&mut self, cx: &mut Context<Self>) {
        for (_, pages) in &mut self.sections {
            pages.reread(cx);
        }
        if let Some(yours) = &mut self.yours {
            yours.reread(cx);
        }
        self.reread_counts(cx);
    }

    pub(crate) fn tasks_written(&mut self, tasks: Vec<u32>, cx: &mut Context<Self>) {
        let host = cx.host();
        cx.spawn(async move |view, cx| {
            let read = numbered(host, tasks.clone()).await;
            let _ = view.update(cx, |view, cx| view.tasks_landed(&tasks, read, cx));
        })
        .detach();
    }

    fn tasks_landed(
        &mut self,
        tasks: &[u32],
        read: Result<Vec<Row>, Error>,
        cx: &mut Context<Self>,
    ) {
        let rows = match read {
            Ok(rows) => rows,
            Err(refused) => return cx.log_refused("the tasks a block wrote", &refused),
        };
        for id in tasks.iter().copied() {
            let row = rows.iter().find(|row| row.id == id);
            for (word, pages) in &mut self.sections {
                let here = row.filter(|row| row.status == *word).cloned();
                pages.put(|held| held.id == id, here, cx);
            }
            if let Some(yours) = &mut self.yours {
                let mine = row.filter(|row| row.awaits(self.account)).cloned();
                yours.put(|held| held.id == id, mine, cx);
            }
        }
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
        if let Some(pages) = self.section_pages(word) {
            let held = pages.rows().len();
            pages.show(held..held + 1, cx);
        }
    }

    fn section_pages(&mut self, word: Word) -> Option<&mut Paged<Row, Tasks>> {
        let found = self.sections.iter_mut().find(|(held, _)| *held == word);
        found.map(|(_, pages)| pages.pages_mut())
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
