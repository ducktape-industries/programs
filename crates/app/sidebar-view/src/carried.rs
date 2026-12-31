//! What the pointer or the keys hold and where it would land: one of Desk's rows among its section, or a line
//! or a folder of Workspace in the shared tree.
use std::collections::HashSet;

use hierarchy_trait::Child;
use view::design;
use view::prelude::*;

use crate::Sidebar;
use crate::menu::{At, Target};
use crate::model::Writes;
use crate::resources::{self, Line};
use crate::workspace::{Holder, Landing};

/// What is held: one of the user's rows, a group of them by its head, a resource to file
/// in the workspace, or a workspace folder to move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Holding {
    Row(String),
    Group(String),
    Resource(String),
    Folder(u64),
}

impl Holding {
    pub(crate) fn child(&self) -> Option<Child> {
        match self {
            Holding::Row(_) | Holding::Group(_) => None,
            Holding::Resource(address) => Some(Child::Resource(address.clone())),
            Holding::Folder(folder) => Some(Child::Folder(*folder)),
        }
    }
}

/// A place a held row would land in.
#[derive(PartialEq)]
pub struct Onto(Lands);

/// What it writes on Desk, or where it is in the workspace.
#[derive(PartialEq)]
enum Lands {
    Desk(Writes),
    Tree(Landing),
}

impl design::Carries for Sidebar {
    type Row = String;
    type Place = Onto;

    fn carrying(&self) -> &design::Carrying<String> {
        &self.carrying
    }

    fn carrying_mut(&mut self) -> &mut design::Carrying<String> {
        &mut self.carrying
    }

    fn carries(&self, row: &String) -> bool {
        self.holding(row).is_some() & self.named_in_place(row).is_none()
    }

    fn carried_of(&self, rows: &[String]) -> HashSet<String> {
        let in_the_tree = self.rows_in_the_tree();
        let is_held = |row: &&String| {
            let on_desk =
                self.desk.rows.open.contains_key(*row) | resources::desk_group(row).is_some();
            (on_desk | in_the_tree.contains_key(*row)) & self.named_in_place(row).is_none()
        };
        rows.iter().filter(is_held).cloned().collect()
    }

    fn lands(
        &self,
        row: &String,
        over: &String,
        share_down: f32,
    ) -> Option<(String, design::Lands)> {
        let lands = match self.holding(row)? {
            Holding::Group(group) => return self.desk.rows.group_lands(&group, over),
            Holding::Row(key) => match resources::desk_group(over) {
                Some(_) => {
                    let lands = design::Lands::on_a_holder(share_down);
                    (!self.desk.rows.open[&key].favourite).then_some(lands)
                }
                None => self.desk.rows.lands(&key, over),
            },
            held => self.lands_in_the_tree(&held, over, share_down),
        };
        Some((over.clone(), lands?))
    }

    fn new_place(&self, row: &String, (over, lands): &(String, design::Lands)) -> Option<Onto> {
        let held = self.holding(row)?;
        let Some(child) = held.child() else {
            let writes = self.on_desk(&held, over, *lands)?;
            return (!writes.is_empty()).then_some(Onto(Lands::Desk(writes)));
        };
        let landing = self.landing_on(&held, &self.line_of(over)?, *lands)?;
        let place = self.settled(&child, &landing);
        let stands_there = self.stands(&child).as_ref() == Some(&place);
        (!stands_there).then_some(Onto(Lands::Tree(place)))
    }

    fn is_open(&self, row: &String) -> bool {
        self.is_an_open_folder(row)
    }

    fn called(&self, row: &String) -> String {
        if let Some(item) = self.desk.rows.open.get(row) {
            return self.row_title(item);
        }
        match resources::desk_group(row) {
            Some(group) => group.to_owned(),
            None => self
                .line_of(row)
                .map_or_else(String::new, |line| line.name()),
        }
    }

    fn in_words(&self, row: &String, (over, lands): &(String, design::Lands)) -> String {
        let is_a_group = resources::desk_group(row).is_some();
        let holder = self.stands_in(over);
        if let (true, Some(group)) = (is_a_group, &holder) {
            return design::lands_by(group, *lands);
        }
        let name = self.called(over);
        if matches!(self.line_of(over), Some(Line::Head(..))) {
            return name;
        }
        let goes_first_inside = (*lands == design::Lands::Below) & self.stands_open(over);
        let at = match goes_first_inside & !is_a_group {
            true => say!(first_inside_name, name),
            false => design::lands_by(&name, *lands),
        };
        match holder {
            Some(holder) => say!(at_in_holder, at, holder),
            None => at,
        }
    }

    fn let_go(
        &mut self,
        carried: design::LetGo<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_preview(cx);
        let Some(held) = self.holding(&carried.row) else {
            return;
        };
        if let Some(writes) = self.on_desk(&held, &carried.over, carried.lands) {
            self.write(writes, cx);
            return;
        }
        let onto = (carried.over.clone(), carried.lands);
        let stands_there = design::Carries::new_place(self, &carried.row, &onto).is_none();
        if stands_there {
            return;
        }
        let over = self.line_of(&carried.over);
        let landing = over.and_then(|over| self.landing_on(&held, &over, carried.lands));
        let Some(landing) = landing else {
            return;
        };
        match self.leaves_kept(&held, &landing) {
            true => {
                let target = Target::Leaving(held, landing);
                self.open_menu(target, At::context(carried.at), window, cx);
            }
            false => self.landed(held, landing, cx),
        }
    }
}

impl Sidebar {
    fn on_desk(&self, held: &Holding, over: &str, lands: design::Lands) -> Option<Writes> {
        let rows = &self.desk.rows;
        match held {
            Holding::Row(key) => Some(match resources::desk_group(over) {
                Some(group) => rows.placed_by_the_head(key, group, lands),
                None => rows.placed(key, over),
            }),
            Holding::Group(group) => {
                let onto = rows.unit_of_line(over)?;
                Some(rows.group_placed(group, onto))
            }
            Holding::Resource(_) | Holding::Folder(_) => None,
        }
    }

    fn is_an_open_folder(&self, row: &str) -> bool {
        let folder = resources::folder_of(row).map(Holder::Folder);
        folder.is_some_and(|folder| self.is_unfolded(&folder))
    }

    fn stands_open(&self, row: &str) -> bool {
        let group = resources::desk_group(row);
        let is_open_group =
            group.is_some_and(|group| !self.desk.rows.folded_groups.contains(group));
        is_open_group | self.is_an_open_folder(row)
    }

    fn stands_in(&self, row: &str) -> Option<String> {
        if let Some(item) = self.desk.rows.open.get(row) {
            return item.shown_group().map(str::to_owned);
        }
        let lines = self.mode_lines();
        let at = lines.iter().position(|(_, line)| line.id() == row)?;
        let depth = lines[at].0;
        let over_it = lines[..at].iter().rev().find(|(above, _)| *above < depth);
        over_it.map(|(_, line)| line.name())
    }

    pub(crate) fn holding(&self, id: &str) -> Option<Holding> {
        let group = resources::desk_group(id);
        match (self.desk.rows.open.contains_key(id), group) {
            (true, _) => Some(Holding::Row(id.to_owned())),
            (false, Some(group)) => Some(Holding::Group(group.to_owned())),
            (false, None) => self.held_in_the_tree(id),
        }
    }

    pub(crate) fn line_of(&self, id: &str) -> Option<Line> {
        (self.mode_lines().into_iter())
            .map(|(_, line)| line)
            .find(|line| line.id() == id)
    }
}
