//! What just happened to the page in view, each told once as it lands: another account's edit
//! lights its words under its name, a comment rises over its block, a to-do turned sweeps the
//! title's ring. What is no longer drawn is forgotten, so coming back to it shows nothing again.
use std::collections::BTreeMap;

use conversations_contract::{Block, Mark, MsgRow, PageRequest, Principal, document};
use pages_contract::{BlockId, Change, Event, Kind, PageId, TITLE};
use view::accounts::Names;
use view::prelude::*;

use crate::doc::{Row, Todos};
use crate::page_lines;
use crate::{Kit, Lane, Pages, Side};

const OPENING_COLUMNS: usize = 120;
const LONGEST_WORD_COLUMNS: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edited {
    pub(crate) by: u64,
    pub(crate) seq: u64,
}

/// A comment just made: who said it and how it opens, once read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) seq: u64,
    pub(crate) opening: Option<(Principal, String)>,
}

/// The page's to-dos now, and as they were before the last one turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Done {
    pub(crate) now: Todos,
    pub(crate) was: Option<Todos>,
}

/// What stands around the page: as it changes the app draws the page's lines anew, where each light
/// would play again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Room {
    lane: Option<Lane>,
    alone: bool,
}

#[derive(Default)]
pub(crate) struct Fresh {
    pub(crate) edits: BTreeMap<BlockId, Edited>,
    pub(crate) said: BTreeMap<BlockId, Said>,
    reads_said: BTreeMap<BlockId, Task<()>>,
    todos: Option<(PageId, Todos)>,
    turned: Option<Todos>,
    room: Option<Room>,
}

fn rewrites(change: &Change) -> Option<BlockId> {
    let counts_on = |kind: &Kind| matches!(kind, Kind::Numbered { .. });
    match change {
        Change::Kind { kind, .. } if counts_on(kind) => None,
        Change::Inserted(block) => Some(block.id),
        Change::Text { block, .. } | Change::Marked { block, .. } | Change::Kind { block, .. } => {
            Some(*block)
        }
        Change::Checked { .. } | Change::Removed { .. } | Change::Moved { .. } => None,
    }
}

fn draws(row: &Row, block: BlockId) -> bool {
    let mut inside = row.children.iter().filter(|_| !row.is_folded());
    page_lines::own_line(row, block).is_some() || inside.any(|child| draws(child, block))
}

async fn spoken(host: Host, page: PageId, seq: u64) -> Result<Option<(MsgRow, Names)>, Error> {
    let Some(row) = message(host.clone(), page, seq).await? else {
        return Ok(None);
    };
    let mentioned = conversations_contract::attributed::mentioned(&row.blocks);
    let names = view::accounts::named(&host, mentioned).await?;
    Ok(Some((row, names)))
}

pub(crate) fn columns(words: &str) -> usize {
    words.chars().map(column_of).sum()
}

fn column_of(letter: char) -> usize {
    match letter.is_ascii() {
        true => 1,
        false => 2,
    }
}

fn cut_between_words(words: &str, most: usize) -> &str {
    let mut taken = 0;
    let end = words.char_indices().find(|(_, letter)| {
        taken += column_of(*letter);
        taken > most
    });
    let Some((end, _)) = end else {
        return words;
    };
    if words[end..].starts_with(' ') {
        return &words[..end];
    }
    let kept = &words[..end];
    let broken_word = kept.rfind(' ').map(|space| kept.split_at(space));
    match broken_word {
        Some((whole, broken)) if columns(broken) <= LONGEST_WORD_COLUMNS => whole,
        _ => kept,
    }
}

fn without_the_readers_own_name(blocks: &[Block], reader: Option<u64>) -> Vec<Block> {
    let mut blocks = blocks.to_vec();
    if let Some(Block::Paragraph(spans)) = blocks.first_mut() {
        let calls_the_reader = |mark: &Mark| match mark {
            Mark::Mention(principal) => reader.is_some() && principal.account() == reader,
            _ => false,
        };
        let opens_with_it = (spans.first()).is_some_and(|s| s.marks.iter().any(calls_the_reader));
        if opens_with_it {
            spans.remove(0);
        }
    }
    blocks
}

fn opening(blocks: &[Block], names: &Names, reader: Option<u64>) -> String {
    let lead = document::lead(&without_the_readers_own_name(blocks, reader), names);
    let lead = match lead.words.is_empty() {
        true => document::lead(blocks, names),
        false => lead,
    };
    let words = lead.words.trim_start_matches([',', ':', ' ']);
    let kept = cut_between_words(words, OPENING_COLUMNS);
    match lead.goes_on || kept.len() < words.len() {
        true => format!("{}…", kept.trim_end_matches(['.', ',', ':', ';', '•', ' '])),
        false => kept.to_owned(),
    }
}

async fn message(host: Host, page: PageId, seq: u64) -> Result<Option<MsgRow>, Error> {
    let quoted = host
        .query(conversations_contract::ask::Quotes {
            sources: vec![(pages_contract::discussed::resource(page), seq)],
            page: PageRequest::first(1),
        })
        .await?;
    Ok(quoted.items.into_iter().find_map(|(_, row)| row))
}

impl Fresh {
    pub(crate) fn edited(&self, row: &Row, line: usize) -> Option<Edited> {
        let on_line = row.lines.get(line).into_iter();
        let cells = on_line.flat_map(|line| {
            let cells = line.cells.iter().map(|cell| &cell.id);
            std::iter::once(&line.id).chain(cells)
        });
        let whole = (line == 0).then_some(&row.id);
        (whole.into_iter().chain(cells))
            .filter_map(|block| self.edits.get(block))
            .max_by_key(|edited| edited.seq)
            .copied()
    }

    pub(crate) fn said(&self, block: BlockId) -> Option<&Said> {
        self.said.get(&block)
    }

    pub(crate) fn newest_said(&self) -> Option<(BlockId, &Said)> {
        let said = self.said.iter().map(|(block, said)| (*block, said));
        said.max_by_key(|(_, said)| said.seq)
    }
}

impl Pages {
    pub(crate) fn in_view(&self, block: BlockId) -> bool {
        let Some(doc) = &self.doc else {
            return false;
        };
        let seen = self.open_page.contents.seen_of(doc.page.id);
        let at = doc.laid().place(block).map(|place| place.line);
        let is_drawn = || doc.around(block).iter().any(|row| draws(row, block));
        seen.zip(at).is_some_and(|(seen, at)| seen.contains(&at)) && is_drawn()
    }

    /// Whether `block` is on a line on screen or a screen from it, folded away or not.
    pub(crate) fn is_near(&self, block: BlockId) -> bool {
        let Some(doc) = &self.doc else {
            return false;
        };
        let seen = self.open_page.contents.seen_of(doc.page.id);
        let at = doc.laid().place(block).map(|place| place.line);
        seen.zip(at).is_some_and(|(seen, at)| {
            let screen = seen.len();
            (seen.start.saturating_sub(screen)..seen.end + screen).contains(&at)
        })
    }

    pub(crate) fn told(&self, k: &Kit) -> Option<&Fresh> {
        k.tells.then_some(&self.open_page.fresh)
    }

    pub(crate) fn done_of(&self, row: &Row, k: &Kit) -> Option<Done> {
        let now = self.doc.as_ref()?.todos();
        let was = self.told(k).and_then(|fresh| fresh.turned);
        (row.id == TITLE && now.of > 0).then_some(Done { now, was })
    }

    fn room(&self, lane: Option<Lane>) -> Room {
        Room {
            lane,
            alone: matches!(self.side, Side::None),
        }
    }

    pub(crate) fn tells_in(&self, lane: Option<Lane>) -> bool {
        let is_the_same = self.open_page.fresh.room == Some(self.room(lane));
        if !is_the_same {
            (self.another_room).note(|noted| !std::mem::replace(noted, true));
        }
        is_the_same
    }

    pub(crate) fn settle_fresh(&mut self, cx: &App) {
        let room = self.room(crate::ui::blocks::lane_beside(self, cx));
        let fresh = &mut self.open_page.fresh;
        if fresh.room.replace(room) != Some(room) {
            *fresh = Fresh {
                room: Some(room),
                todos: fresh.todos,
                ..Fresh::default()
            };
        }
        let Some(doc) = &self.doc else {
            return;
        };
        let (page, now) = (doc.page.id, doc.todos());
        let was = self.open_page.fresh.todos.replace((page, now));
        if let Some((_, was)) = was.filter(|(of, was)| *of == page && *was != now) {
            self.open_page.fresh.turned = self.in_view(TITLE).then_some(was);
        }
    }

    pub(crate) fn forget_undrawn(&mut self) {
        let mut fresh = std::mem::take(&mut self.open_page.fresh);
        fresh.edits.retain(|block, _| self.in_view(*block));
        fresh.said.retain(|block, _| self.in_view(*block));
        (fresh.reads_said).retain(|block, _| fresh.said.contains_key(block));
        fresh.turned = fresh.turned.filter(|_| self.in_view(TITLE));
        self.open_page.fresh = fresh;
    }

    pub(crate) fn tell_edits<'a>(&mut self, landed: impl Iterator<Item = &'a Event>) {
        for event in landed.filter(|event| Some(event.by) != self.me) {
            for block in event.changes.iter().filter_map(rewrites) {
                if self.in_view(block) {
                    let (by, seq) = (event.by, event.seq);
                    self.open_page.fresh.edits.insert(block, Edited { by, seq });
                }
            }
        }
    }

    pub(crate) fn tell_comments(
        &mut self,
        page: PageId,
        newest_on_each_block: &BTreeMap<BlockId, u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(parts) = self.open_page.talk.parts.ready() else {
            return;
        };
        let newest = parts.iter().map(|part| part.head).max().unwrap_or_default();
        let heard = self.open_page.talk.newest_heard.replace(newest);
        let Some(heard) = heard else {
            return;
        };
        let just_said = newest_on_each_block.iter().filter(|(_, seq)| **seq > heard);
        for (&block, &seq) in just_said {
            let is_open = self.open_page.talk.open == Some(block);
            let is_told = self.in_view(block) & !is_open;
            if !is_told {
                continue;
            }
            let said = Said { seq, opening: None };
            self.open_page.fresh.said.insert(block, said);
            let read = cx.land(spoken(cx.host(), page, seq), move |view, read, cx| {
                view.comment_read(block, read, cx)
            });
            self.open_page.fresh.reads_said.insert(block, read);
        }
    }

    fn comment_read(
        &mut self,
        block: BlockId,
        read: Result<Option<(MsgRow, Names)>, Error>,
        cx: &mut Context<Self>,
    ) {
        let row = match read {
            Ok(row) => row,
            Err(refusal) => {
                cx.log_refused("a comment just made", &refusal);
                None
            }
        };
        let told = row
            .filter(|(row, _)| !row.deleted && (row.author.account() != self.me))
            .map(|(row, names)| {
                let opening = opening(&row.blocks, &names, self.me);
                (row.author, opening)
            });
        match told {
            None => self.forget_comment(block),
            told => {
                let said = self.open_page.fresh.said.entry(block);
                said.and_modify(|said| said.opening = told);
            }
        }
        cx.notify();
    }

    pub(crate) fn forget_comment(&mut self, block: BlockId) {
        self.open_page.fresh.said.remove(&block);
        self.open_page.fresh.reads_said.remove(&block);
    }
}

#[cfg(test)]
mod tests;
