//! Where each item Desk or a pane shows sits in Workspace, from hierarchy's trails in one live
//! standing: a Desk row draws its nearest folder before its title, and a pane's title strip gets
//! the whole trail (`slot.trails`), a folder by its name and an entry by its program's title.
use std::collections::{BTreeMap, BTreeSet};

use hierarchy_contract::Step;
use view::methods::{SetSlotTrails, SlotTrails, Trail};
use view::prelude::*;

use crate::Sidebar;
use crate::workspace::{address, resource};

/// hierarchy's answer, by the address asked: what it sits within, or none while Ungrouped.
pub(crate) type Answers = BTreeMap<String, Option<Vec<Step>>>;

impl Sidebar {
    fn trail_items(&self) -> BTreeSet<(String, String)> {
        let desk = (self.rows.shown().into_iter())
            .map(|(_, item)| (item.program.clone(), item.item.clone()));
        let panes = (self.windows.windows.iter())
            .flat_map(|window| &window.panes)
            .map(|pane| (pane.program.clone(), pane.item.clone()));
        desk.chain(panes)
            .filter(|(_, item)| !item.is_empty())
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
            Some(ask) => cx.live_then(
                self,
                |view| &mut view.trails,
                ask,
                |answers| Some(answers.into_iter().collect()),
                |view, cx| view.read_trails(cx),
                |view, cx| view.trails_landed(cx),
            ),
            None => self.trails = Live::default(),
        }
        self.hand_trails(cx);
    }

    fn read_trails(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.trails_ask() else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut *view.trails,
            move |_, cx| {
                let host = cx.host().clone();
                async move {
                    let answers = host.query(ask).await?;
                    Ok(answers.into_iter().collect())
                }
            },
            |view, cx| view.read_trails(cx),
            |view, cx| view.trails_landed(cx),
        );
    }

    fn trails_landed(&mut self, cx: &mut Context<Self>) {
        self.ask_titles(cx);
        self.hand_trails(cx);
        cx.notify();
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
                Some(named) => (self.entry_titles.get(&named).cloned()).unwrap_or(named.1),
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

    pub(crate) fn hand_trails(&self, cx: &mut Context<Self>) {
        let shown: BTreeSet<(&str, &str)> = (self.windows.windows.iter())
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
        cx.host().notify::<SetSlotTrails>(SlotTrails { rows });
    }
}
