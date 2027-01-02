//! The presses each page has out. A press is over once its page was read again with what it did:
//! until then the page still shows what stood before it, so its button stays busy.
use std::collections::BTreeMap;

use crate::sealing::Act;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Sent {
    Guard,
    Unguard,
    Seal(Act),
}

/// How far a press is: a read that began before it landed shows nothing of it, whenever it answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Sent,
    Landed,
    Read,
}

/// One press a page, by the page's path.
#[derive(Default)]
pub(crate) struct Out(BTreeMap<String, (Sent, Step)>);

impl Out {
    pub(crate) fn on(&self, page: &str) -> Option<&Sent> {
        self.0.get(page).map(|(sent, _)| sent)
    }

    pub(crate) fn page_that_starts_a_folder(&self) -> Option<&str> {
        let starts = |sent: &Sent| matches!(sent, Sent::Seal(Act::Start(_)));
        let mut presses = self.0.iter();
        presses
            .find(|(_, (sent, _))| starts(sent))
            .map(|(page, _)| page.as_str())
    }

    pub(crate) fn sends(&mut self, page: &str, sent: Sent) {
        self.0.insert(page.to_owned(), (sent, Step::Sent));
    }

    pub(crate) fn lands(&mut self, page: &str) {
        self.steps(page, Step::Sent, Step::Landed);
    }

    pub(crate) fn begins_a_read(&mut self, page: &str) {
        self.steps(page, Step::Landed, Step::Read);
    }

    fn steps(&mut self, page: &str, from: Step, to: Step) {
        let press = self.0.get_mut(page);
        if let Some((_, step)) = press.filter(|(_, step)| *step == from) {
            *step = to;
        }
    }

    pub(crate) fn awaits_a_read(&self, page: &str) -> bool {
        matches!(self.0.get(page), Some((_, Step::Landed)))
    }

    pub(crate) fn ends_with_its_read(&mut self, page: &str) -> bool {
        let is_over = matches!(self.0.get(page), Some((_, Step::Read)));
        if is_over {
            self.ends(page);
        }
        is_over
    }

    pub(crate) fn ends(&mut self, page: &str) {
        self.0.remove(page);
    }
}
