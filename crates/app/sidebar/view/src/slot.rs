//! What the app's slot tells the sidebar, each as it told it last: the windows and their panes, the
//! programs on the rail, which of them have no door, what the views make, and each opening. It tells
//! whoever reads, so all of it stays when another account is seated, and new code goes on from what
//! the lists are drawn of.
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use view::methods::{
    Choices, Creatables, Hosted, Method, SlotPane, SlotRail, SlotRow, SlotWindows,
    WatchSlotCreatables, WatchSlotDoorless, WatchSlotRail, WatchSlotShowingFrom, WatchSlotTyped,
    WatchSlotUnread, WatchSlotWindows, refusal,
};
use view::prelude::*;
use view::stamped::Stamped;

use crate::Sidebar;

const SETTINGS: Words = Words::as_is("Settings");

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Slot {
    pub(crate) windows: Stamped<SlotWindows>,
    pub(crate) rail: Stamped<SlotRail>,
    #[serde(skip)]
    pub(crate) creatables: Creatables,
    #[serde(skip)]
    pub(crate) choices: Option<Choices>,
    #[serde(skip)]
    pub(crate) opens_tagged: bool,
    #[serde(skip)]
    pub(crate) asks_finders: bool,
    doorless: Stamped<BTreeSet<String>>,
}

impl Slot {
    /// The stamps of what says which programs are offered.
    pub(crate) fn offers(&self) -> [u64; 2] {
        [self.rail.stamp(), self.doorless.stamp()]
    }

    pub(crate) fn offered(&self) -> impl Iterator<Item = &SlotRow> {
        (self.rail.rows.iter()).filter(|row| shelved(row) & !self.doorless.contains(&row.program))
    }

    /// The groups the offered programs are in, in the rail's order.
    pub(crate) fn shelves(&self) -> Vec<&str> {
        let mut shelves = Vec::new();
        for name in self.offered().filter_map(|row| row.group.as_deref()) {
            if !shelves.contains(&name) {
                shelves.push(name);
            }
        }
        shelves
    }

    pub(crate) fn shelf_said<'a>(&'a self, name: &'a str) -> &'a str {
        let mut held = self
            .offered()
            .filter(|row| row.group.as_deref() == Some(name));
        let said = held.next().and_then(|row| row.group_said.as_deref());
        said.unwrap_or(name)
    }

    /// The view stands in the app's slot, and in no pane of its own.
    pub(crate) fn holds_this(&self) -> bool {
        self.windows.here != 0
    }

    pub(crate) fn panes(&self) -> impl Iterator<Item = &SlotPane> {
        (self.windows.windows.iter()).flat_map(|window| &window.panes)
    }

    pub(crate) fn on_rail(&self, program: &str) -> Option<&SlotRow> {
        (self.rail.rows.iter()).find(|row| row.program == program)
    }

    pub(crate) fn faceless(&self) -> BTreeSet<String> {
        (self.rail.rows.iter())
            .filter(|row| row.face.is_none())
            .map(|row| row.program.clone())
            .filter(|program| program != sidebar_contract::PROGRAM)
            .collect()
    }

    pub(crate) fn label(&self, program: &str) -> String {
        let row = self.on_rail(program);
        row.map_or_else(|| program.to_owned(), |row| row.label.clone())
    }
}

impl Sidebar {
    pub(crate) fn follow_slot(&mut self, cx: &mut Context<Self>) {
        cx.follow::<WatchSlotWindows>((), |view, windows, cx| {
            if let Some(windows) = told_or_logged(windows, "the slot's windows", cx) {
                moves(&mut view.slot.windows, windows, cx);
            }
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.land(
            async move { Ok::<_, Error>(hosted.await) },
            |view, hosted, cx| {
                let hosted = hosted.ok().flatten();
                let tags = |hosted: &Hosted| hosted.has(WatchSlotShowingFrom::KIND);
                view.slot.opens_tagged = hosted.as_ref().is_some_and(tags);
                let asks = |hosted: &Hosted| hosted.has(WatchSlotTyped::KIND);
                view.slot.asks_finders = hosted.as_ref().is_some_and(asks);
                view.phone.hears_pulls = hosted.as_ref().is_some_and(Hosted::pulls_down);
                cx.notify();
                view.follow_choices(hosted.as_ref(), cx);
            },
        )
        .detach();
        cx.follow::<WatchSlotShowingFrom>((), |view, opened, cx| {
            if let Some(opened) = told_or_logged(opened, "the slot's openings", cx) {
                view.opened(opened.showing, opened.origin.is_some(), cx);
            }
        })
        .detach();
        cx.follow::<WatchSlotUnread>((), |view, unread, cx| {
            if let Some(unread) = told_or_logged(unread, "the slot's unread items", cx) {
                match view.desk.rows.heard_unread(unread) {
                    true => cx.notify(),
                    false => view.walk_pressed(cx),
                }
            }
        })
        .detach();
        cx.follow::<WatchSlotDoorless>((), |view, doorless, cx| {
            if let Some(doorless) = told_or_logged(doorless, "the slot's doorless programs", cx) {
                let doorless = doorless.programs.into_iter().collect();
                moves(&mut view.slot.doorless, doorless, cx);
            }
        })
        .detach();
        cx.follow::<WatchSlotRail>((), |view, rail, cx| {
            let Some(rail) = told_or_logged(rail, "the slot's rail", cx) else {
                return;
            };
            let before = view.slot.faceless();
            moves(&mut view.slot.rail, rail, cx);
            view.name_apps_as_the_rail_does();
            if view.slot.faceless() != before {
                view.read_icons(cx);
            }
        })
        .detach();
        cx.follow::<WatchSlotCreatables>((), |view, creatables, cx| {
            if let Some(creatables) = told_or_logged(creatables, "what the slot's views make", cx) {
                view.slot.creatables = creatables;
                cx.notify();
            }
        })
        .detach();
    }
}

/// A host tells the whole of a thing again when it tells it at all, so what stands as it was told
/// before moves nothing here.
fn moves<T: PartialEq>(held: &mut Stamped<T>, told: T, cx: &mut Context<Sidebar>) {
    if **held != told {
        **held = told;
        cx.notify();
    }
}

pub(crate) fn told_or_logged<T>(
    told: Result<T, Error>,
    what: &str,
    cx: &Context<Sidebar>,
) -> Option<T> {
    match told {
        Ok(told) => Some(told),
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => None,
        Err(refused) => {
            cx.log_refused(what, &refused);
            None
        }
    }
}

fn shelved(row: &SlotRow) -> bool {
    row.program != sidebar_contract::PROGRAM && row.group.as_deref() != Some(&*SETTINGS)
}
