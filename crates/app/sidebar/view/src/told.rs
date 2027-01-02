//! What the sidebar tells a screen reader by itself, wherever in it the person is: a refused change,
//! where Tidy stands, what Desk says of itself and the row that is moved by keys.
use view::design::{self, Said};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Sidebar;

#[derive(Default)]
pub(crate) struct Told {
    refused: design::Told,
    tidy: design::Told,
    notes: design::Told,
}

impl Sidebar {
    pub(crate) fn tells(&self, cx: &App) -> [Stateful<Div>; 4] {
        let refused = self.workspace.refused.first();
        let refused = refused.map(|refused| Said::alert(refused.says.clone()));
        let tidy = self.tidy_says().map(|says| Said::polite(says.told()));
        let notes: Vec<String> = self.notes().map(|note| note.words()).collect();
        let notes = (!notes.is_empty()).then(|| Said::polite(notes.join(" ")));
        let told = &self.told;
        [
            told.refused.tells("sidebar-refused", refused, cx),
            told.tidy.tells("sidebar-tidy", tidy, cx),
            told.notes.tells("sidebar-notes", notes, cx),
            design::carried_said(self, cx),
        ]
    }
}
