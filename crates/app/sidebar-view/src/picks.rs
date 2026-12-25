//! The row picked, and what a press or a key on it does.
use view::design;
use view::prelude::*;

use crate::menu::Target;
use crate::resources::{self, Line};
use crate::workspace::{self, Holder};
use crate::{LOOK, Mode, Node, Sidebar, Spot};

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

    pub(crate) fn press(&mut self, spot: &Spot, cx: &mut Context<Self>) {
        self.picked = Some(spot.clone());
        match spot {
            Spot::Row(key) => {
                if let Some(item) = self.desk.rows.open.get(key).cloned() {
                    self.read_notices(&item.program, &item.item);
                }
                let link = (self.desk.rows.open.get(key)).and_then(|item| self.item_link(item));
                self.open(link, cx);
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
                let link = ducklink::on_chain(&self.reader.chain, address);
                self.look(link, cx);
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
            Spot::Entry(program, item) => {
                let link = self.listed_link(program, item);
                self.look(link, cx);
            }
            Spot::End(level) => self.follow_again(level),
            Spot::Refused => self.workspace.refusal_heard(),
        }
        cx.notify();
    }

    pub(crate) fn open_program(&mut self, program: &str, cx: &mut Context<Self>) {
        let link = self.link(program, &[]);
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
    ) {
        let at = self.picked_at(spots).unwrap_or(0);
        let Some(spot) = spots.get(at).cloned() else {
            return;
        };
        if design::asks_for_menu(&event.keystroke) {
            if let Some(Some((id, target))) = menus.get(at) {
                let at = (self.carrying.drawn(id)).map(|bounds| bounds.bottom_left());
                self.open_menu(target.clone(), at, window, cx);
            }
            return;
        }
        if event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "right" => self.step_right(&spot, spots.get(at + 1), cx),
            "left" | "escape" => self.step_left(&spot, cx),
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn picked_at(&self, spots: &[Spot]) -> Option<usize> {
        let picked = self.picked.as_ref()?;
        spots.iter().position(|spot| spot == picked)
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
        | Line::Nothing { .. } => return None,
        Line::End {
            program, folder, ..
        } => Spot::End((program.clone(), folder.clone())),
    })
}

pub(crate) fn target_of(line: &Line) -> Option<Target> {
    match line {
        Line::Folder { folder, .. } => Some(Target::Folder(Some(*folder))),
        line => resources::picked(line).map(Target::Item),
    }
}
