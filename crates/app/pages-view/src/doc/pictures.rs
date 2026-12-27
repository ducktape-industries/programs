//! A picture in the page: the place set down for it before its file stands in files, that place filled
//! once it does, and the picture a line's Backspace or Delete comes to.
use pages_contract::BlockId;

use super::{Doc, Row};
use crate::block::{Kind, Shape};
use crate::inline::Inline;
use crate::unsent::Saving;

impl Doc {
    pub(crate) fn awaits_a_picture(&self, block: BlockId) -> bool {
        let row = self.row(block);
        row.is_some_and(|row| row.block.kind.awaits_its_picture())
    }

    /// Whether pages holds the place `block` for a picture, or why it did not take it; none while it
    /// has yet to say.
    pub(crate) fn has_taken_a_place(&self, block: BlockId) -> Option<Result<(), String>> {
        let held = self.sync.heard.nodes().get(&block);
        let is_held = held.is_some_and(|node| node.kind.awaits_its_picture());
        match &self.saving {
            _ if is_held => Some(Ok(())),
            Saving::Refused(why) if self.sync.flight.is_none() => Some(Err(why.clone())),
            _ => None,
        }
    }

    /// Sets a place down at `at` for each picture of `names`, one under the other, and under the last
    /// a line for the writer who goes on there.
    pub(crate) fn sets_down_places(
        &mut self,
        at: BlockId,
        names: &[String],
        goes_on: bool,
    ) -> (Vec<BlockId>, Option<BlockId>) {
        let mut places: Vec<BlockId> = Vec::with_capacity(names.len());
        for name in names {
            let kind = Kind::Image { url: String::new() };
            let place = match places.last() {
                None => self.puts_at(at, kind),
                Some(above) => self.add_after(*above, kind),
            };
            let Some(place) = place else { break };
            if let Some(row) = self.row_mut(place) {
                row.reseed(Inline::plain(name.as_str()));
            }
            places.push(place);
        }
        let last = places.last().copied().filter(|_| goes_on);
        let below = last.and_then(|last| self.add_after(last, Kind::Paragraph));
        (places, below)
    }

    /// The picture called `name` stands at `url` in files. It is no act of the writer's, so no step
    /// they take back or make again leaves its place empty.
    pub(crate) fn fills(&mut self, place: BlockId, name: &str, url: &str) {
        let Some(row) = self.row_mut(place) else {
            return;
        };
        row.block.kind = Kind::Image {
            url: url.to_owned(),
        };
        if row.block.inline.text != name {
            row.reseed(Inline::plain(name));
        }
        let says = row.says();
        self.past.filled(place, &says);
    }

    /// The picture right above `id`, or right under it, that Backspace at its start or Delete at its
    /// end comes to. Backspace first makes a paragraph of any other line.
    pub(crate) fn picture_beside(&self, id: BlockId, after: bool) -> Option<BlockId> {
        let is_plain = |row: &Row| matches!(row.block.kind, Kind::Paragraph);
        let comes_to_it = after | self.row(id).is_some_and(is_plain);
        let beside = self.beside(id, after).filter(|_| comes_to_it)?;
        let is_a_picture = |row: &Row| matches!(row.block.kind, Kind::Image { .. });
        self.row(beside).is_some_and(is_a_picture).then_some(beside)
    }
}
