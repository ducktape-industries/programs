//! The row picked, and what a press or a key on it does.
use view::design;
use view::prelude::*;

use crate::menu::Target;
use crate::model::names_an_app;
use crate::resources::{self, Line};
use crate::workspace::{self, Holder};
use crate::{DESK, LIST, LOOK, Mode, Node, Sidebar, Spot};

impl Spot {
    pub(crate) fn row(&self) -> Option<String> {
        match self {
            Spot::Row(key) => Some(key.clone()),
            Spot::Group(group) => Some(resources::desk_group_id(group)),
            Spot::Folder(folder) => Some(resources::folder_id(*folder)),
            Spot::Filed(address) => Some(resources::filed_id(address)),
            _ => None,
        }
    }
}

impl Sidebar {
    pub(crate) fn pick(&mut self, spot: Spot, cx: &mut Context<Self>) {
        let previewed =
            (self.previewing.as_ref()).map(|previewing| Spot::Row(previewing.key.clone()));
        let leaves_the_preview = previewed.is_some_and(|previewed| previewed != spot);
        if leaves_the_preview {
            self.close_preview(cx);
        }
        if self.picked.as_ref() != Some(&spot) {
            self.picked = Some(spot);
            cx.notify();
        }
    }

    pub(crate) fn walk_to(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        self.pick(spot.clone(), cx);
        if let (Spot::Row(key), true) = (spot, self.desk_holds_the_keys) {
            self.preview(key, cx);
        }
    }

    pub(crate) fn keys_on_desk(&mut self, within: bool, cx: &mut Context<Self>) {
        self.desk_holds_the_keys = within;
        if !within {
            self.close_preview(cx);
        }
    }

    /// What a row stands for, and none for one that only holds others.
    pub(crate) fn address_of(&self, spot: &Spot) -> Option<String> {
        match spot {
            Spot::Row(key) => self.item_link(self.desk.rows.open.get(key)?),
            Spot::Filed(address) => match workspace::resource(address) {
                Some((program, item)) if names_an_app(&item) => self.app_link(&program),
                _ => ducklink::on_chain(&self.reader.chain, address),
            },
            Spot::Program(program) => self.app_link(program),
            Spot::Entry(program, item) => self.listed_link(program, item),
            _ => None,
        }
    }

    pub(crate) fn press(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        self.picked = Some(spot.clone());
        match spot {
            Spot::Row(key) => {
                if let Some(item) = self.desk.rows.open.get(key).cloned() {
                    self.read_notices(&item.program, &item.item);
                }
                self.open(self.address_of(spot), cx);
            }
            Spot::Group(group) => {
                let folded = !self.desk.rows.folded_groups.contains(group);
                self.fold_group(group, folded, cx);
            }
            Spot::Folder(folder) => self.toggle_held(Holder::Folder(*folder), cx),
            Spot::Filed(address) => {
                if let Some((program, item)) = workspace::resource(address) {
                    self.read_notices(&program, &item);
                }
                self.look(self.address_of(spot), cx);
            }
            Spot::Held(holder) => self.stand_again(holder),
            Spot::Program(program) if self.slot.by_level(program).is_none() => {
                self.open_program(program, cx)
            }
            Spot::Shelf(_) | Spot::Program(_) | Spot::Ungrouped(_) => {
                if let Some(node) = self.node_of(spot) {
                    self.toggle(node, cx);
                }
            }
            Spot::Entry(..) => self.look(self.address_of(spot), cx),
            Spot::End(level) => self.follow_again(level),
            Spot::Refused => self.workspace.refusal_heard(),
        }
        cx.notify();
    }

    pub(crate) fn open_program(&mut self, program: &str, cx: &mut Context<Self>) {
        self.opened_from_resources(program, cx);
        let link = self.app_link(program);
        self.open(link, cx);
    }

    pub(crate) fn open(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        self.opened_past_the_tidy(&link, cx);
        self.go_to(link, cx);
    }

    fn go_to(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        self.close_preview(cx);
        if let Some(link) = link {
            cx.host().open_link(&link);
        }
    }

    pub(crate) fn look(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        match self.mode {
            Mode::Workspace => {
                self.opened_past_the_tidy(&link, cx);
                self.glance(link, cx)
            }
            _ => self.open(link, cx),
        }
    }

    pub(crate) fn glance(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        if !self.slot.opens_tagged {
            return self.go_to(link, cx);
        }
        self.close_preview(cx);
        if let Some(link) = link {
            let origin = Some(LOOK);
            cx.host().visit(Visit {
                origin,
                ..Visit::to(link, LinkPlace::Here)
            });
        }
    }

    pub(crate) fn key_down(
        &mut self,
        event: &KeyDownEvent,
        spots: &[Spot],
        menus: &[Option<(String, Target)>],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let at = self.picked_at(spots).unwrap_or(0);
        let Some(spot) = spots.get(at).cloned() else {
            return false;
        };
        if design::asks_for_menu(&event.keystroke) {
            if let Some(Some((id, target))) = menus.get(at) {
                self.open_line_menu(id, target.clone(), window, cx);
            }
            return true;
        }
        if event.keystroke.modifiers.modified() {
            return false;
        }
        match event.keystroke.key.as_str() {
            "right" => self.step_right(&spot, spots.get(at + 1), cx),
            "escape" if self.previewing.is_some() => self.close_preview(cx),
            "left" | "escape" => self.step_left(&spot, cx),
            "delete" | "backspace" => self.take_off_desk(&spot, window, cx),
            _ => return false,
        }
        cx.notify();
        true
    }

    fn take_off_desk(&mut self, spot: &Spot, window: &mut Window, cx: &mut Context<Self>) {
        let Spot::Row(key) = spot else {
            return;
        };
        self.picked = Some(spot.clone());
        if self.remove(key, cx) {
            self.focus_desk(window);
        }
    }

    /// The row picked was one of `stood`, Desk's spots before some went: where it went too, the pick
    /// goes to the next that is left, or to the one above where none is.
    pub(crate) fn pick_beside_what_went(&mut self, stood: &[Spot]) {
        let Some(at) = self.picked_at(stood) else {
            return;
        };
        let mut beside = stood[at..].iter().chain(stood[..at].iter().rev());
        self.picked = beside.find(|spot| self.is_on_desk(spot)).cloned();
    }

    fn is_on_desk(&self, spot: &Spot) -> bool {
        match spot {
            Spot::Row(key) => self.desk.rows.open.contains_key(key),
            Spot::Group(group) => self.desk.rows.unit_of_group(group).is_some(),
            _ => false,
        }
    }

    pub(crate) fn focus_desk(&self, window: &mut Window) {
        let shows_none = self.desk_folded | self.desk.rows.shown().is_empty();
        self.focus_list(if shows_none { LIST } else { DESK }, window);
    }

    pub(crate) fn picked_at(&self, spots: &[Spot]) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        spots.iter().position(|spot| spot == picked)
    }

    pub(crate) fn active_at(&self, spots: &[Spot]) -> Option<usize> {
        let onto = self.carrying.carried_onto();
        let onto = onto.and_then(|onto| {
            let is_it = |spot: &Spot| spot.row().as_ref() == Some(onto);
            spots.iter().position(is_it)
        });
        onto.or_else(|| self.picked_at(spots))
    }

    fn step_right(&mut self, spot: &Spot, next: Option<&Spot>, cx: &mut Context<Self>) {
        let opened = match (spot, self.node_of(spot), self.held_of(spot)) {
            (Spot::Group(group), ..) => Some(self.fold_group(group, false, cx)),
            (_, Some(node), _) => Some(self.fold_node(node, true, cx)),
            (_, None, Some(holder)) => Some(self.fold_held(holder, true, cx)),
            (_, None, None) => None,
        };
        if opened == Some(false) {
            let inside = next.filter(|next| self.parent_spot(next).as_ref() == Some(spot));
            if let Some(inside) = inside {
                self.picked = Some(inside.clone());
            }
        }
    }

    fn step_left(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        let node = (self.node_of(spot)).filter(|node| self.unfolded.contains(node));
        let holder = (self.held_of(spot)).filter(|holder| self.opened.contains(holder));
        let closed = match (spot, node, holder) {
            (Spot::Group(group), ..) => Some(self.fold_group(group, true, cx)),
            (_, Some(node), _) => Some(self.fold_node(node, false, cx)),
            (_, None, Some(holder)) => Some(self.fold_held(holder, false, cx)),
            (_, None, None) => None,
        };
        let parent = closed.is_none().then(|| self.parent_spot(spot)).flatten();
        if let Some(parent) = parent {
            self.picked = Some(parent);
        }
    }

    fn held_of(&self, spot: &Spot) -> Option<Holder> {
        match spot {
            Spot::Folder(folder) => Some(Holder::Folder(*folder)),
            Spot::Filed(address) => {
                let holds = (self.mode_lines().into_iter()).any(|(_, line)| {
                    matches!(line, Line::Filed { address: held, holds: true, .. } if held == *address)
                });
                holds.then(|| Holder::Entry(address.clone()))
            }
            _ => None,
        }
    }

    pub(crate) fn node_of(&self, spot: &Spot) -> Option<Node> {
        match spot {
            Spot::Shelf(name) => Some(Node::Shelf(name.clone())),
            Spot::Ungrouped(program) => Some(Node::Ungrouped(program.clone())),
            Spot::Program(program) => {
                let lists = self.slot.by_level(program).is_some();
                lists.then(|| Node::Level((program.clone(), None)))
            }
            _ => None,
        }
    }

    pub(crate) fn mode_lines(&self) -> Vec<(usize, Line)> {
        match self.mode {
            Mode::Workspace => self.workspace_lines(),
            Mode::Resources => self.resource_lines(),
        }
    }

    pub(crate) fn parent_spot(&self, spot: &Spot) -> Option<Spot> {
        if let Spot::Row(key) = spot {
            let group = self.desk.rows.open.get(key)?.shown_group()?;
            return Some(Spot::Group(group.to_owned()));
        }
        let lines = self.mode_lines();
        let at = (lines.iter()).position(|(_, line)| spot_of(line).as_ref() == Some(spot))?;
        let depth = lines[at].0;
        (lines[..at].iter().rev())
            .find(|(above, _)| *above < depth)
            .and_then(|(_, line)| spot_of(line))
    }
}

pub(crate) fn spot_of(line: &Line) -> Option<Spot> {
    Some(match line {
        Line::Group { name, .. } => Spot::Group(name.clone()),
        Line::Shelf { name, .. } => Spot::Shelf(name.clone()),
        Line::Program { program, .. } => Spot::Program(program.clone()),
        Line::Folder { folder, .. } => Spot::Folder(*folder),
        Line::Filed { address, .. } => Spot::Filed(address.clone()),
        Line::Entry { program, item, .. } => Spot::Entry(program.clone(), item.clone()),
        Line::Held(holder, ..) => Spot::Held(holder.clone()),
        Line::Refused(_) => Spot::Refused,
        Line::Ungrouped { program, .. } => Spot::Ungrouped(program.clone()),
        Line::Head(..)
        | Line::Naming
        | Line::Reading(_)
        | Line::More { .. }
        | Line::Nothing { .. }
        | Line::End { failed: false, .. } => return None,
        Line::End {
            program,
            folder,
            failed: true,
            ..
        } => Spot::End((program.clone(), folder.clone())),
    })
}

pub(crate) fn target_of(line: &Line) -> Option<Target> {
    match line {
        Line::Folder { folder, .. } => Some(Target::Folder(Some(*folder))),
        Line::Group { name, .. } => Some(Target::Group(name.clone())),
        Line::Program { program, .. } => Some(Target::Program(program.clone())),
        line => resources::picked(line).map(Target::Item),
    }
}
