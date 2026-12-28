//! The figures that head the overview and an account's page, each as far as it was read. The
//! overview has the same four on a computer (`overview.rs`) and on a phone (`phone/pages.rs`).
use view::prelude::*;
use view::{Div, Stateful};

use crate::account::OpenAccount;
use crate::decode::grouped;
use crate::{Explorer, words};

pub(crate) struct Fact {
    pub(crate) key: &'static str,
    pub(crate) label: &'static str,
    pub(crate) value: Value,
    pub(crate) caption: Option<String>,
}

pub(crate) enum Value {
    Read(String),
    /// It is being read, which this says.
    ToCome(&'static str),
    /// Its read was refused, or this network has none.
    Unknown,
}

impl Value {
    fn of<T>(
        read: Option<T>,
        is_refused: bool,
        reads: &'static str,
        says: impl FnOnce(T) -> String,
    ) -> Self {
        match (read, is_refused) {
            (Some(read), _) => Self::Read(says(read)),
            (None, true) => Self::Unknown,
            (None, false) => Self::ToCome(reads),
        }
    }
}

impl Fact {
    fn draw(self, of: &str, ladder: &design::Ladder, theme: &Theme) -> AnyElement {
        let id = SharedString::from(format!("{of}-{}", self.key));
        let figure = |value: String| design::figure(id, self.label, value, ladder, theme);
        let figure = match self.value {
            Value::Read(value) => figure(value),
            Value::ToCome(reads) => figure(reads.to_owned()).waiting(),
            Value::Unknown => figure(words::NO_VALUE.to_owned()),
        };
        match self.caption {
            Some(caption) => figure.note(caption).into_any_element(),
            None => figure.into_any_element(),
        }
    }
}

pub(crate) fn figures(
    id: &'static str,
    facts: impl IntoIterator<Item = Fact>,
    ladder: &design::Ladder,
    theme: &Theme,
) -> Stateful<Div> {
    let cells = facts.into_iter().map(|fact| fact.draw(id, ladder, theme));
    design::section(theme)
        .id(id)
        .child(design::figures(cells.collect(), ladder))
}

impl Explorer {
    pub(crate) fn overview_facts(&self) -> [Fact; 4] {
        let reads = say!(reading_chain);
        let status = self.status.ready();
        let is_refused = self.status.failed().is_some();
        let is_to_come = status.is_none() & !is_refused;
        let to_come = |label: &str| is_to_come.then(|| label.to_owned());
        let left = self.epoch_left();
        let epoch = status.filter(|_| left.is_some());
        [
            Fact {
                key: "height",
                label: say!(height),
                value: Value::of(status, is_refused, reads, |status| grouped(status.height)),
                caption: status
                    .map(|status| words::block_every(status.block_time_ms))
                    .or_else(|| to_come(say!(block_time))),
            },
            Fact {
                key: "epoch",
                label: say!(epoch),
                value: Value::of(epoch, !is_to_come, reads, |status| grouped(status.epoch)),
                caption: left
                    .map(words::next_in)
                    .or_else(|| to_come(say!(next_epoch))),
            },
            Fact {
                key: "validators",
                label: say!(validators),
                value: Value::of(
                    self.validators.ready(),
                    self.validators.unread().is_some(),
                    reads,
                    |keys| grouped(keys.len() as u64),
                ),
                caption: None,
            },
            Fact {
                key: "accounts",
                label: say!(accounts),
                value: Value::of(
                    self.counts.all(),
                    self.counts.refused().is_some(),
                    reads,
                    grouped,
                ),
                caption: None,
            },
        ]
    }
}

impl OpenAccount {
    pub(crate) fn facts(&self, account: &identity_contract::Account) -> [Fact; 2] {
        [
            Fact {
                key: "transactions",
                label: say!(transactions),
                value: Value::of(
                    self.sent(),
                    !self.reads_used(),
                    say!(reading_activity),
                    grouped,
                ),
                caption: Some(say!(recorded).to_owned()),
            },
            Fact {
                key: "devices",
                label: say!(devices_heading),
                value: Value::Read(grouped(account.keys().len() as u64)),
                caption: None,
            },
        ]
    }
}
