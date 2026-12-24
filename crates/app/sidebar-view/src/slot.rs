//! What the app's slot tells the sidebar, each as it told it last: the windows and their panes, the
//! programs on the rail, which of them answer lists and titles, what the views make, and each
//! opening. It tells whoever reads, so all of it stays when another account is seated.
use std::collections::BTreeSet;

use view::methods::{
    Choices, Creatables, Hosted, Method, SlotRail, SlotRow, SlotWindows, WatchSlotCreatables,
    WatchSlotDoorless, WatchSlotFolderListed, WatchSlotItemed, WatchSlotListed, WatchSlotRail,
    WatchSlotShowing, WatchSlotShowingFrom, WatchSlotTitled, WatchSlotUnread, WatchSlotWindows,
    refusal,
};
use view::prelude::*;

use crate::{SETTINGS_GROUP, Sidebar};

#[derive(Default)]
pub(crate) struct Slot {
    pub(crate) windows: SlotWindows,
    pub(crate) rail: SlotRail,
    pub(crate) titled: BTreeSet<String>,
    pub(crate) creatables: Creatables,
    pub(crate) choices: Option<Choices>,
    pub(crate) opens_tagged: bool,
    doorless: BTreeSet<String>,
    listed: BTreeSet<String>,
    folder_listed: BTreeSet<String>,
}

impl Slot {
    pub(crate) fn offered(&self) -> impl Iterator<Item = &SlotRow> {
        (self.rail.rows.iter()).filter(|row| shelved(row) & !self.doorless.contains(&row.program))
    }

    pub(crate) fn by_level(&self, program: &str) -> Option<bool> {
        match (
            self.folder_listed.contains(program),
            self.listed.contains(program),
        ) {
            (true, _) => Some(true),
            (false, true) => Some(false),
            (false, false) => None,
        }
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
            if let Some(windows) = told(windows, "the slot's windows", cx) {
                view.slot.windows = windows;
                cx.notify();
            }
        })
        .detach();
        let hosted = cx.host().hosted();
        cx.land(
            async move { Ok::<_, Error>(hosted.await) },
            |view, hosted, cx| {
                let hosted = hosted.ok().flatten();
                view.follow_choices(hosted.as_ref(), cx);
                view.follow_showing(hosted, cx);
            },
        )
        .detach();
        cx.follow::<WatchSlotUnread>((), |view, unread, cx| {
            if let Some(unread) = told(unread, "the slot's unread items", cx) {
                view.desk.rows.heard_unread(&unread);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchSlotListed>((), |view, listed, cx| {
            if let Some(listed) = told(listed, "the slot's listed programs", cx) {
                view.slot.listed = listed.programs.into_iter().collect();
                view.follow_ended_lists_again();
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchSlotFolderListed>((), |view, listed, cx| {
            if let Some(listed) = told(listed, "the slot's programs listed by level", cx) {
                view.slot.folder_listed = listed.programs.into_iter().collect();
                view.follow_ended_lists_again();
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchSlotTitled>((), |view, titled, cx| {
            if let Some(titled) = told(titled, "the slot's titled programs", cx) {
                view.slot.titled = titled.programs.into_iter().collect();
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchSlotItemed>((), |view, itemed, cx| {
            if let Some(itemed) = told(itemed, "the slot's itemed programs", cx) {
                view.desk.rows.heard_itemed(itemed.programs);
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchSlotDoorless>((), |view, doorless, cx| {
            if let Some(doorless) = told(doorless, "the slot's doorless programs", cx) {
                view.slot.doorless = doorless.programs.into_iter().collect();
                cx.notify();
            }
        })
        .detach();
        cx.follow::<WatchSlotRail>((), |view, rail, cx| {
            let Some(rail) = told(rail, "the slot's rail", cx) else {
                return;
            };
            let before = view.slot.faceless();
            view.slot.rail = rail;
            if view.slot.faceless() != before {
                view.read_icons(cx);
            }
            cx.notify();
        })
        .detach();
        cx.follow::<WatchSlotCreatables>((), |view, creatables, cx| {
            if let Some(creatables) = told(creatables, "what the slot's views make", cx) {
                view.slot.creatables = creatables;
                cx.notify();
            }
        })
        .detach();
    }

    fn follow_showing(&mut self, hosted: Option<Hosted>, cx: &mut Context<Self>) {
        let kind = WatchSlotShowingFrom::KIND;
        self.slot.opens_tagged = (hosted.as_ref()).is_some_and(|hosted| hosted.has(kind));
        let showing = match self.slot.opens_tagged {
            true => cx.follow::<WatchSlotShowingFrom>((), |view, opened, cx| {
                if let Some(opened) = told(opened, "the slot's openings", cx) {
                    view.opened(opened.showing, opened.origin.is_some(), cx);
                }
            }),
            false => cx.follow::<WatchSlotShowing>((), |view, opened, cx| {
                if let Some(opened) = told(opened, "the slot's openings", cx) {
                    view.opened(opened, false, cx);
                }
            }),
        };
        showing.detach();
    }
}

fn told<T>(told: Result<T, Error>, what: &str, cx: &Context<Sidebar>) -> Option<T> {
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
    row.program != sidebar_contract::PROGRAM && row.group.as_deref() != Some(SETTINGS_GROUP)
}
