//! What became of one account's alerts on the sending node: which wait for their person to see them on
//! another device, and which went and to which phone, so the one before it gets them once that is gone.
use borsh::{BorshDeserialize, BorshSerialize};
use program::ProgramId;

use super::stream::{Due, owed};

/// An account's alerts and rings through one change of `record`: the ones that wait, and the ones that
/// went and are neither seen nor over.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Mark {
    pub record: ProgramId,
    pub through: u64,
    pub waiting: Vec<u64>,
    pub went: Vec<Went>,
}

/// One that went, and the order of the enrollment it went to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Went {
    pub change: u64,
    pub to: u64,
}

impl Mark {
    pub fn new(record: &str) -> Self {
        Self {
            record: record.to_owned(),
            through: 0,
            waiting: Vec::new(),
            went: Vec::new(),
        }
    }

    pub fn emptied(self) -> Self {
        Self {
            waiting: Vec::new(),
            went: Vec::new(),
            ..self
        }
    }

    pub fn emptied_through(self, passed: u64) -> Self {
        match self.through <= passed {
            true => self.emptied(),
            false => self,
        }
    }

    pub fn noted(
        &mut self,
        due: Vec<(u64, Due)>,
        another_received: Option<u64>,
    ) -> Vec<(u64, Due)> {
        let mut now = Vec::new();
        for (seq, due) in owed(due, self.through) {
            let goes = match &due {
                Due::Notice => self.goes_at_once(seq, another_received),
                Due::Ring { .. } => true,
                Due::Over { added, .. } => !self.no_more(*added),
            };
            if !matches!(due, Due::Over { .. }) {
                self.through = seq;
            }
            if goes {
                now.push((seq, due));
            }
        }
        now
    }

    fn goes_at_once(&mut self, alert: u64, another_received: Option<u64>) -> bool {
        let another_is_up = another_received.is_some_and(|received| received >= self.through);
        let waits = another_is_up || !self.waiting.is_empty();
        if waits {
            self.waiting.push(alert);
        }
        !waits
    }

    pub fn waited(&mut self, through: u64, another_received: Option<u64>) -> Vec<(u64, Due)> {
        let another_is_up = another_received.is_some_and(|received| received >= through);
        let (over, waiting): (Vec<u64>, Vec<u64>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|alert| !another_is_up || *alert <= through);
        self.waiting = waiting;
        over.into_iter().map(|alert| (alert, Due::Notice)).collect()
    }

    pub fn seen(&mut self, alert: u64) -> bool {
        let waited = self.no_more(alert);
        !waited && alert <= self.through
    }

    fn no_more(&mut self, change: u64) -> bool {
        let before = self.waiting.len();
        self.waiting.retain(|waiting| *waiting != change);
        self.went.retain(|went| went.change != change);
        self.waiting.len() < before
    }

    pub fn left_by_later_phones(&mut self, order: u64) -> Vec<u64> {
        let (left, went): (Vec<Went>, Vec<Went>) = std::mem::take(&mut self.went)
            .into_iter()
            .partition(|went| went.to > order);
        self.went = went;
        left.into_iter().map(|went| went.change).collect()
    }

    pub fn went_to(&mut self, to: u64, due: &[(u64, Due)]) {
        let notices = (due.iter()).filter(|(_, due)| !matches!(due, Due::Over { .. }));
        let went = notices.map(|(change, _)| Went {
            change: *change,
            to,
        });
        self.went.extend(went);
    }

    pub fn waits_since(&self, before: Option<&Mark>) -> Option<u64> {
        let newest = |mark: &Mark| mark.waiting.last().copied();
        let now = newest(self);
        now.filter(|_| now > before.and_then(newest))
    }
}

#[cfg(test)]
mod tests;
