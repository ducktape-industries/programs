//! What just happened to the page in view, each told once as it lands: another account's edit
//! lights its words under its name, a comment rises over its block, a to-do turned sweeps the
//! title's ring. What is no longer drawn is forgotten, so coming back to it shows nothing again.
use std::collections::BTreeMap;

use conversations_contract::{MsgRow, PageRequest, Principal};
use pages_contract::{BlockId, Change, Event, PageId, TITLE};
use view::prelude::*;

use crate::block::Kind;
use crate::doc::{Row, Todos};
use crate::page_lines::{self, Line};
use crate::{Pages, Side};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Edited {
    pub(crate) by: u64,
    pub(crate) seq: u64,
}

/// A comment just made: whether it is its block's first, and who said what once read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Said {
    pub(crate) seq: u64,
    pub(crate) first: bool,
    pub(crate) words: Option<(Principal, String)>,
}

/// The page's to-dos now, and as they were before the last one turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Done {
    pub(crate) now: Todos,
    pub(crate) was: Option<Todos>,
}

/// What stands around the page: as it changes the app draws the page's lines anew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Room {
    lane: bool,
    alone: bool,
}

#[derive(Default)]
pub(crate) struct Fresh {
    edits: BTreeMap<BlockId, Edited>,
    said: BTreeMap<BlockId, Said>,
    todos: Option<(PageId, Todos)>,
    turned: Option<Todos>,
    room: Option<Room>,
}

fn rewrites(change: &Change) -> Option<BlockId> {
    match change {
        Change::Inserted(block) => Some(block.id),
        Change::Text { block, .. } | Change::Marked { block, .. } | Change::Kind { block, .. } => {
            Some(*block)
        }
        Change::Checked { .. } | Change::Removed { .. } | Change::Moved { .. } => None,
    }
}

fn draws(row: &Row, block: BlockId) -> bool {
    let is_open = matches!(row.block.kind, Kind::Toggle { open: true });
    (row.id == block) | (is_open && row.children.iter().any(|child| draws(child, block)))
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
        let cells = on_line.flat_map(|(line, cells)| std::iter::once(line).chain(cells));
        let whole = (line == 0).then_some(&row.id);
        (whole.into_iter().chain(cells))
            .filter_map(|block| self.edits.get(block))
            .max_by_key(|edited| edited.seq)
            .copied()
    }

    pub(crate) fn said(&self, block: BlockId) -> Option<&Said> {
        self.said.get(&block)
    }
}

impl Pages {
    fn in_view(&self, block: BlockId) -> bool {
        let Some(doc) = &self.doc else {
            return false;
        };
        let seen = self.contents.seen_of(doc.page.id);
        let line = page_lines::line_of(&doc.rows, block);
        let at = line.and_then(|line| page_lines::position(&doc.laid(), line));
        let is_drawn =
            matches!(line, Some(Line::Table(..))) || doc.rows.iter().any(|row| draws(row, block));
        is_drawn && seen.zip(at).is_some_and(|(seen, at)| seen.contains(&at))
    }

    pub(crate) fn done_of(&self, row: &Row) -> Option<Done> {
        let now = self.doc.as_ref()?.todos();
        let was = self.fresh.turned;
        (row.id == TITLE && now.of > 0).then_some(Done { now, was })
    }

    pub(crate) fn settle_fresh(&mut self) {
        let room = Room {
            lane: self.lane_shown,
            alone: matches!(self.side, Side::None),
        };
        if self.fresh.room.replace(room) != Some(room) {
            self.fresh.edits.clear();
            self.fresh.said.clear();
            self.fresh.turned = None;
        }
        let Some(doc) = &self.doc else {
            return;
        };
        let (page, now) = (doc.page.id, doc.todos());
        let was = self.fresh.todos.replace((page, now));
        if let Some((_, was)) = was.filter(|(of, was)| *of == page && *was != now) {
            self.fresh.turned = self.in_view(TITLE).then_some(was);
        }
    }

    pub(crate) fn forget_undrawn(&mut self) {
        let mut fresh = std::mem::take(&mut self.fresh);
        fresh.edits.retain(|block, _| self.in_view(*block));
        fresh.said.retain(|block, _| self.in_view(*block));
        fresh.turned = fresh.turned.filter(|_| self.in_view(TITLE));
        self.fresh = fresh;
    }

    pub(crate) fn tell_edits<'a>(&mut self, landed: impl Iterator<Item = &'a Event>) {
        for event in landed.filter(|event| Some(event.by) != self.me) {
            for block in event.changes.iter().filter_map(rewrites) {
                if self.in_view(block) {
                    let (by, seq) = (event.by, event.seq);
                    self.fresh.edits.insert(block, Edited { by, seq });
                }
            }
        }
    }

    pub(crate) fn tell_comments(
        &mut self,
        page: PageId,
        newest_on_each_block: &[(BlockId, u64)],
        cx: &mut Context<Self>,
    ) {
        let Some(parts) = self.talk.parts.ready() else {
            return;
        };
        let newest = parts.iter().map(|part| part.head).max().unwrap_or_default();
        let heard = self.talk.page_and_newest_heard.replace((page, newest));
        let Some((_, heard)) = heard.filter(|(of, _)| *of == page) else {
            return;
        };
        let just_said = newest_on_each_block
            .iter()
            .copied()
            .filter(|(_, seq)| *seq > heard);
        for (block, seq) in just_said {
            let is_open = self.talk.open == Some(block);
            let is_told = self.in_view(block) & !is_open;
            if !is_told {
                continue;
            }
            let said = Said {
                seq,
                first: !self.talk.commenters.contains_key(&block),
                words: None,
            };
            self.fresh.said.insert(block, said);
            cx.land(message(cx.host(), page, seq), move |view, read, cx| {
                view.comment_read(block, seq, read, cx)
            })
            .detach();
        }
    }

    fn comment_read(
        &mut self,
        block: BlockId,
        seq: u64,
        read: Result<Option<MsgRow>, Error>,
        cx: &mut Context<Self>,
    ) {
        let row = match read {
            Ok(row) => row,
            Err(refusal) => {
                cx.log_refused("a comment just made", &refusal);
                None
            }
        };
        let words = row
            .filter(|row| !row.deleted && (row.author.account() != self.me))
            .map(|row| {
                let line = conversations_contract::document::one_line(&row.blocks, &self.roster);
                (row.author, line)
            });
        if self.fresh.said(block).is_none_or(|told| told.seq != seq) {
            return;
        }
        match words {
            None => self.forget_comment(block),
            words => {
                self.fresh
                    .said
                    .entry(block)
                    .and_modify(|told| told.words = words);
            }
        }
        cx.notify();
    }

    pub(crate) fn forget_comment(&mut self, block: BlockId) {
        self.fresh.said.remove(&block);
    }
}

#[cfg(test)]
mod tests;
