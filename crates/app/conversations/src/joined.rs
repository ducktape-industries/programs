//! What a message says after two edits written over the same blocks: the words each changed, where
//! both changed the same ones the earlier edit's first, and the files neither took off, below them.
use conversations_contract::message::Attachment;

use crate::{Block, every_block, parse_message, typed_text};

pub(crate) fn says_the_same(one: &[Block], other: &[Block]) -> bool {
    (typed_text(one) == typed_text(other)) & (files(one) == files(other))
}

pub(crate) fn of(over: &[Block], stands: &[Block], written: &[Block]) -> Vec<Block> {
    let [began, now, said] = [over, stands, written].map(typed_text);
    let text = both_edits::both(&began, &now, &said);
    let mut blocks = match text.trim().is_empty() {
        true => Vec::new(),
        false => parse_message(&text),
    };
    let [began, now, said] = [over, stands, written].map(files);
    let is_taken_off = |file: &Attachment| began.contains(file) & !said.contains(file);
    let is_added = |file: &Attachment| !began.contains(file) & !now.contains(file);
    let kept = now.iter().filter(|file| !is_taken_off(file));
    let added = said.iter().filter(|file| is_added(file));
    blocks.extend(kept.chain(added).cloned().map(Block::Attachment));
    blocks.push(Block::Citations(crate::citations::sources(written)));
    blocks
}

fn files(blocks: &[Block]) -> Vec<Attachment> {
    every_block(blocks)
        .filter_map(|block| match block {
            Block::Attachment(file) => Some(file.clone()),
            _ => None,
        })
        .collect()
}
