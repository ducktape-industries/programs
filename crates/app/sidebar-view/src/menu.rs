//! What is over the lines, one at a time: the menu a line, a head or a button opened, the name
//! being written, what Tidy asks or what is asked before a folder is deleted, and what each offer
//! of a menu does.
use hierarchy_trait::{Child, Folder, Stands, Step, Which, act, ask};
pub(crate) use view::design::MenuOrigin as At;
use view::design::{self, Way};
use view::methods::{ClipboardWrite, Created, SlotCreate};
use view::prelude::*;
use view::{Task, TextField};

use crate::asking::Ask;
use crate::carried::Holding;
use crate::deleting::Deleting;
use crate::groups;
use crate::model::{Rows, Writes};
use crate::resources::{self, Picked};
use crate::workspace::{self, Holder, Landing, Refused, SentFrom};
use crate::{DESK, LIST, MENU, Mode, NAMING, Sidebar, Spot, words};

#[derive(Default)]
pub(crate) enum Over {
    #[default]
    Nothing,
    Menu(Menu),
    Naming(Writing),
    Asking(Ask),
    Deleting(Deleting),
}

impl Over {
    pub(crate) fn menu(&self) -> Option<&Menu> {
        match self {
            Over::Menu(menu) => Some(menu),
            Over::Nothing | Over::Naming(_) | Over::Asking(_) | Over::Deleting(_) => None,
        }
    }

    pub(crate) fn menu_mut(&mut self) -> Option<&mut Menu> {
        match self {
            Over::Menu(menu) => Some(menu),
            Over::Nothing | Over::Naming(_) | Over::Asking(_) | Over::Deleting(_) => None,
        }
    }

    pub(crate) fn naming(&self) -> Option<&Writing> {
        match self {
            Over::Naming(writing) => Some(writing),
            Over::Nothing | Over::Menu(_) | Over::Asking(_) | Over::Deleting(_) => None,
        }
    }

    fn naming_mut(&mut self) -> Option<&mut Writing> {
        match self {
            Over::Naming(writing) => Some(writing),
            Over::Nothing | Over::Menu(_) | Over::Asking(_) | Over::Deleting(_) => None,
        }
    }

    pub(crate) fn asking(&self) -> Option<&Ask> {
        match self {
            Over::Asking(ask) => Some(ask),
            Over::Nothing | Over::Menu(_) | Over::Naming(_) | Over::Deleting(_) => None,
        }
    }

    pub(crate) fn asking_mut(&mut self) -> Option<&mut Ask> {
        match self {
            Over::Asking(ask) => Some(ask),
            Over::Nothing | Over::Menu(_) | Over::Naming(_) | Over::Deleting(_) => None,
        }
    }

    pub(crate) fn close_ask(&mut self) {
        if self.asking().is_some() {
            *self = Over::Nothing;
        }
    }

    pub(crate) fn deleting(&self) -> Option<&Deleting> {
        match self {
            Over::Deleting(deleting) => Some(deleting),
            Over::Nothing | Over::Menu(_) | Over::Naming(_) | Over::Asking(_) => None,
        }
    }

    pub(crate) fn close_deleting(&mut self) -> Option<Deleting> {
        match std::mem::take(self) {
            Over::Deleting(deleting) => Some(deleting),
            other => {
                *self = other;
                None
            }
        }
    }

    pub(crate) fn close_menu_or_question(&mut self) {
        self.close_menu();
        self.close_ask();
        self.close_deleting();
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

/// The open menu, with the link its line opened when the menu was asked for.
pub(crate) struct Menu {
    pub(crate) target: Target,
    link: Option<String>,
    pub(crate) at: At,
    pub(crate) active: usize,
}

/// What a menu is opened on: a workspace folder (none for the + menu), an item's line, a program in
/// Resources, a row of Desk, a group's head there, the groups a row of Desk may go in, or a line let go out of a
/// Personal Workspace with where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Folder(Option<u64>),
    Item(Picked, Spot),
    Program(String),
    Row(Picked),
    Group(String),
    Into { row: Picked, groups: Vec<String> },
    Leaving(Holding, Landing),
}

impl Target {
    pub(crate) fn label(&self) -> Words {
        match self {
            Target::Folder(Some(_)) => crate::sentences::folder,
            Target::Folder(None) => words::NEW,
            Target::Item(..) | Target::Row(_) => crate::sentences::item,
            Target::Program(_) => words::APP,
            Target::Group(_) => crate::sentences::group,
            Target::Into { .. } => words::PUT_IN_A_GROUP,
            Target::Leaving(..) => crate::sentences::leave_personal_workspace,
        }
    }

    fn list(&self) -> &'static str {
        match self {
            Target::Row(_) | Target::Group(_) | Target::Into { .. } => DESK,
            Target::Folder(_) | Target::Item(..) | Target::Program(_) | Target::Leaving(..) => LIST,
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
    Open,
    Desk,
    Star,
    CopyLink,
    RemoveFromDesk,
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

    fn folder(&self) -> Option<u64> {
        match self {
            Naming::NewFolder(folder) => *folder,
            Naming::Rename(folder) | Naming::Describe(folder) => Some(*folder),
            Naming::NewKept | Naming::Group(_) | Naming::NewGroup(_) => None,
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

/// The name being written and the field it is written in, the folder it is about as it stood when
/// the writing began, and what is asked of that folder once no level shows it.
pub(crate) struct Writing {
    pub(crate) naming: Naming,
    pub(crate) field: TextField,
    about: Option<About>,
    looked_up: Option<Task<()>>,
}

struct About {
    folder: Folder,
    level: Holder,
}

impl Writing {
    fn opened_with(&self) -> Option<&str> {
        match &self.naming {
            Naming::Rename(_) => Some(&self.about.as_ref()?.folder.name),
            Naming::Describe(_) => Some(&self.about.as_ref()?.folder.description),
            Naming::Group(group) => Some(group),
            Naming::NewFolder(_) | Naming::NewKept | Naming::NewGroup(_) => None,
        }
    }

    fn changes_nothing(&self) -> bool {
        self.opened_with() == Some(self.field.text().trim())
    }

    fn words_lost(&self) -> Option<String> {
        let words = self.field.text();
        let has_words = !(words.trim().is_empty() | self.changes_nothing());
        has_words.then_some(words)
    }

    pub(crate) fn new_in(&self, holder: &Holder) -> bool {
        match (&self.naming, holder) {
            (Naming::NewFolder(None), Holder::Top) => true,
            (Naming::NewKept, Holder::Top) => true,
            (Naming::NewFolder(Some(parent)), Holder::Folder(folder)) => parent == folder,
            _ => false,
        }
    }
}

#[derive(Default)]
pub(crate) struct LinkCopy {
    writing: Option<Task<()>>,
    pub(crate) answer: design::Answers,
    pub(crate) refused: Option<String>,
}

pub(crate) const COPY_LINK: &str = "copy-link";

impl Sidebar {
    pub(crate) fn open_menu(
        &mut self,
        target: Target,
        at: At,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let link = self
            .spot_under(&target)
            .and_then(|spot| self.address_of(&spot));
        let menu = Menu {
            target,
            link,
            at,
            active: 0,
        };
        if self.offers(&menu).is_empty() {
            return;
        }
        if matches!(at, At::Placed(_)) {
            window.focus(MENU);
        }
        self.close_preview(cx);
        self.over = Over::Menu(menu);
        cx.notify();
    }

    pub(crate) fn open_line_menu(
        &mut self,
        line: &str,
        target: Target,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let drawn = self.carrying.drawn(&line.to_owned());
        let drawn = drawn.filter(|_| !self.phone.held);
        let at = drawn.map_or(At::Row, |bounds| At::context(bounds.bottom_left()));
        self.open_menu(target, at, window, cx);
    }

    pub(crate) fn place_menu(
        &mut self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let placed = self
            .over
            .menu_mut()
            .is_some_and(|menu| menu.at.place(bounds));
        if placed {
            window.focus(MENU);
            cx.notify();
        }
    }

    pub(crate) fn menu_waits_at(&self, target: &Target, at: At) -> bool {
        (self.over.menu()).is_some_and(|menu| (menu.target == *target) & (menu.at == at))
    }

    pub(crate) fn move_in_menu(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(menu) = self.over.menu_mut() {
            menu.active = index;
            cx.notify();
        }
    }

    pub(crate) fn step_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.over {
            Over::Asking(_) => self.step_out_of_the_ask(window, cx),
            Over::Deleting(_) => self.leave_the_folder(cx),
            Over::Nothing | Over::Menu(_) | Over::Naming(_) => self.close_menu(window, cx),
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

    pub(crate) fn app(&self, program: &str) -> Picked {
        Picked {
            program: program.to_owned(),
            item: String::new(),
            title: self.rail_label(program),
        }
    }

    pub(crate) fn picked_on(&self, target: &Target) -> Option<Picked> {
        match target {
            Target::Item(item, _) | Target::Row(item) => Some(item.clone()),
            Target::Program(program) => Some(self.app(program)),
            Target::Folder(_) | Target::Group(_) | Target::Into { .. } | Target::Leaving(..) => {
                None
            }
        }
    }

    pub(crate) fn offers(&self, menu: &Menu) -> Vec<Offer> {
        let copy = menu.link.as_ref().map(|_| Offer::CopyLink);
        let item = match &menu.target {
            Target::Folder(_) if !self.may_arrange() => return Vec::new(),
            Target::Folder(folder) => {
                let kept = folder.is_none().then_some(Offer::NewKept);
                let made = (0..self.slot.creatables.rows.len()).map(Offer::New);
                let mut offers: Vec<Offer> = (std::iter::once(Offer::NewFolder).chain(kept))
                    .chain(made)
                    .collect();
                if folder.is_some() {
                    offers.extend([Offer::Rename, Offer::Describe]);
                    offers.extend(self.moves_offered(&menu.target));
                    offers.push(Offer::Delete);
                }
                return offers;
            }
            Target::Item(item, _) | Target::Row(item) => item,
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
            Target::Program(program) => {
                let desk = (!self.has_on_desk(program)).then_some(Offer::Desk);
                return (std::iter::once(Offer::Open).chain(desk))
                    .chain([Offer::Star])
                    .chain(copy)
                    .collect();
            }
            Target::Leaving(..) => return vec![Offer::Leave, Offer::Stay],
        };
        let held =
            (self.desk.rows.open).contains_key(&self.desk.rows.key(&item.program, &item.item));
        let ended = self.has_ended(&item.program, &item.item);
        let desk = (!held & !ended).then_some(Offer::Desk);
        let files = (self.may_arrange() & self.ungrouped_here(item)).then_some(Offer::File);
        let on_desk = matches!(menu.target, Target::Row(_)) & held;
        let stands_loose = on_desk & !self.desk.rows.is_starred(&item.program, &item.item);
        let groups = stands_loose.then_some(Offer::Groups);
        (desk.into_iter().chain(groups))
            .chain(self.moves_offered(&menu.target))
            .chain(files)
            .chain([Offer::Star])
            .chain(copy)
            .chain(on_desk.then_some(Offer::RemoveFromDesk))
            .collect()
    }

    fn moves_offered(&self, target: &Target) -> Vec<Offer> {
        let is_on_desk = matches!(target, Target::Row(_));
        let row = self
            .line_under(target)
            .filter(|_| is_on_desk | self.may_arrange());
        let Some(row) = row else {
            return Vec::new();
        };
        ([Way::Up, Way::Down].into_iter())
            .filter(|way| design::place_beside(self, &row, *way).is_some())
            .map(Offer::Move)
            .collect()
    }

    fn spot_under(&self, target: &Target) -> Option<Spot> {
        match target {
            Target::Row(item) => Some(Spot::Row(self.desk.rows.key(&item.program, &item.item))),
            Target::Item(_, spot) => Some(spot.clone()),
            Target::Folder(folder) => folder.map(Spot::Folder),
            Target::Program(program) => Some(Spot::Program(program.clone())),
            Target::Group(_) | Target::Into { .. } | Target::Leaving(..) => None,
        }
    }

    fn line_under(&self, target: &Target) -> Option<String> {
        self.spot_under(target)?.row()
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
                self.delete_folder(folder, cx);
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
            (Offer::Move(way), target) => {
                if let Some(row) = self.line_under(&target) {
                    design::moves_beside(self, row, way, window, cx);
                }
                if self.over.menu().is_none() {
                    self.focus_list(list, window);
                }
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
            (Offer::Desk, target) => {
                if let Some(item) = self.picked_on(&target) {
                    self.put_on_desk(&item, cx);
                }
                self.focus_list(list, window);
            }
            (Offer::File, Target::Item(item, _) | Target::Row(item)) => {
                self.show_workspace(cx);
                if let Some(address) = workspace::address(&item.program, &item.item) {
                    self.file_last(address.clone(), None, cx);
                    self.follow_made(address, None, cx);
                }
                self.focus_list(list, window);
            }
            (Offer::CopyLink, _) => {
                if let Some(link) = menu.link {
                    self.copy_link(link, cx);
                }
                match list {
                    DESK => self.focus_desk(window),
                    _ => self.focus_list(list, window),
                }
            }
            (Offer::RemoveFromDesk, Target::Row(row)) => {
                let key = self.desk.rows.key(&row.program, &row.item);
                self.take_off_desk(&Spot::Row(key), window, cx);
            }
            (Offer::Star, target) => {
                if let Some(item) = self.picked_on(&target) {
                    self.star(&item.program, &item.item, &item.title, cx);
                }
                self.focus_list(list, window);
            }
            (Offer::Open, Target::Program(program)) => {
                self.open_program(&program, cx);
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

    fn copy_link(&mut self, link: String, cx: &mut Context<Self>) {
        self.copy.answer.rest();
        self.copy.refused = None;
        let write = cx.host().ask::<ClipboardWrite>(link);
        self.copy.writing = Some(cx.land(write, |view, result, cx| {
            view.copy.writing = None;
            match result {
                Ok(()) => view.copy.answer.give(COPY_LINK, cx),
                Err(why) => view.copy.refused = Some(design::sentence(&why)),
            }
            cx.notify();
        }));
    }

    fn create(&mut self, at: usize, folder: Option<u64>, cx: &mut Context<Self>) {
        let Some(creatable) = self.slot.creatables.rows.get(at).cloned() else {
            return;
        };
        let program = creatable.program.clone();
        let said = creatable.said.as_ref().unwrap_or(&creatable.label).clone();
        let begun = self.workspace.begins();
        let asked = cx.host().ask::<SlotCreate>(creatable);
        let making = cx.land(asked, move |view, created, cx| {
            view.workspace.out.remove(&begun);
            match created {
                Ok(Created::Made(item)) => view.made(&program, &item, folder, cx),
                Ok(Created::Cancelled) => {}
                Err(refused) => {
                    let why = design::sentence(&refused);
                    let why = say!(new_label_didnt_open_why, label = said, why);
                    view.workspace.refuses(why);
                    cx.notify();
                }
            }
        });
        self.workspace.out.insert(begun, making);
    }

    fn made(&mut self, program: &str, item: &str, folder: Option<u64>, cx: &mut Context<Self>) {
        let Some(address) = workspace::address(program, item) else {
            return;
        };
        if folder.is_some() {
            self.file_last(address.clone(), folder, cx);
        }
        self.follow_made(address, folder, cx);
    }

    fn start_naming(
        &mut self,
        naming: Naming,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let folder = naming.folder();
        let about = folder.and_then(|folder| self.about(folder));
        if folder.is_some() & about.is_none() {
            let why = say!(that_folder_isnt_there_any);
            self.workspace.refuses(why.to_owned());
            self.focus_list(LIST, window);
            return;
        }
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
            about,
            looked_up: None,
        });
        window.focus(NAMING);
        cx.notify();
    }

    pub(crate) fn named(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(writing) = self.over.close_naming() else {
            return;
        };
        let text = writing.field.text();
        self.focus_list(writing.naming.list(), window);
        if writing.changes_nothing() {
            cx.notify();
            return;
        }
        let (folder, name, description) = match writing.naming.clone() {
            Naming::Group(group) => {
                self.name_group(&text, |rows, name| rows.regrouped(&group, Some(name)), cx);
                return;
            }
            Naming::NewGroup(row) => {
                self.name_group(&text, |rows, name| rows.put_in(&row, Some(name)), cx);
                return;
            }
            Naming::NewFolder(within) => {
                let made = Which::New {
                    within,
                    kept: false,
                };
                (made, Some(text), None)
            }
            Naming::NewKept => {
                let made = Which::New {
                    within: None,
                    kept: true,
                };
                (made, Some(text), None)
            }
            Naming::Rename(folder) => (Which::Folder(folder), Some(text), None),
            Naming::Describe(folder) => (Which::Folder(folder), None, Some(text)),
        };
        let sending = cx.host().send(act::Word {
            folder,
            name,
            description,
        });
        self.send(sending, SentFrom::Name(writing), cx);
        cx.notify();
    }

    pub(crate) fn name_refused(
        &mut self,
        writing: Writing,
        may_go_again: bool,
        why: String,
    ) -> Refused {
        let is_free = matches!(self.over, Over::Nothing);
        let goes_back = may_go_again & is_free & self.shows_where_it_is_named(&writing.naming);
        match (goes_back, writing.words_lost()) {
            (_, None) => why.into(),
            (true, Some(_)) => {
                self.over = Over::Naming(writing);
                why.into()
            }
            (false, Some(words)) => with_the_words(&why, &words),
        }
    }

    fn shows_where_it_is_named(&self, naming: &Naming) -> bool {
        let shows_workspace = self.mode == Mode::Workspace;
        let shows = |folder: &u64| shows_workspace & self.draws(&Holder::Folder(*folder));
        match naming {
            Naming::NewFolder(None) | Naming::NewKept => shows_workspace,
            Naming::NewFolder(Some(parent)) => {
                shows(parent) & self.is_unfolded(&Holder::Folder(*parent))
            }
            Naming::Rename(folder) | Naming::Describe(folder) => shows(folder),
            Naming::Group(_) | Naming::NewGroup(_) => false,
        }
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

    fn about(&self, folder: u64) -> Option<About> {
        Some(About {
            level: self.level_over(&Holder::Folder(folder))?,
            folder: self.folder_row(folder)?.clone(),
        })
    }

    fn settle_folder_named(&mut self, cx: &mut Context<Self>) {
        let writing = self.over.naming();
        let Some(about) = writing.and_then(|writing| writing.about.as_ref()) else {
            return;
        };
        let folder = about.folder.folder;
        let left_its_level = self.reads(&about.level) & !self.draws(&Holder::Folder(folder));
        let Some(writing) = self.over.naming_mut() else {
            return;
        };
        if !left_its_level {
            writing.looked_up = None;
            return;
        }
        if writing.looked_up.is_some() {
            return;
        }
        let asked = cx.host().query(ask::Located {
            children: vec![Child::Folder(folder)],
        });
        writing.looked_up = Some(cx.land(asked, Self::folder_looked_up));
    }

    fn folder_looked_up(&mut self, now: Result<Vec<Stands>, Error>, cx: &mut Context<Self>) {
        let stands = match now {
            Ok(stands) => stands.into_iter().next(),
            Err(refusal) => {
                cx.log_refused("the folder being named", &refusal);
                return;
            }
        };
        let why = match stands.and_then(Stands::sits) {
            None => say!(that_folder_was_deleted),
            Some(sits) => {
                let level = match sits.within.last() {
                    Some(Step::Folder { folder, .. }) => Holder::Folder(*folder),
                    Some(Step::Resource(_)) | None => Holder::Top,
                };
                if self.reads(&level) {
                    let writing = self.over.naming_mut();
                    if let Some(about) = writing.and_then(|writing| writing.about.as_mut()) {
                        about.level = level;
                    }
                    return;
                }
                say!(that_folder_was_moved)
            }
        };
        if let Some(writing) = self.over.close_naming() {
            self.say_the_words(why, &writing);
        }
        cx.notify();
    }

    fn say_the_words(&mut self, why: &str, writing: &Writing) {
        let said = match writing.words_lost() {
            Some(words) => with_the_words(why, &words),
            None => why.to_owned().into(),
        };
        self.workspace.refuses(said);
    }

    pub(crate) fn settle_naming(&mut self, cx: &mut Context<Self>) {
        self.settle_folder_named(cx);
        let is_of_these_rows = self.desk_ready() & (self.reader.account == self.whose.account());
        if !is_of_these_rows {
            return;
        }
        let unit = match self.over.naming().map(|writing| &writing.naming) {
            Some(Naming::Group(group)) => self.desk.rows.unit_of_group(group),
            Some(Naming::NewGroup(row)) => self.desk.rows.unit_of_row(row),
            _ => return,
        };
        if unit.is_some() {
            return;
        }
        let closed = self.over.close_naming();
        if let Some(writing) = closed.filter(|writing| writing.words_lost().is_some()) {
            let why = say!(that_isnt_on_desk_any);
            self.say_the_words(why, &writing);
        }
    }
}

fn with_the_words(why: &str, words: &str) -> Refused {
    Refused {
        says: say!(why_you_wrote_words, why, words),
        holds_what_they_wrote: true,
    }
}
