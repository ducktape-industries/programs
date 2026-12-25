//! The people and agents at rest as one Tab stop: the arrows, Home and End take the keys from row to
//! row. The rows stand in the one column an agent goes up and down in, so each holds the keys itself.
use std::rc::Rc;

use view::prelude::*;
use view::{Div, Stateful};

use crate::Now;

/// The accounts at rest in the order they were last drawn, and the one Tab lands on.
#[derive(Default)]
pub(crate) struct Walk {
    held: Rc<[u64]>,
    met: Option<u64>,
}

pub(crate) fn row_id(account: u64) -> String {
    format!("now-{account}")
}

impl Walk {
    pub(crate) fn of(held: impl Iterator<Item = u64>, stood: Option<u64>) -> Self {
        let held: Rc<[u64]> = held.collect();
        let met = stood.filter(|stood| held.contains(stood));
        let met = met.or(held.first().copied());
        Self { held, met }
    }

    fn from(&self, account: u64, key: &str) -> Option<u64> {
        let at = self.held.iter().position(|held| *held == account)?;
        let to = match key {
            "up" => at.checked_sub(1)?,
            "down" => at + 1,
            "home" => 0,
            "end" => self.held.len() - 1,
            _ => return None,
        };
        self.held.get(to).copied()
    }

    pub(crate) fn is_met(&self, account: u64) -> bool {
        self.met == Some(account)
    }
}

/// A row the keys leave for another. A row is kept from an earlier drawing, so where they go is read
/// as they are pressed.
pub(crate) fn walks(
    account: u64,
    is_met: bool,
    row: Stateful<Div>,
    cx: &mut Context<Now>,
) -> Stateful<Div> {
    let goes = cx.listener(move |view: &mut Now, event: &KeyDownEvent, window, cx| {
        let key = &event.keystroke;
        let to = view.walk.from(account, key.key.as_str());
        if let Some(to) = to.filter(|_| !key.modifiers.modified()) {
            view.stood = Some(to);
            window.focus(row_id(to));
            cx.notify();
        }
    });
    row.focusable().tab_stop(is_met).on_key_down(goes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_stands_where_they_stood_or_first_and_goes_no_further_than_the_ends() {
        let walk = |stood| Walk::of([7, 18, 21].into_iter(), stood);
        assert_eq!(walk(Some(18)).met, Some(18));
        assert_eq!(walk(Some(99)).met, Some(7));
        assert_eq!(Walk::of(std::iter::empty(), Some(7)).met, None);
        let from = |account, key| walk(None).from(account, key);
        assert_eq!([from(7, "down"), from(21, "up")], [Some(18), Some(18)]);
        assert_eq!([from(7, "end"), from(21, "home")], [Some(21), Some(7)]);
        assert_eq!([from(7, "up"), from(21, "down")], [None, None]);
        assert_eq!(from(7, "enter"), None);
    }
}
