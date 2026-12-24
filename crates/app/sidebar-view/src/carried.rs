//! What the pointer holds and where it would land: one of Desk's rows among its section, or a line
//! or a folder of Workspace in the shared tree.
use hierarchy_contract::Child;
use view::design;
use view::prelude::*;

use crate::Sidebar;
use crate::menu::Target;
use crate::resources::{self, Line};
use crate::workspace::{self, Landing};

/// What the pointer holds: one of the user's rows, a group of them by its head, a resource to file
/// in the workspace, or a workspace folder to move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Holding {
    Row(String),
    Group(String),
    Resource(String),
    Folder(u64),
}

impl Holding {
    fn child(&self) -> Option<Child> {
        match self {
            Holding::Row(_) | Holding::Group(_) => None,
            Holding::Resource(address) => Some(Child::Entry(address.clone())),
            Holding::Folder(folder) => Some(Child::Folder(*folder)),
        }
    }
}

/// A place a held row would land in: by a line of Desk, or one in the workspace.
#[derive(PartialEq)]
enum Onto {
    Desk(String, design::Lands),
    Land(Landing),
}

impl design::Carries for Sidebar {
    type Row = String;

    fn carrying(&self) -> &design::Carrying<String> {
        &self.carrying
    }

    fn carrying_mut(&mut self) -> &mut design::Carrying<String> {
        &mut self.carrying
    }

    fn carries(&self, row: &String) -> bool {
        self.holding(row).is_some() & self.named_in_place(row).is_none()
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
                    let lands = workspace::lands_on_a_folder(share_down);
                    (!self.desk.rows.open[&key].favourite).then_some(lands)
                }
                None => self.desk.rows.lands(&key, over),
            },
            held => self.lands_in_the_tree(&held, over, share_down),
        };
        Some((over.clone(), lands?))
    }

    fn is_a_new_place(
        &self,
        row: &String,
        was: Option<&(String, design::Lands)>,
        to: &(String, design::Lands),
    ) -> bool {
        let place = |(over, lands): &(String, design::Lands)| self.new_place(row, over, *lands);
        let to = place(to);
        to.is_some() & (to != was.and_then(place))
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
        let on_desk = match &held {
            Holding::Row(key) => Some(match resources::desk_group(&carried.over) {
                Some(group) => self.desk.rows.placed_by_the_head(key, group, carried.lands),
                None => self.desk.rows.placed(key, &carried.over),
            }),
            Holding::Group(group) => {
                let onto = self.desk.rows.unit_of_line(&carried.over);
                onto.map(|onto| self.desk.rows.group_placed(group, onto))
            }
            Holding::Resource(_) | Holding::Folder(_) => None,
        };
        if let Some(writes) = on_desk {
            self.write(writes, cx);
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
                self.open_menu(target, Some(carried.at), window, cx);
            }
            false => self.landed(held, landing, cx),
        }
    }
}

impl Sidebar {
    fn new_place(&self, row: &str, over: &str, lands: design::Lands) -> Option<Onto> {
        let held = self.holding(row)?;
        let Some(child) = held.child() else {
            return Some(Onto::Desk(over.to_owned(), lands));
        };
        let landing = self.landing_on(&held, &self.line_of(over)?, lands)?;
        let place = self.settled(&child, &landing);
        let stands_there = self.stands(&child).as_ref() == Some(&place);
        (!stands_there).then_some(Onto::Land(place))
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
