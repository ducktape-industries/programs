//! The open picker of the Storage block: a kind of storage, the node it runs on, or how many
//! storages have a file before validators delete it.
use view::prelude::*;

use crate::Nodes;
use crate::storages::Page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    Kind,
    Node,
    Copies,
}

impl Picked {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Picked::Kind => "nodes-storage-kind",
            Picked::Node => "nodes-storage-node",
            Picked::Copies => "nodes-storage-copies",
        }
    }
}

pub(crate) struct Picking {
    pub(crate) picked: Picked,
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
}

impl Nodes {
    pub(crate) fn toggle_picker(
        &mut self,
        picked: Picked,
        active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let open = self.storages.picking.as_ref().map(|open| open.picked);
        if open == Some(picked) {
            return self.close_picker(window, cx);
        }
        self.storages.search.reset("");
        self.storages
            .choices
            .scroll_to_item(active, ScrollStrategy::Nearest);
        self.storages.picking = Some(Picking {
            picked,
            over: None,
            active,
        });
        cx.notify();
    }

    pub(crate) fn place_picker(
        &mut self,
        trigger: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(picking) = &mut self.storages.picking else {
            return;
        };
        if picking.over.is_none() {
            picking.over = Some(trigger);
            window.focus(design::picker_search(picking.picked.id()));
            cx.notify();
        }
    }

    pub(crate) fn move_in_picker(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(picking) = &mut self.storages.picking {
            picking.active = index;
            cx.notify();
        }
    }

    pub(crate) fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(picking) = self.storages.picking.take() {
            window.focus(picking.picked.id());
            cx.notify();
        }
    }

    pub(crate) fn pick_choice(
        &mut self,
        picked: Picked,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let stood = self.storages.page.clone();
        self.storages.picking = None;
        match picked {
            Picked::Kind => self.draft_kind(index, cx),
            Picked::Node => self.draft_node(index, cx),
            Picked::Copies if stood == Page::Form => {
                self.storages.draft.copies = Some(index as u32);
            }
            Picked::Copies => self.choose_copies(index as u32, cx),
        }
        if self.storages.page == stood {
            window.focus(picked.id());
        }
        cx.notify();
    }
}
