//! While Desk is read, one shape per entry last shown on this device. Each row comes with
//! the folder this device knew, before Workspace answers.
use std::collections::BTreeMap;

use borsh::{BorshDeserialize, BorshSerialize};
use files_sealed::settings::Abreast;
use serde::{Deserialize, Serialize};
use view::design::placeholder::{self, CAPTION, TITLE};
use view::design::{self, Ladder, space};
use view::prelude::*;
use view::{Div, Stateful};

use crate::phone::ROW_TILE;
use crate::workspace::address;
use crate::{Sidebar, fits, shape, words};

/// What Desk stood as on this device when nothing more was on its way: how many lines it held, and
/// the folder its rows named, by address.
#[derive(
    Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, BorshSerialize, BorshDeserialize,
)]
#[serde(default)]
pub(crate) struct Stood {
    lines: u32,
    pub(crate) folders: BTreeMap<String, String>,
}

impl Sidebar {
    fn desk_is_read(&self) -> bool {
        let is_settled = self.shared.settled() | self.reader.account.is_none();
        self.desk_ready() & is_settled
    }

    /// Whom Desk rests for goes to new code, so that a Desk nothing was on its way to isn't drawn as one
    /// being read until that code has read it too.
    pub(crate) fn settle_desk(&mut self, cx: &mut Context<Self>) {
        if !self.desk_is_read() {
            return;
        }
        let rests_for = (!self.desk_is_coming()).then(|| self.reader.whom());
        if self.desk.rests_for != rests_for {
            self.desk.rests_for = rests_for;
            cx.notify();
        }
    }

    /// Whether this code has yet to read a Desk that rested as the code before it drew it.
    pub(crate) fn desk_rested(&self) -> bool {
        let rests = self.desk.rests_for.as_ref() == Some(&self.reader.whom());
        rests & !self.desk_is_read()
    }

    /// Whether rows are on their way to Desk by themselves. What waits for another device of the
    /// account or for a copy of this one, or was refused, is not: a note says so.
    pub(crate) fn desk_is_coming(&self) -> bool {
        let is_yet_to_be_read = !self.desk_is_read();
        let is_yet_to_begin = self.files_here() & self.may_yet_begin();
        match self.shared.abreast() {
            Abreast::WaitsForAKey | Abreast::WaitsForACopy | Abreast::Refused => false,
            Abreast::Receiving | Abreast::TriesAgain if !self.shared.has_joined() => true,
            _ => is_yet_to_be_read | is_yet_to_begin,
        }
    }

    /// Whether Desk holds all it will: its account was told, for a session may name one later, and
    /// nothing is on its way to it or may yet begin it, from this window or from another.
    pub(crate) fn desk_is_all_there(&self) -> bool {
        let may_grow = self.desk_is_coming() | self.may_yet_begin();
        self.reader.account.is_some() & self.desk_is_the_readers() & !may_grow
    }

    /// Whether what stands on Desk is known: it is read, or this device knows what it stood as last.
    pub(crate) fn desk_is_known(&self) -> bool {
        self.desk_ready() | self.stood.is_some()
    }

    /// Whether Desk held no row when nothing more was on its way to it last, so it is drawn as empty and
    /// not as one being read.
    pub(crate) fn desk_stood_empty(&self) -> bool {
        self.stood.as_ref().is_some_and(|stood| stood.lines == 0)
    }

    pub(crate) fn rows_to_come(
        &self,
        ladder: &Ladder,
        theme: &Theme,
        cx: &App,
    ) -> Option<Stateful<Div>> {
        let fits = fits(cx);
        let lines = (self.stood.as_ref()).map_or(fits, |stood| stood.lines.min(fits));
        let comes = self.desk_is_coming() & !self.desk_rested() & (lines > 0);
        comes.then(|| {
            let rows = (0..lines).map(|_| row_to_come(ladder, theme));
            let shapes = div().flex().flex_col().children(rows);
            placeholder::region("desk-reading", words::READING, shapes)
        })
    }

    pub(crate) fn remember_what_desk_stood_as(&mut self, cx: &mut Context<Self>) {
        if !self.desk_is_all_there() {
            return;
        }
        let rows = self.desk.rows.shown();
        let folders = (rows.iter())
            .filter_map(|(_, item)| {
                let folder = self.nearest_folder(&item.program, &item.item)?;
                Some((address(&item.program, &item.item)?, folder))
            })
            .collect();
        let lines = self.desk.rows.lines(&rows).len() as u32;
        let stood = Stood { lines, folders };
        if self.stood.as_ref() != Some(&stood) {
            shape::keep_stood(&cx.store(), &stood);
            self.stood = Some(stood);
            cx.notify();
        }
    }
}

fn row_to_come(ladder: &Ladder, theme: &Theme) -> Div {
    let fill = theme.sidebar_raised;
    let title = placeholder::line(ladder.body, TITLE, fill);
    let row = div().flex().flex_none().items_center().px(space::SM);
    match ladder.touch {
        true => {
            let caption = placeholder::line(ladder.secondary, CAPTION, fill);
            row.min_h(ladder.row_tall)
                .gap(space::LG)
                .py(space::XS)
                .child(placeholder::bar(fill).size(ROW_TILE))
                .child(design::row_words(title).child(caption))
        }
        false => {
            let lead = design::lead(placeholder::bar(fill).size(ladder.icon_row));
            crate::resources::desk_lead(row, Some(lead), ladder)
                .min_h(crate::resources::desk_entry(ladder))
                .child(title.flex_1().min_w_0())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use view::testing::TestAppContext;

    use super::*;
    use crate::tests::{Tree, shared};

    fn shapes(cx: &TestAppContext) -> Option<usize> {
        let region = cx.find("desk-reading")?;
        Some(region.children()[0].children().len())
    }

    #[test]
    fn a_desk_that_is_read_holds_the_room_it_stood_in_last() {
        let mut cx = TestAppContext::new();
        cx.simulate_resize(300., 800.);
        shared(&cx, &Rc::new(Tree::default()));
        let view = cx.open::<Sidebar>();
        cx.run_until_parked();
        assert_eq!(shapes(&cx), None, "it was read, and holds no row");
        for (lines, room) in [(3, Some(3)), (0, None)] {
            cx.update(&view, |sidebar, _, cx| {
                sidebar.desk = Default::default();
                sidebar.stood = Some(Stood {
                    lines,
                    ..Stood::default()
                });
                cx.notify();
            });
            cx.run_until_parked();
            assert_eq!(shapes(&cx), room);
            if let Some(count) = room {
                let list = view::testing::laid::laid(cx.node("desk-reading"), cx.styles(), 300.);
                let height = list.place("desk-reading").unwrap().height();
                let entry = crate::resources::desk_entry(&design::POINTER);
                let one = f32::from(entry.to_pixels(cx.rem_size()));
                assert_eq!(height, (count as f32 * one).round());
                let row = &cx.node("desk-reading").children()[0].children()[0];
                let lead = &row.children()[0];
                let gap = cx.styles()[row.style().unwrap()].gap.width;
                let width = cx.styles()[lead.style().unwrap()].size.width;
                assert_eq!(gap, Some(space::XXS.into()));
                assert_eq!(width, Some(design::POINTER.icon_row.into()));
            }
        }
        cx.update(&view, |sidebar, _, cx| {
            sidebar.stood = None;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(shapes(&cx) > Some(10), "a Desk nobody saw here may be long");
        assert!(cx.find("desk-name").is_some(), "under its own name");
    }
}
