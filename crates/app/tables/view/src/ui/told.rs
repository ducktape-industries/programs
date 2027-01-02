//! What a row says where it stands without its columns: on a line under a finger and on a card. Which
//! column says what is settled once for all rows, so that a place means the same from one to the next, and
//! stays free where a row has nothing for it.
use tables_contract::sheet::Line as Worked;
use tables_contract::{Column, Kind};

use super::in_words;
use crate::{Tables, words};

pub(super) struct Slots<'v> {
    view: &'v Tables,
    name: Option<&'v Column>,
    /// The amount rows are compared by.
    pub(super) amount: Option<&'v Column>,
    /// What one of a few things a row is.
    pub(super) choice: Option<&'v Column>,
    pub(super) whose: Option<&'v Column>,
    pub(super) day: Option<&'v Column>,
    /// Every other one, but for what the head over the rows says already.
    pub(super) rest: Vec<&'v Column>,
}

impl<'v> Slots<'v> {
    pub(super) fn of(view: &'v Tables) -> Slots<'v> {
        let mut shown = view.open.shown().into_iter();
        let name = shown.next();
        let head = view.open.asks.now.headed_by();
        let head = head.filter(|(_, every)| every.is_none());
        let head = head.map(|(column, _)| column);
        let has_more = |column: &Column| matches!(column.kind, Kind::Date { .. });
        let mut rest: Vec<&Column> = shown
            .filter(|column| (Some(column.column) != head) | has_more(column))
            .collect();
        let mut takes = |is_it: &dyn Fn(&Column) -> bool| {
            let at = rest.iter().position(|column| is_it(column))?;
            Some(rest.remove(at))
        };
        let money = takes(&|column| matches!(column.kind, Kind::Money { .. }));
        let amount = money.or_else(|| takes(&words::stands_right));
        let choice = takes(&|column| column.kind == Kind::Choice);
        let whose = takes(&|column| column.kind == Kind::Person);
        let day = takes(&|column| matches!(column.kind, Kind::Date { .. }));
        Slots {
            view,
            name,
            amount,
            choice,
            whose,
            day,
            rest,
        }
    }

    pub(super) fn says(&self, column: Option<&Column>, worked: &Worked) -> String {
        let said = column.map(|column| in_words(self.view, column, &worked.settled(column.column)));
        said.unwrap_or_default()
    }

    pub(super) fn name(&self, row: u64, worked: &Worked) -> String {
        let name = self.says(self.name, worked);
        match name.trim().is_empty() {
            true => say!(row_number, row),
            false => name,
        }
    }

    /// A value after what its column is called, or nothing where the row has none.
    pub(super) fn named(&self, column: Option<&Column>, worked: &Worked) -> String {
        let said = self.says(column, worked);
        let column = column.filter(|_| !said.is_empty());
        let named = column.map(|column| say!(column_and_value, column = column.name.clone(), said));
        named.unwrap_or_default()
    }

    /// The columns that have no place of their own, those of a person and a day after the others.
    pub(super) fn others(&self) -> impl Iterator<Item = &'v Column> {
        let rest = self.rest.iter().copied();
        rest.chain(self.whose).chain(self.day)
    }

    /// All a row says, as it is read out.
    pub(super) fn aloud(&self, row: u64, worked: &Worked) -> String {
        let columns = [self.amount, self.choice].into_iter().flatten();
        let columns = columns.chain(self.others());
        let said = columns.map(|column| self.named(Some(column), worked));
        let said = std::iter::once(self.name(row, worked)).chain(said);
        let said: Vec<String> = said.filter(|said| !said.is_empty()).collect();
        said.join(", ")
    }
}
