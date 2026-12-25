//! Where each item Desk or a pane shows sits in Workspace, from hierarchy's trails in one live
//! standing: a Desk row draws its nearest folder before its title, and a pane's title strip gets
//! the whole trail (`slot.trails`), a folder by its name, an entry by its program's title
//! and an app by the rail's name for it.
use std::collections::{BTreeMap, BTreeSet};

use hierarchy_contract::Step;
use view::methods::{SlotTrails, Trail};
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
        let panes = (self.slot.windows.windows.iter())
            .flat_map(|window| &window.panes)
            .map(|pane| (pane.program.clone(), pane.item.clone()));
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

    /// The names of what an item sits within, outermost first; none while it is Ungrouped, at the
    /// top, or not read yet.
    pub(crate) fn within(&self, program: &str, item: &str) -> Vec<String> {
        let Some(at) = address(program, item) else {
            return Vec::new();
        };
        let steps = (self.trails.ready())
            .and_then(|answers| answers.get(&at))
            .and_then(Option::as_ref);
        (steps.into_iter().flatten())
            .map(|step| self.step_name(step))
            .collect()
    }

    pub(crate) fn nearest_folder(&self, program: &str, item: &str) -> Option<String> {
        let at = address(program, item)?;
        let steps = self.trails.ready()?.get(&at)?.as_ref()?;
        (steps.iter().rev()).find_map(|step| match step {
            Step::Folder { name, .. } => Some(name.clone()),
            Step::Entry(_) => None,
        })
    }

    fn step_name(&self, step: &Step) -> String {
        match step {
            Step::Folder { name, .. } => name.clone(),
            Step::Entry(address) => match resource(address) {
                Some((program, item)) => self.entry_title(&program, &item),
                None => address.clone(),
            },
        }
    }

    /// The entries the trails read name, so their programs title them.
    pub(crate) fn trail_entries(&self) -> Vec<(String, String)> {
        let answers = self.trails.ready().into_iter();
        (answers.flat_map(|answers| answers.values().flatten().flatten()))
            .filter_map(|step| match step {
                Step::Entry(address) => resource(address),
                Step::Folder { .. } => None,
            })
            .collect()
    }

    pub(crate) fn trails_of_panes(&self) -> SlotTrails {
        let shown: BTreeSet<(&str, &str)> = (self.slot.windows.windows.iter())
            .flat_map(|window| &window.panes)
            .map(|pane| (pane.program.as_str(), pane.item.as_str()))
            .collect();
        let rows = (shown.into_iter())
            .map(|(program, item)| Trail {
                program: program.to_owned(),
                item: item.to_owned(),
                within: self.within(program, item),
            })
            .filter(|trail| !trail.within.is_empty())
            .collect();
        SlotTrails { rows }
    }
}
