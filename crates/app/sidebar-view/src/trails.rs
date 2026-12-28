//! Where each item Desk or a pane shows sits in Workspace, from hierarchy's trails in one live
//! standing: a Desk row draws its nearest folder before its title, and the panes' title strips get
//! the whole trail of each (`slot.trails`), a folder by its name, an entry by its program's title
//! and an app by the rail's name for it.
use std::collections::{BTreeMap, BTreeSet};

use hierarchy_contract::Step;
use view::methods::{SlotTrails, TitleRead, Trail};
use view::prelude::*;

use crate::Sidebar;
use crate::model::names_an_app;
use crate::workspace::{address, resource};

/// hierarchy's answer, by the address asked: what it sits within, or none while Ungrouped.
pub(crate) type Answers = BTreeMap<String, Option<Vec<Step>>>;

impl Sidebar {
    fn trail_items(&self) -> BTreeSet<(String, String)> {
        let desk = (self.desk.rows.shown().into_iter())
            .map(|(_, item)| (item.program.clone(), item.item.clone()));
        let panes = (self.slot.panes()).map(|pane| (pane.program.clone(), pane.item.clone()));
        desk.chain(panes)
            .filter(|(_, item)| !names_an_app(item))
            .collect()
    }

    fn trails_ask(&self) -> Option<hierarchy_contract::ask::Trails> {
        let addresses: Vec<String> = (self.trail_items().iter())
            .filter_map(|(program, item)| address(program, item))
            .collect();
        (!addresses.is_empty()).then_some(hierarchy_contract::ask::Trails { addresses })
    }

    pub(crate) fn follow_trails(&mut self, cx: &mut Context<Self>) {
        match self.trails_ask() {
            Some(ask) => cx.stand(
                self,
                |view| &mut *view.trails,
                ask,
                |answers| answers.into_iter().collect(),
                |_, _| {},
            ),
            None => *self.trails = Reread::default(),
        }
    }

    pub(crate) fn follow_ungrouped(&mut self, cx: &mut Context<Self>) {
        let addresses: Vec<String> = (self.desk.rows.shown().into_iter())
            .filter(|(_, row)| !row.is_an_app())
            .filter_map(|(_, row)| address(&row.program, &row.item))
            .collect();
        if addresses.is_empty() {
            self.ungrouped_on_desk = Reread::default();
            return;
        }
        cx.stand(
            self,
            |view| &mut view.ungrouped_on_desk,
            hierarchy_contract::ask::IsUngrouped { addresses },
            |answers| {
                (answers.into_iter())
                    .filter_map(|(address, is_ungrouped)| is_ungrouped.then_some(address))
                    .collect()
            },
            |_, _| {},
        );
    }

    pub(crate) fn is_ungrouped_on_desk(&self, address: &str) -> bool {
        (self.ungrouped_on_desk.ready()).is_some_and(|ungrouped| ungrouped.contains(address))
    }

    /// The names of what an item sits within, outermost first; none while it is Ungrouped, at the
    /// top, or while one of them is not read yet.
    pub(crate) fn within(&self, program: &str, item: &str) -> Vec<String> {
        let Some(at) = address(program, item) else {
            return Vec::new();
        };
        let steps = (self.trails.ready())
            .and_then(|answers| answers.get(&at))
            .and_then(Option::as_deref)
            .unwrap_or_default();
        let is_read = |step: &Step| match step_in_a_program(step) {
            Some((program, item)) => self.entry_title(&program, &item) != TitleRead::Unread,
            None => true,
        };
        if !steps.iter().all(is_read) {
            return Vec::new();
        }
        steps
            .iter()
            .filter_map(|step| self.step_name(step))
            .collect()
    }

    /// The folder an item sits in, as it was told last on this device until it is told here.
    pub(crate) fn nearest_folder(&self, program: &str, item: &str) -> Option<String> {
        let at = address(program, item)?;
        let Some(told) = self.trails.ready().and_then(|answers| answers.get(&at)) else {
            return self.stood.as_ref()?.folders.get(&at).cloned();
        };
        (told.iter().flatten().rev()).find_map(|step| match step {
            Step::Folder { name, .. } => Some(name.clone()),
            Step::Entry(_) => None,
        })
    }

    fn step_name(&self, step: &Step) -> Option<String> {
        if let Step::Folder { name, .. } = step {
            return Some(name.clone());
        }
        let (program, item) = step_in_a_program(step)?;
        match self.entry_title(&program, &item) {
            TitleRead::Titled(title) | TitleRead::TitledOnlyHere(title) => Some(title),
            TitleRead::Unread | TitleRead::Untitled => None,
        }
    }

    /// The entries the trails read name, so their programs title them.
    pub(crate) fn trail_entries(&self) -> Vec<(String, String)> {
        let answers = self.trails.ready().into_iter();
        (answers.flat_map(|answers| answers.values().flatten().flatten()))
            .filter_map(step_in_a_program)
            .collect()
    }

    pub(crate) fn trails_read(&self) -> SlotTrails {
        let rows = (self.trail_items().into_iter())
            .map(|(program, item)| Trail {
                within: self.within(&program, &item),
                program,
                item,
            })
            .filter(|trail| !trail.within.is_empty())
            .collect();
        SlotTrails { rows }
    }
}

fn step_in_a_program(step: &Step) -> Option<(String, String)> {
    match step {
        Step::Entry(address) => resource(address),
        Step::Folder { .. } => None,
    }
}
