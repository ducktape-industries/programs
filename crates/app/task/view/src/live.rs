//! The active tasks someone is actually at. The whole list counts them and its fitted root shows
//! them, even those beyond the first page of the list. Tool changes alone do not ask for the rows.
use std::cmp::Reverse;
use std::rc::Rc;

use view::prelude::*;

use crate::list::List;
use crate::read::read_numbered;
use crate::{Row, Word};

#[derive(Default)]
pub(crate) struct Live {
    tasks: Vec<u32>,
    pub(crate) rows: Reread<Vec<Rc<Row>>>,
    pub(crate) over: bool,
    pub(crate) pressed: bool,
}

impl Live {
    pub(crate) fn held(&self) -> bool {
        self.over || self.pressed
    }
}

impl List {
    pub(crate) fn is_summary(&self) -> bool {
        self.around.in_summary == Some(true)
    }

    pub(crate) fn live_refusal(&self) -> Option<&Error> {
        self.live
            .rows
            .failed()
            .or(self.live.rows.refused())
            .or(self.counts.failed())
            .or(self.counts.refused())
    }

    pub(crate) fn attend(&mut self, change: impl FnOnce(&mut Live), cx: &mut Context<Self>) {
        let before = self.live.held();
        change(&mut self.live);
        let held = self.live.held();
        if held != before {
            cx.notify();
        }
    }

    pub(crate) fn follow_live(&mut self, cx: &mut Context<Self>) {
        let tasks = self.hands().get().tasks();
        if self.around.in_summary.is_some() && self.live.tasks != tasks {
            self.live.tasks = tasks;
            self.live.rows = self.live.rows.set_aside();
            self.read_live(cx);
        }
    }

    pub(crate) fn read_live(&mut self, cx: &mut Context<Self>) {
        let tasks = self.live.tasks.clone();
        cx.reread(
            self,
            |list| &mut list.live.rows,
            move |_, reading| {
                let host = reading.host();
                async move {
                    let rows = read_numbered(host, tasks).await?;
                    let mut active: Vec<_> = rows
                        .into_values()
                        .filter(|row| row.status == Word::Active)
                        .collect();
                    active.sort_by_key(|row| Reverse((row.updated, row.id)));
                    Ok(active)
                }
            },
            Self::read_live,
        );
    }
}
