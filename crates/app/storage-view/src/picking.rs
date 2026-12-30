//! The open picker: a kind of storage, the computer it runs on, or how many storages have a file before validators
//! delete it.
use view::prelude::*;

use crate::{Over, Storages};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Picked {
    Kind,
    Node,
    Copies,
}

impl Picked {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Picked::Kind => "storage-kind",
            Picked::Node => "storage-node",
            Picked::Copies => "storage-copies",
        }
    }
}

pub(crate) struct Picking {
    pub(crate) picked: Picked,
    pub(crate) over: Option<Bounds<Pixels>>,
    pub(crate) active: usize,
}

impl Storages {
    pub(crate) fn picker_of(&self, picked: Picked) -> Option<&Picking> {
        let picking = self.picking.as_ref();
        picking.filter(|picking| picking.picked == picked)
    }

    pub(crate) fn toggles(&mut self, picked: Picked, active: usize, cx: &mut Context<Self>) {
        if self.picker_of(picked).is_some() {
            return self.stops_picking(cx);
        }
        self.search.reset("");
        self.choices.scroll_to_item(active, ScrollStrategy::Nearest);
        self.picking = Some(Picking {
            picked,
            over: None,
            active,
        });
        cx.notify();
    }

    /// The picker opens over where its control turned out to stand.
    pub(crate) fn stands_over(
        &mut self,
        control: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let waits = self.picking.as_mut();
        if let Some(picking) = waits.filter(|picking| picking.over.is_none()) {
            picking.over = Some(control);
            window.focus(design::picker_search(picking.picked.id()));
            cx.notify();
        }
    }

    pub(crate) fn moves_to(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(picking) = &mut self.picking {
            picking.active = index;
            cx.notify();
        }
    }

    pub(crate) fn stops_picking(&mut self, cx: &mut Context<Self>) {
        self.picking = None;
        cx.notify();
    }

    pub(crate) fn picks(&mut self, picked: Picked, index: usize, cx: &mut Context<Self>) {
        self.stops_picking(cx);
        match picked {
            Picked::Kind => self.picks_kind(index),
            Picked::Node => self.picks_node(index),
            Picked::Copies => self.picks_copies(index as u32, cx),
        }
    }

    fn picks_copies(&mut self, copies: u32, cx: &mut Context<Self>) {
        if self.over == Some(Over::Form) {
            self.draft.copies = Some(copies);
            return;
        }
        let is_another = self.kept.ready().is_some_and(|kept| kept.copies != copies);
        if is_another {
            self.opens(Over::Copies(copies), cx);
        }
    }
}
