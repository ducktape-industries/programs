//! What an app says of itself now, beside its name (`link_glances`): asked of its program while a
//! finger holds the sidebar, for the apps on Desk and those Resources shows on top.
use std::collections::BTreeSet;

use store::glance::{Glance, GlanceMark};
use view::Hsla;
use view::prelude::*;

use crate::Sidebar;
use crate::model::OpenItem;

const LINKS_TO_A_QUESTION: u64 = 1;

impl Sidebar {
    pub(crate) fn follow_glances(&mut self, cx: &mut Context<Self>) {
        let on_desk = (self.desk.rows.open.values())
            .filter(|row| row.is_an_app())
            .map(|row| row.program.as_str());
        let shown: BTreeSet<String> = (on_desk.chain(self.recent.programs()))
            .filter(|_| self.phone.held)
            .filter_map(|program| self.link(program, &[]))
            .collect();
        let chain = self.reader.chain.clone();
        (self.glances).show(&chain, shown, LINKS_TO_A_QUESTION, cx, |view| {
            &mut view.glances
        });
    }

    /// What an app on Desk says of itself now, and nothing for a row that names a thing in it.
    pub(crate) fn glance_on_desk(&self, row: &OpenItem) -> Option<&Glance> {
        self.glance_of(&row.program).filter(|_| row.is_an_app())
    }

    pub(crate) fn glance_of(&self, program: &str) -> Option<&Glance> {
        self.glances.answer(&self.link(program, &[])?)
    }
}

pub(crate) fn ink(mark: GlanceMark, theme: &Theme) -> Hsla {
    match mark {
        GlanceMark::Rests => theme.muted,
        GlanceMark::Works => theme.agent,
        GlanceMark::Due => theme.warning,
    }
}
