//! What is over the lines, one at a time: the menu a line, a head or a button opened, the name
//! being written or what Tidy asks, and what each offer of a menu does.
use hierarchy_contract::{Filing, Op, Parent, Spot as Place};
use view::methods::{Created, SlotCreate};
use view::prelude::*;
use view::{Point, TextField};

use crate::asking::Ask;
use crate::carried::Holding;
use crate::groups::{self, Way};
use crate::model::{Rows, Writes};
use crate::resources::{self, Picked};
use crate::workspace::{self, Held, Holder, Landing};
use crate::{DESK, LIST, MENU, NAMING, Sidebar, Spot};

#[derive(Default)]
pub(crate) enum Over {
    #[default]
    Nothing,
    Menu(Menu),
    Naming(Writing),
    Asking(Ask),
}

impl Over {
    pub(crate) fn menu(&self) -> Option<&Menu> {
        match self {
            Over::Menu(menu) => Some(menu),
            Over::Nothing | Over::Naming(_) | Over::Asking(_) => None,
        }
    }

    pub(crate) fn menu_mut(&mut self) -> Option<&mut Menu> {
        match self {
            Over::Menu(menu) => Some(menu),
            Over::Nothing | Over::Naming(_) | Over::Asking(_) => None,
        }
    }

    pub(crate) fn naming(&self) -> Option<&Writing> {
        match self {
            Over::Naming(writing) => Some(writing),
            Over::Nothing | Over::Menu(_) | Over::Asking(_) => None,
        }
    }

    pub(crate) fn asking(&self) -> Option<&Ask> {
        match self {
            Over::Asking(ask) => Some(ask),
            Over::Nothing | Over::Menu(_) | Over::Naming(_) => None,
        }
    }

    pub(crate) fn asking_mut(&mut self) -> Option<&mut Ask> {
        match self {
            Over::Asking(ask) => Some(ask),
            Over::Nothing | Over::Menu(_) | Over::Naming(_) => None,
        }
    }

    pub(crate) fn close_ask(&mut self) {
        if self.asking().is_some() {
            *self = Over::Nothing;
        }
    }

    pub(crate) fn close_menu_or_ask(&mut self) {
        self.close_menu();
        self.close_ask();
    }

    pub(crate) fn close_menu(&mut self) -> Option<Menu> {
        match std::mem::take(self) {
            Over::Menu(menu) => Some(menu),
            other => {
                *self = other;
                None
            }
        }
    }

    fn close_naming(&mut self) -> Option<Writing> {
        match std::mem::take(self) {
            Over::Naming(writing) => Some(writing),
            other => {
                *self = other;
                None
            }
        }
    }
}

/// The open menu: what it was opened on, where it shows once that is known, and its active item.
pub(crate) struct Menu {
    pub(crate) target: Target,
    pub(crate) at: Option<Point<Pixels>>,
    pub(crate) active: usize,
}

/// What a menu is opened on: a workspace folder (none for the + menu), an item's line, a row of
/// Desk, a group's head there, the groups a row of Desk may go in, or a line let go out of a
/// Personal Workspace with where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Folder(Option<u64>),
    Item(Picked),
    Row(Picked),
    Group(String),
    Into { row: Picked, groups: Vec<String> },
    Leaving(Holding, Landing),
}

impl Target {
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Target::Folder(Some(_)) => "Folder",
            Target::Folder(None) => "New",
            Target::Item(_) | Target::Row(_) => "Item",
            Target::Group(_) => "Group",
            Target::Into { .. } => "Put in a group",
            Target::Leaving(..) => "Leave Personal Workspace",
        }
    }

    fn list(&self) -> &'static str {
        match self {
            Target::Row(_) | Target::Group(_) | Target::Into { .. } => DESK,
            Target::Folder(_) | Target::Item(_) | Target::Leaving(..) => LIST,
        }
    }
}

/// What a menu offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Offer {
    NewFolder,
    NewKept,
    New(usize),
    Rename,
    Describe,
    Delete,
    Desk,
    Star,
    File,
    Leave,
    Stay,
    Move(Way),
    Groups,
    NewGroup,
    Into(usize),
    Out,
}

/// What a name being written is for: a new folder under a folder or the top, a new Personal
/// Workspace at the top, a folder's new name or description, a Desk group's new name, or the group
/// a row of Desk starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Naming {
    NewFolder(Option<u64>),
    NewKept,
    Rename(u64),
    Describe(u64),
    Group(String),
    NewGroup(String),
}

impl Naming {
    pub(crate) fn line(&self) -> Option<String> {
        match self {
            Naming::Rename(folder) | Naming::Describe(folder) => {
                Some(resources::folder_id(*folder))
            }
            Naming::Group(group) => Some(resources::desk_group_id(group)),
            Naming::NewFolder(_) | Naming::NewKept | Naming::NewGroup(_) => None,
        }
    }

    fn list(&self) -> &'static str {
        match self {
            Naming::Group(_) | Naming::NewGroup(_) => DESK,
            Naming::NewFolder(_) | Naming::NewKept | Naming::Rename(_) | Naming::Describe(_) => {
                LIST
            }
        }
    }
}

/// The name being written and the field it is written in.
pub(crate) struct Writing {
    pub(crate) naming: Naming,
    pub(crate) field: TextField,
}

impl Writing {
    pub(crate) fn new_in(&self, holder: &Holder) -> bool {
        match (&self.naming, holder) {
            (Naming::NewFolder(None), Holder::Top) => true,
            (Naming::NewKept, Holder::Top) => true,
            (Naming::NewFolder(Some(parent)), Holder::Folder(folder)) => parent == folder,
            _ => false,
        }
    }
}

impl Sidebar {
    pub(crate) fn open_menu(
        &mut self,
        target: Target,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if at.is_some() {
            window.focus(MENU);
        }
        self.close_preview(cx);
        self.over = Over::Menu(Menu {
            target,
            at,
            active: 0,
        });
        cx.notify();
    }

    pub(crate) fn place_menu(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(menu) = self.over.menu_mut().filter(|menu| menu.at.is_none()) {
            menu.at = Some(bounds.bottom_left());
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn move_in_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = self.over.menu_mut() {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn step_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.over.asking().is_some() {
            true => self.step_out_of_the_ask(window, cx),
            false => self.close_menu(window, cx),
        }
    }

    pub(crate) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.over.close_menu() {
            self.focus_list(menu.target.list(), window);
            cx.notify();
        }
    }

    pub(crate) fn focus_list(&self, list: &'static str, window: &mut Window) {
        let drawn = match list {
            DESK => !self.phone.held,
            _ => self.draws_the_list(),
        };
        if drawn {
            window.focus(list);
        }
    }

    pub(crate) fn group_of(&self, row: &Picked) -> Option<&str> {
        let key = self.desk.rows.key(&row.program, &row.item);
        self.desk.rows.open.get(&key)?.shown_group()
    }

    pub(crate) fn offers(&self, menu: &Menu) -> Vec<Offer> {
        let item = match &menu.target {
            Target::Folder(folder) => {
                let kept = folder.is_none().then_some(Offer::NewKept);
                let made = (0..self.slot.creatables.rows.len()).map(Offer::New);
                let mut offers: Vec<Offer> = (std::iter::once(Offer::NewFolder).chain(kept))
                    .chain(made)
                    .collect();
                if folder.is_some() {
                    offers.extend([Offer::Rename, Offer::Describe, Offer::Delete]);
                }
                return offers;
            }
            Target::Item(item) | Target::Row(item) => item,
            Target::Group(group) => {
                let moves = ([Way::Up, Way::Down].into_iter())
                    .filter(|way| self.desk.rows.unit_beside(group, *way).is_some())
                    .map(Offer::Move);
                return (std::iter::once(Offer::Rename).chain(moves))
                    .chain([Offer::Delete])
                    .collect();
            }
            Target::Into { row, groups } => {
                let out = self.group_of(row).is_some().then_some(Offer::Out);
                return (std::iter::once(Offer::NewGroup))
                    .chain((0..groups.len()).map(Offer::Into))
                    .chain(out)
                    .collect();
            }
            Target::Leaving(..) => return vec![Offer::Leave, Offer::Stay],
        };
        let held =
            (self.desk.rows.open).contains_key(&self.desk.rows.key(&item.program, &item.item));
        let desk = (!held).then_some(Offer::Desk);
        let files = self.ungrouped_here(item).then_some(Offer::File);
        let stands_loose = matches!(menu.target, Target::Row(_))
            & !self.desk.rows.is_starred(&item.program, &item.item);
        let groups = stands_loose.then_some(Offer::Groups);
        (desk.into_iter().chain(groups).chain(files))
            .chain([Offer::Star])
            .collect()
    }

    pub(crate) fn run_offer(&mut self, offer: Offer, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.over.close_menu() else {
            return;
        };
        let list = menu.target.list();
        match (offer, menu.target) {
            (Offer::NewFolder, Target::Folder(parent)) => {
                if let Some(parent) = parent {
                    self.fold_held(Holder::Folder(parent), true, cx);
                }
                self.show_workspace(cx);
                self.start_naming(Naming::NewFolder(parent), String::new(), window, cx);
            }
            (Offer::NewKept, Target::Folder(None)) => {
                self.show_workspace(cx);
                self.start_naming(Naming::NewKept, String::new(), window, cx);
            }
            (Offer::New(at), Target::Folder(folder)) => {
                self.create(at, folder, cx);
                self.focus_list(list, window);
            }
            (Offer::Rename, Target::Folder(Some(folder))) => {
                let name = self.folder_row(folder).map(|row| row.name.clone());
                let name = name.unwrap_or_default();
                self.start_naming(Naming::Rename(folder), name, window, cx);
            }
            (Offer::Describe, Target::Folder(Some(folder))) => {
                let said = self.folder_row(folder).map(|row| row.description.clone());
                let said = said.unwrap_or_default();
                self.start_naming(Naming::Describe(folder), said, window, cx);
            }
            (Offer::Delete, Target::Folder(Some(folder))) => {
                self.fold_held(Holder::Folder(folder), false, cx);
                self.send_op(Op::DeleteFolder { folder }, cx);
                self.focus_list(list, window);
            }
            (Offer::Rename, Target::Group(group)) => {
                self.start_naming(Naming::Group(group.clone()), group, window, cx);
            }
            (Offer::Move(way), Target::Group(group)) => {
                if let Some(onto) = self.desk.rows.unit_beside(&group, way) {
                    self.write(self.desk.rows.group_placed(&group, onto), cx);
                }
                self.focus_list(list, window);
            }
            (Offer::Delete, Target::Group(group)) => {
                self.write(self.desk.rows.regrouped(&group, None), cx);
                self.focus_list(list, window);
            }
            (Offer::Groups, Target::Row(row)) => {
                let groups = self.desk.rows.groups();
                self.open_menu(Target::Into { row, groups }, menu.at, window, cx);
            }
            (Offer::NewGroup, Target::Into { row, .. }) => {
                let key = self.desk.rows.key(&row.program, &row.item);
                self.start_naming(Naming::NewGroup(key), String::new(), window, cx);
            }
            (Offer::Into(at), Target::Into { row, groups }) => {
                let key = self.desk.rows.key(&row.program, &row.item);
                if let Some(group) = groups.get(at) {
                    self.write(self.desk.rows.put_in(&key, Some(group)), cx);
                }
                self.focus_list(list, window);
            }
            (Offer::Out, Target::Into { row, .. }) => {
                let key = self.desk.rows.key(&row.program, &row.item);
                self.write(self.desk.rows.put_in(&key, None), cx);
                self.focus_list(list, window);
            }
            (Offer::Desk, Target::Item(item) | Target::Row(item)) => {
                self.put_on_desk(&item, cx);
                self.focus_list(list, window);
            }
            (Offer::File, Target::Item(item) | Target::Row(item)) => {
                let filings = (workspace::address(&item.program, &item.item).into_iter())
                    .map(|address| Filing {
                        address,
                        parent: Parent::Top,
                        spot: Place::Last,
                    })
                    .collect();
                self.file(filings, cx);
                self.show_workspace(cx);
                self.focus_list(list, window);
            }
            (Offer::Star, Target::Item(item) | Target::Row(item)) => {
                self.star(&item.program, &item.item, &item.title, cx);
                self.focus_list(list, window);
            }
            (Offer::Leave, Target::Leaving(held, landing)) => {
                self.landed(held, landing, cx);
                self.focus_list(list, window);
            }
            (Offer::Stay, Target::Leaving(..)) => self.focus_list(list, window),
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn folder_row(&self, folder: u64) -> Option<&hierarchy_contract::Folder> {
        let rows = self.workspace.levels.values().filter_map(Held::shown);
        rows.flat_map(|rows| rows.page.items.iter())
            .find_map(|row| match row {
                workspace::Row::Folder(row) if row.id == folder => Some(row),
                _ => None,
            })
    }

    fn create(&mut self, at: usize, folder: Option<u64>, cx: &mut Context<Self>) {
        let Some(creatable) = self.slot.creatables.rows.get(at).cloned() else {
            return;
        };
        let program = creatable.program.clone();
        let begun = self.workspace.begins();
        let asked = cx.host().ask::<SlotCreate>(creatable);
        let making = cx.land(asked, move |view, created, cx| {
            view.workspace.out.remove(&begun);
            match created {
                Ok(Created::Made(item)) => view.made(&program, &item, folder, cx),
                Ok(Created::Cancelled) => {}
                Err(refused) => cx.log_refused("the slot's create", &refused),
            }
        });
        self.workspace.out.insert(begun, making);
    }

    fn made(&mut self, program: &str, item: &str, folder: Option<u64>, cx: &mut Context<Self>) {
        let (Some(folder), Some(address)) = (folder, workspace::address(program, item)) else {
            return;
        };
        let filing = Filing {
            address,
            parent: Parent::Folder(folder),
            spot: Place::Last,
        };
        self.file(vec![filing], cx);
    }

    fn start_naming(
        &mut self,
        naming: Naming,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match &naming {
            Naming::Rename(folder) | Naming::Describe(folder) => {
                self.picked = Some(Spot::Folder(*folder));
            }
            Naming::Group(group) => self.picked = Some(Spot::Group(group.clone())),
            Naming::NewFolder(_) | Naming::NewKept | Naming::NewGroup(_) => {}
        }
        self.over = Over::Naming(Writing {
            naming,
            field: TextField::new(text),
        });
        window.focus(NAMING);
        cx.notify();
    }

    pub(crate) fn named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.over.close_naming() else {
            return;
        };
        let text = writing.field.text();
        let list = writing.naming.list();
        let op = match writing.naming {
            Naming::Group(group) => {
                self.name_group(&text, |rows, name| rows.regrouped(&group, Some(name)), cx);
                self.focus_list(list, window);
                return;
            }
            Naming::NewGroup(row) => {
                self.name_group(&text, |rows, name| rows.put_in(&row, Some(name)), cx);
                self.focus_list(list, window);
                return;
            }
            Naming::NewFolder(parent) => Op::CreateFolder {
                name: text,
                description: String::new(),
                parent,
                spot: Place::Last,
            },
            Naming::NewKept => Op::CreateKept {
                name: text,
                description: String::new(),
                spot: Place::Last,
            },
            Naming::Rename(folder) => Op::RenameFolder { folder, name: text },
            Naming::Describe(folder) => Op::DescribeFolder {
                folder,
                description: text,
            },
        };
        self.send_op(op, cx);
        self.focus_list(list, window);
        cx.notify();
    }

    fn name_group(
        &mut self,
        written: &str,
        named: impl Fn(&Rows, &str) -> Writes,
        cx: &mut Context<Self>,
    ) {
        if let Some(name) = groups::group_name(written) {
            self.write(named(&self.desk.rows, name), cx);
            self.picked = Some(Spot::Group(name.to_owned()));
        }
        cx.notify();
    }

    pub(crate) fn drop_the_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(writing) = self.over.close_naming() {
            self.focus_list(writing.naming.list(), window);
            cx.notify();
        }
    }

    pub(crate) fn settle_naming(&mut self) {
        let is_of_these_rows = self.desk_ready() & (self.reader.account == self.whose.account());
        if !is_of_these_rows {
            return;
        }
        let unit = match self.over.naming().map(|writing| &writing.naming) {
            Some(Naming::Group(group)) => self.desk.rows.unit_of_group(group),
            Some(Naming::NewGroup(row)) => self.desk.rows.unit_of_row(row),
            _ => return,
        };
        if unit.is_none() {
            self.over.close_naming();
        }
    }
}
