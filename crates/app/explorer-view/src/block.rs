//! One block's page where the window does not hold the block: its facts, asked of the node alone.
use view::prelude::*;

use crate::BlockRow;
use crate::chain;
use crate::load::{Ranged, facts_read};

pub(crate) struct OpenBlock {
    height: u64,
    pub(crate) read: Loadable<Option<BlockRow>>,
    ranged: Ranged,
}

impl OpenBlock {
    pub(crate) fn open(height: u64, ranged: Ranged, cx: &mut Context<Self>) -> Self {
        let mut page = Self {
            height,
            read: Loadable::Idle,
            ranged,
        };
        page.ask(cx);
        page
    }

    pub(crate) fn holding(block: BlockRow, ranged: Ranged) -> Self {
        Self {
            height: block.height,
            read: Loadable::Ready(Some(block)),
            ranged,
        }
    }

    pub(crate) fn is_at(&self, height: u64) -> bool {
        self.height == height
    }

    pub(crate) fn ask(&mut self, cx: &mut Context<Self>) {
        let is_held = matches!(self.read.ready(), Some(Some(_)));
        if is_held || self.read.is_loading() {
            return;
        }
        let height = self.height;
        let ask = FactsAsk {
            before: Some(height.saturating_add(1)),
            limit: 1,
        };
        let page = facts_read(cx.host(), self.ranged.clone(), ask);
        let found = async move {
            let blocks = page.await?.blocks;
            let found = blocks.into_iter().find(|facts| facts.height == height);
            Ok::<_, Error>(found.map(chain::facts_row))
        };
        self.read = Loadable::Idle;
        cx.load(self, found, |page| &mut page.read);
    }
}
