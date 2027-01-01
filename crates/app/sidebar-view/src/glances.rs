//! What an app says of itself now, beside its name (`link_glances`): asked of its program while it is
//! drawn, for the apps Resources shows on top and, where a finger holds the sidebar, those on Desk.
use std::collections::BTreeSet;

use store::glance::{Glance, GlanceMark};
use view::Hsla;
use view::prelude::*;

use crate::model::OpenItem;
use crate::{Mode, Sidebar};

const LINKS_TO_A_QUESTION: u64 = 1;

impl Sidebar {
    pub(crate) fn follow_glances(&mut self, cx: &mut Context<Self>) {
        let on_desk = (self.desk.rows.open.values())
            .filter(|row| self.phone.held & row.is_an_app())
            .map(|row| row.program.as_str());
        let shows_apps = self.phone.held | (self.mode == Mode::Resources);
        let on_top = self.apps.on_top().filter(|_| shows_apps);
        let shown: BTreeSet<String> = (on_desk.chain(on_top))
            .filter_map(|program| self.link(program, &[]))
            .collect();
        self.show_glances(shown, cx);
    }

    pub(crate) fn show_glances(&mut self, shown: BTreeSet<String>, cx: &mut Context<Self>) {
        let chain = self.reader.chain.clone();
        (self.glances).show(&chain, shown, LINKS_TO_A_QUESTION, cx, |view| {
            &mut view.glances
        });
    }

    /// What an app on Desk says of itself now to a finger, and nothing for a row that names a thing in it.
    pub(crate) fn glance_on_desk(&self, row: &OpenItem) -> Option<&Glance> {
        let glance = self.glance_of(&row.program);
        glance.filter(|_| self.phone.held & row.is_an_app())
    }

    pub(crate) fn glance_of(&self, program: &str) -> Option<&Glance> {
        self.glances.answer(&self.link(program, &[])?)
    }
}

pub(crate) fn ink(mark: GlanceMark, theme: &Theme) -> Hsla {
    match mark {
        GlanceMark::Rests => theme.sidebar_muted,
        GlanceMark::Works => theme.highlight,
        GlanceMark::Due => theme.warning,
    }
}
