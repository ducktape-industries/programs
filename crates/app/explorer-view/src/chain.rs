//! The recent window: the facts of the last [`WINDOW`] finalized blocks, folded in a page at a
//! time, and a transaction as a row of any page holds it.
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::WINDOW;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockRow {
    pub height: u64,
    pub id: [u8; 32],
    pub parent: [u8; 32],
    pub time: u64,
    pub epoch: u64,
    pub proposer: Option<Vec<u8>>,
    pub txs: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TxRow {
    pub hash: [u8; 32],
    pub height: u64,
    /// its place in the block's transactions: with `height`, where it sits
    /// on the chain, which no two rows share
    pub index: u32,
    pub time: u64,
    pub signer: Vec<u8>,
    pub anchor: u64,
    pub target: String,
    pub size: u32,
    pub payload: Option<Vec<u8>>,
    pub(crate) op: Option<Description>,
    pub applied: Option<bool>,
    /// how its run ended, where the node kept its receipt
    pub receipt: Option<Receipt>,
}

impl TxRow {
    /// The op as its program described it, once the host has answered.
    pub fn op(&self) -> Option<&Description> {
        self.op.as_ref()
    }

    /// Keeps the op as described, in place of the bytes it was described from.
    pub(crate) fn say(&mut self, op: Description) {
        self.op = Some(op);
        self.payload = None;
    }

    fn told(&self) -> Option<&Description> {
        self.op.as_ref().filter(|op| !op.title.is_empty())
    }

    pub fn title(&self) -> String {
        match self.told() {
            Some(op) => op.title.clone(),
            None => view::described::sized(&self.target, u64::from(self.size)),
        }
    }

    pub(crate) fn did(&self) -> Option<String> {
        let is_asked = self.op.is_none() & self.payload.is_some();
        (!is_asked).then(|| match self.told() {
            Some(op) => op.title.clone(),
            None => crate::decode::size(u64::from(self.size)),
        })
    }

    pub(crate) fn place(&self) -> TxPlace {
        TxPlace {
            height: self.height,
            position: self.index,
        }
    }
}

fn applied(receipt: Option<&Receipt>) -> Option<bool> {
    receipt.map(|run| matches!(run.outcome, Outcome::Applied { .. }))
}

pub(crate) fn facts_row(facts: Facts) -> BlockRow {
    BlockRow {
        height: facts.height,
        id: facts.id,
        parent: facts.parent,
        time: facts.time,
        epoch: facts.epoch,
        proposer: facts.proposer,
        txs: facts.txs as usize,
    }
}

pub(crate) fn block_row(block: Block) -> BlockRow {
    BlockRow {
        height: block.height,
        id: block.id,
        parent: block.parent,
        time: block.time,
        epoch: block.epoch,
        proposer: block.proposer,
        txs: block.txs.len(),
    }
}

pub(crate) fn located(located: Located) -> TxRow {
    let tx = located.tx;
    TxRow {
        hash: tx.hash,
        height: located.height,
        index: located.position,
        time: located.time,
        signer: tx.signer,
        anchor: tx.anchor.height,
        target: tx.target,
        size: tx.size,
        payload: tx.payload,
        op: None,
        applied: applied(tx.receipt.as_ref()),
        receipt: tx.receipt,
    }
}

pub(crate) fn summary_row(summary: TxSummary) -> TxRow {
    TxRow {
        hash: summary.hash,
        height: summary.height,
        index: summary.position,
        time: summary.time,
        signer: summary.signer,
        anchor: summary.anchor.height,
        target: summary.target,
        size: summary.size,
        payload: None,
        op: None,
        applied: summary.applied,
        receipt: None,
    }
}

/// The recent window, newest first.
#[derive(Default, Serialize, Deserialize)]
pub struct Chain {
    pub blocks: Vec<BlockRow>,
    /// the archive ends inside the window: nothing older to read
    pub complete: bool,
    pub listed_from: Option<u64>,
    /// the last page was refused, in the host's words
    pub failed: Option<String>,
}

impl Chain {
    pub(crate) fn top(&self) -> Option<u64> {
        self.blocks.first().map(|block| block.height)
    }

    pub(crate) fn bottom(&self) -> Option<u64> {
        self.blocks.last().map(|block| block.height)
    }

    pub fn block(&self, height: u64) -> Option<&BlockRow> {
        let index = self.top()?.checked_sub(height)? as usize;
        self.blocks
            .get(index)
            .filter(|block| block.height == height)
    }

    pub fn unlisted_below(&self) -> Option<u64> {
        self.listed_from.filter(|from| *from > 0)
    }

    pub fn transactions(&self) -> usize {
        self.blocks.iter().map(|block| block.txs).sum()
    }

    pub(crate) fn transactions_above(&self, height: u64) -> usize {
        let above = self.blocks.iter().take_while(|block| block.height > height);
        above.map(|block| block.txs).sum()
    }

    pub(crate) fn place(&self, index: usize) -> Option<TxPlace> {
        let mut above = 0;
        for block in &self.blocks {
            let within = index - above < block.txs;
            if within {
                let position = block.txs - 1 - (index - above);
                return Some(TxPlace {
                    height: block.height,
                    position: position as u32,
                });
            }
            above += block.txs;
        }
        None
    }

    pub(crate) fn land(&mut self, before: Option<u64>, page: FactsPage) {
        self.failed = None;
        self.listed_from = page.listed_from;
        let Some(oldest) = page.blocks.last().map(|block| block.height) else {
            self.complete |= before.is_some();
            return;
        };
        let reached_bottom = page.listed_from.is_none_or(|from| oldest <= from);
        let blocks: Vec<BlockRow> = page.blocks.into_iter().map(facts_row).collect();
        match (before, self.top()) {
            (Some(_), _) => {
                self.blocks.extend(blocks);
                self.complete = reached_bottom;
            }
            (None, Some(top)) if blocks.last().is_some_and(|b| b.height <= top + 1) => {
                let fresh = blocks.iter().take_while(|b| b.height > top).count();
                let mut merged: Vec<_> = blocks.into_iter().take(fresh).collect();
                merged.append(&mut self.blocks);
                self.blocks = merged;
            }
            (None, _) => {
                self.blocks = blocks;
                self.complete = reached_bottom;
            }
        }
        self.blocks.truncate(WINDOW);
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line<'a> {
    Block(&'a BlockRow),
    Empty { newest: u64, oldest: u64 },
}

pub(crate) fn lines(blocks: &[BlockRow], rows: usize) -> Vec<Line<'_>> {
    let mut lines = Vec::new();
    let mut at = 0;
    while at < blocks.len() && lines.len() < rows {
        let run = blocks[at..]
            .iter()
            .take_while(|block| block.txs == 0)
            .count();
        if run >= 2 {
            let (newest, oldest) = (blocks[at].height, blocks[at + run - 1].height);
            lines.push(Line::Empty { newest, oldest });
            at += run;
        } else {
            lines.push(Line::Block(&blocks[at]));
            at += 1;
        }
    }
    lines
}
