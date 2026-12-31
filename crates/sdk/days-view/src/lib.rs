//! On which days a thing stands, for the screen of the thing: read from whatever keeps the network's
//! calendar and kept current (README).

#[macro_use(say)]
extern crate view as _;

use calendar_trait::{AccountNumber, Days, ask};
use view::prelude::*;

pub mod ui;
mod words;

/// What a view keeps of the days its open thing stands on.
#[derive(Default)]
pub struct OnDays {
    on: Reread<Option<Days>>,
    is_unfolded: bool,
}

impl OnDays {
    /// All that [`ui::lines`] draws from, for a view that draws only what moved.
    pub fn drawn_from(&self) -> (Option<Days>, bool) {
        (self.on().cloned(), self.is_unfolded)
    }

    /// Whether there are days to show, for a view that hears the time only while it needs it.
    pub fn has_days(&self) -> bool {
        self.on().is_some_and(|on| !on.days.is_empty())
    }

    fn on(&self) -> Option<&Days> {
        self.on.ready()?.as_ref()
    }
}

/// A view that keeps an [`OnDays`].
pub trait HasDays: View {
    fn on_days(&mut self) -> &mut OnDays;
}

/// Asks on which days the thing a `duck://` link opens stands, for `reader`.
pub fn read<V: HasDays>(
    view: &mut V,
    thing: String,
    reader: Option<AccountNumber>,
    cx: &mut Context<V>,
) {
    cx.stand(
        view,
        |view| &mut view.on_days().on,
        ask::On {
            things: vec![thing],
            reader,
        },
        |on| on.first()?.read(),
        |_, cx| cx.notify(),
    );
}

view::sentences!();

#[cfg(test)]
mod tests;
