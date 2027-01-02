//! The day a repository was last active. forge says it by its block, so a draw notes each block whose
//! time it lacks, and the node is asked for that once the draw is done.
use std::collections::{BTreeMap, BTreeSet};

use view::design::wanted::Wanted;
use view::methods::{ChainFacts, FactsAsk, FactsPage};
use view::prelude::*;

use crate::Forge;

const TO_COME: &str = "…";

enum Moment {
    Asked,
    At(u64),
    /// The node lists its blocks from a later one on, or could not say.
    Unlisted,
}

#[derive(Default)]
pub(crate) struct Moments {
    told: BTreeMap<u64, Moment>,
    missing: Wanted<BTreeSet<u64>>,
}

impl Moments {
    pub(crate) fn day(&self, height: u64) -> Option<String> {
        match self.told.get(&height) {
            Some(Moment::At(time)) => Some(design::day(*time)),
            Some(Moment::Unlisted) => None,
            Some(Moment::Asked) => Some(TO_COME.to_owned()),
            None => {
                self.missing.note(|missing| missing.insert(height));
                Some(TO_COME.to_owned())
            }
        }
    }

    fn hear(&mut self, height: u64, page: Result<FactsPage, Error>) {
        let blocks = page.map(|page| page.blocks).unwrap_or_default();
        let its_own = blocks.iter().find(|block| block.height == height);
        let moment = its_own.map_or(Moment::Unlisted, |block| Moment::At(block.time));
        self.told.insert(height, moment);
    }
}

impl Forge {
    pub(crate) fn follow_moments(&mut self, cx: &mut Context<Self>) {
        cx.heed(
            &self.moments.missing,
            |forge, missing: BTreeSet<u64>, cx| {
                for height in missing {
                    forge.asks_when(height, cx);
                }
            },
        )
        .detach();
    }

    fn asks_when(&mut self, height: u64, cx: &mut Context<Self>) {
        self.moments.told.insert(height, Moment::Asked);
        let page = cx.host().ask::<ChainFacts>(FactsAsk {
            before: height.checked_add(1),
            limit: 1,
        });
        cx.land(page, move |forge, page, cx| {
            if let Err(refused) = &page {
                cx.log_refused("when a repository was last active", refused);
            }
            forge.moments.hear(height, page);
            cx.notify();
        })
        .detach();
    }
}
