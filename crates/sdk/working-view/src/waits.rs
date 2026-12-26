//! What the words of a wait need beside the wait itself, kept current for one view: when each block
//! waited for comes, by the node's tip, and what the program of each link waited on calls it. The
//! view hands `follow_waits` exactly the waits it draws.
use std::collections::BTreeSet;

use view::block_clock::BlockClock;
use view::labels::Labels;
use view::prelude::*;

use crate::Hold;

#[derive(Default)]
pub struct Waits {
    chain: String,
    labels: Labels,
    blocks: BTreeSet<u64>,
    clock: Option<BlockClock>,
    asked: Option<Task<()>>,
}

/// What says waits, a view or an entity it draws, and where it keeps what their words need.
pub trait SaysWaits: 'static {
    fn waits(&mut self) -> &mut Waits;
}

pub fn follow_waits<V: SaysWaits>(
    view: &mut V,
    chain: &str,
    holds: Vec<Hold>,
    cx: &mut Context<V>,
) {
    let mut links = Vec::new();
    let mut blocks = BTreeSet::new();
    for hold in holds {
        match hold {
            Hold::Link(link) => links.push(link),
            Hold::Block(block) => {
                blocks.insert(block);
            }
            Hold::Account(_) | Hold::Accounts(_) | Hold::Message { .. } | Hold::Words(_) => {}
        }
    }
    let waits = view.waits();
    if waits.chain != chain {
        *waits = Waits {
            chain: chain.to_owned(),
            ..Waits::default()
        };
    }
    let limit = links.len() as u64;
    let of: fn(&mut V) -> &mut Labels = |view| &mut view.waits().labels;
    waits.labels.show(chain, links, limit, cx, of);
    let asked_of_each = blocks.is_subset(&waits.blocks);
    waits.blocks = blocks;
    if asked_of_each {
        return;
    }
    let host = cx.host();
    let tip = async move { BlockClock::read(&host).await };
    let landed = cx.land(tip, |view: &mut V, tip, cx| match tip {
        Ok(tip) => {
            view.waits().clock = Some(tip);
            cx.notify();
        }
        Err(refusal) => {
            view.waits().blocks.clear();
            let why = format!("the time of a block waited for refused: {refusal}");
            cx.host().log(why);
        }
    });
    view.waits().asked = Some(landed);
}

impl Waits {
    pub fn chain(&self) -> &str {
        &self.chain
    }

    pub fn ticked(&mut self, height: u64, time: u64) -> bool {
        let Some(said) = self.clock else {
            return false;
        };
        let tip = BlockClock {
            height,
            time,
            ..said
        };
        let corrects = self
            .blocks
            .iter()
            .any(|block| tip.corrects_by_a_minute_or_a_day(&said, *block));
        if corrects {
            self.clock = Some(tip);
        }
        corrects
    }

    pub(crate) fn time_of(&self, block: u64) -> String {
        match &self.clock {
            Some(clock) => format!("about {}", clock.at(block)),
            None => "a set time".to_owned(),
        }
    }

    pub(crate) fn called(&self, link: &str) -> String {
        self.labels.shown(link)
    }
}
