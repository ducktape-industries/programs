//! A page's discussion, kept by conversations: the page's own conversation and one at each block
//! (`pages_contract::discussed`), each drawn by conversations-view: a block's in a box under the block, the
//! page's in the side panel; each block's count from `Parts`; `@name` marks.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use mention_view::MentionChoice;
use pages_contract::{BlockId, Marked, PageId, Style, TITLE};
use view::accounts::Principal;
use view::faces::Faces;
use view::prelude::*;

use crate::Pages;
use crate::block::Shape;
use crate::doc::Row;
use crate::find::Place;
use crate::focus::Focus;
use crate::page_lines::{self, Beside, Line, drawn_at};

/// Who commented on one block, newest head of its conversation asked, oldest commenter first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Commenters {
    pub(crate) asked: u64,
    pub(crate) by: Vec<u64>,
}

#[derive(Default)]
enum Jump {
    #[default]
    Idle,
    Resolving {
        _read: Task<()>,
    },
    To(u64),
}

#[derive(Default)]
pub(crate) struct Talk {
    jump: Jump,
    pub(crate) parts: Reread<Vec<conversations_contract::PartHead>>,
    pub(crate) is_page_spoken_on: Reread<bool>,
    /// Each block with comments, and its newest.
    heads: BTreeMap<BlockId, u64>,
    pub(crate) commenters: BTreeMap<BlockId, Commenters>,
    reads_commenters: BTreeMap<BlockId, Task<()>>,
    pub(crate) newest_heard: Option<u64>,
    pub(crate) open: Option<BlockId>,
    pub(crate) stopped: bool,
    pub(crate) opened_to_write: bool,
}

impl Talk {
    pub(crate) fn cancel_jump(&mut self) {
        self.jump = Jump::Idle;
    }

    pub(crate) fn destination(&self) -> Option<u64> {
        match self.jump {
            Jump::To(seq) => Some(seq),
            _ => None,
        }
    }
}

fn name_ends(byte: u8) -> bool {
    !(byte.is_ascii_alphanumeric() | matches!(byte, b'-' | b'_' | b'.'))
}

fn called(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut called = Vec::new();
    let mut at = 0;
    while let Some(found) = text[at..].find('@') {
        let start = at + found + 1;
        let rest = &text[start..];
        let len = rest.bytes().position(name_ends).unwrap_or(rest.len());
        let name = rest[..len].trim_end_matches('.');
        at = start + name.len();
        if !name.is_empty() {
            called.push((start - 1..at, name));
        }
    }
    called
}

pub(crate) async fn marked(host: &Host, text: &str) -> Result<Vec<Marked>, Error> {
    let called = called(text);
    if called.is_empty() {
        return Ok(Vec::new());
    }
    let names = called.iter().map(|(_, name)| (*name).to_owned());
    let references = names.map(identity_contract::Reference::Name).collect();
    let accounts = host
        .query(identity_contract::ask::Resolve { references })
        .await?;
    let marks = called.into_iter().zip(accounts);
    let marks = marks.filter_map(|((at, _), account)| {
        Some(Marked {
            start: at.start as u32,
            end: at.end as u32,
            style: Style::Mention(format!("<@{}>", account?)),
        })
    });
    Ok(marks.collect())
}

async fn stored(host: Host) -> Result<Rc<conversations_contract::view::Stored>, Error> {
    let names = host
        .query_all(|page| conversations_contract::ask::Renamed { page })
        .await?;
    Ok(Rc::new(conversations_contract::view::Stored::of(names)))
}

async fn parts(
    host: Host,
    page: Option<PageId>,
) -> Result<Vec<conversations_contract::PartHead>, Error> {
    let Some(page) = page else {
        return Ok(Vec::new());
    };
    let resource = pages_contract::discussed::resource(page);
    host.query_all(|page| conversations_contract::ask::Parts {
        resource: resource.clone(),
        page,
    })
    .await
}

/// Whether anyone commented on the page itself, which `Parts` never lists: a notice of an edit or of
/// a block's comment is told there too, and `Started` leaves both out.
async fn is_page_spoken_on(host: Host, page: Option<PageId>) -> Result<bool, Error> {
    let Some(page) = page else {
        return Ok(false);
    };
    let started = conversations_contract::ask::Started {
        at: conversations_contract::Address::of(pages_contract::discussed::resource(page)),
        after: 0,
        before: None,
        limit: 1,
    };
    Ok(!host.query(started).await?.is_empty())
}

async fn commenters(host: Host, page: PageId, block: BlockId) -> Result<Vec<u64>, Error> {
    let asked = conversations_contract::ask::Writers {
        at: pages_contract::discussed::block_address(page, block),
        page: conversations_contract::PageRequest::default(),
    };
    let mut writers = host.query(asked).await?.items;
    writers.sort_by_key(|writer| writer.first);
    let by = writers.iter().filter_map(|writer| writer.who.account());
    Ok(by.collect())
}

fn block_of(part: &conversations_contract::PartHead) -> Option<BlockId> {
    match part.anchor.as_slice() {
        [part] if part.kind == pages_contract::discussed::BLOCK => part.id.parse().ok(),
        _ => None,
    }
}

impl Pages {
    pub(crate) fn read_discussion(&mut self, cx: &mut Context<Self>) {
        self.read_presence(cx);
        self.read_parts(cx);
        self.read_spoken_on(cx);
        self.read_stored(cx);
        self.read_working(cx);
    }

    pub(crate) fn stored(&self) -> Rc<conversations_contract::view::Stored> {
        self.stored.ready().cloned().unwrap_or_default()
    }

    pub(crate) fn read_parts(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.open_page.talk.parts,
            |view, reading| parts(reading.host(), view.shown_page()),
            Self::read_parts,
            Self::hear_parts,
        );
    }

    fn read_spoken_on(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.open_page.talk.is_page_spoken_on,
            |view, reading| is_page_spoken_on(reading.host(), view.shown_page()),
            Self::read_spoken_on,
        );
    }

    fn read_stored(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.stored,
            |_, reading| stored(reading.host()),
            Self::read_stored,
            Self::settle_pictures,
        );
    }

    fn hear_parts(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let parts = self.open_page.talk.parts.ready().into_iter().flatten();
        let heads: BTreeMap<BlockId, u64> = parts
            .filter_map(|part| Some((block_of(part)?, part.head)))
            .collect();
        self.tell_comments(page, &heads, cx);
        let talk = &mut self.open_page.talk;
        talk.commenters.retain(|block, _| heads.contains_key(block));
        (talk.reads_commenters).retain(|block, _| heads.contains_key(block));
        talk.heads = heads;
        self.read_commenters(cx);
    }

    /// Asks who commented on each block on screen or a screen from it, unless its newest comment
    /// was there as it was last asked.
    pub(crate) fn read_commenters(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let talk = &self.open_page.talk;
        let asked = |block: &BlockId| talk.commenters.get(block).map_or(0, |known| known.asked);
        let moved = talk
            .heads
            .iter()
            .filter(|(block, head)| asked(block) < **head);
        let read: Vec<(BlockId, u64)> = moved
            .filter(|(block, _)| self.is_near(**block))
            .map(|(block, head)| (*block, *head))
            .collect();
        let talk = &mut self.open_page.talk;
        for (block, head) in read {
            talk.commenters.entry(block).or_default().asked = head;
            let read = commenters(cx.host(), page, block);
            let read = cx.land(read, move |view, answer, cx| {
                let known = view.open_page.talk.commenters.entry(block).or_default();
                match answer {
                    Ok(by) => {
                        known.by = by;
                        cx.notify();
                    }
                    Err(refusal) => {
                        known.asked = 0;
                        cx.log_refused("who commented on a block", &refusal);
                    }
                }
            });
            talk.reads_commenters.insert(block, read);
        }
    }

    pub(crate) fn discussed_blocks(&self) -> BTreeMap<BlockId, usize> {
        let mut counts = BTreeMap::new();
        for part in self.open_page.talk.parts.ready().into_iter().flatten() {
            if let Some(block) = block_of(part) {
                *counts.entry(block).or_default() += part.count as usize;
            }
        }
        counts
    }

    pub(crate) fn comments_beside(&self) -> BTreeMap<Beside, BTreeMap<BlockId, usize>> {
        let mut found: BTreeMap<Beside, BTreeMap<BlockId, usize>> = BTreeMap::new();
        let Some(doc) = &self.doc else { return found };
        let commented = self.discussed_blocks().into_iter();
        for (block, count) in commented.filter(|(_, count)| *count > 0) {
            if let Some(at) = drawn_at(doc.around(block), block) {
                found.entry(at).or_default().insert(block, count);
            }
        }
        found
    }

    pub(crate) fn only_on_blocks(&self) -> Option<usize> {
        let on_page = *self.open_page.talk.is_page_spoken_on.ready()?;
        let on_blocks: usize = self.discussed_blocks().values().sum();
        (!on_page && on_blocks > 0).then_some(on_blocks)
    }

    pub(crate) fn open_message(
        &mut self,
        page: PageId,
        block: Option<BlockId>,
        seq: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(block) = block else {
            return self.show_message(seq);
        };
        let at = pages_contract::discussed::block_address(page, block);
        let host = cx.host();
        let read = async move {
            conversations_contract::parent_activity(at, seq, |q| host.query(q), |q| host.query(q))
                .await
        };
        let task = cx.land(read, |view, result, cx| {
            view.open_page.talk.cancel_jump();
            match result {
                Ok(Some(seq)) => view.show_message(seq),
                Ok(None) => view.note = Some(say!(this_comment_is_not_in).into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        });
        self.open_page.talk.jump = Jump::Resolving { _read: task };
    }

    fn show_message(&mut self, seq: u64) {
        self.side = crate::Side::Discussion;
        self.open_page.talk.jump = Jump::To(seq);
    }

    pub(crate) fn discussion_asked(&mut self, asked: &view::FrameAsked, cx: &mut Context<Self>) {
        use conversations_contract::frame::{self, LANDED, Landed};
        use view::methods::{FrameAnswer, FrameAnswering};

        if let Some(ask) = asked.ask {
            let body = Vec::new();
            let answer = cx.host().ask::<FrameAnswer>(FrameAnswering { ask, body });
            cx.spawn(async move |_, _| {
                let _ = answer.await;
            })
            .detach();
            return;
        }
        if asked.kind != LANDED {
            return;
        }
        let Some(landed) = frame::decode::<Landed>(&asked.body) else {
            return;
        };
        let Some(doc) = &self.doc else { return };
        let here =
            conversations_contract::Address::of(pages_contract::discussed::resource(doc.page.id));
        let taken = landed.at == here && self.open_page.talk.destination() == Some(landed.seq);
        if taken {
            self.open_page.talk.cancel_jump();
            cx.notify();
        }
    }

    pub(crate) fn embedded_conversation_link(&self, block: Option<BlockId>) -> Option<String> {
        let page = self.doc.as_ref()?.page.id;
        let at = pages_contract::discussed::block_address(page, block.unwrap_or(TITLE));
        let seq = match block {
            None => self.open_page.talk.destination(),
            Some(_) => None,
        };
        let path = conversations_contract::link::path(&at, seq);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, conversations_contract::PROGRAM, &path)
    }

    pub(crate) fn open_comments(&mut self, block: BlockId, cx: &mut Context<Self>) {
        self.open_page.talk.cancel_jump();
        self.open_page.talk.stopped = false;
        let opens = self.open_page.talk.open != Some(block);
        self.open_page.talk.open = opens.then_some(block);
        match opens {
            true => self.brings_the_box_to_sight(block),
            false => self.open_page.sight.rests(),
        }
        self.forget_comment(block);
        self.open_page.talk.opened_to_write = true;
        self.open_page.focus.lets_go();
        cx.notify();
    }

    pub(crate) fn show_comments(&mut self, block: BlockId) {
        self.open_page.talk.stopped = false;
        self.open_page.talk.open = Some(block);
        self.open_page.talk.opened_to_write = false;
        self.turns_to_the_box(block);
        self.forget_comment(block);
    }

    fn brings_the_box_to_sight(&mut self, block: BlockId) {
        match self.in_view(self.foot_of(block)) {
            true => self.open_page.sight.opens(),
            false => self.turns_to_the_box(block),
        }
    }

    fn turns_to_the_box(&mut self, block: BlockId) {
        self.turn_to(self.foot_of(block));
        self.open_page.sight.opens_turned_to();
    }

    fn foot_of(&self, block: BlockId) -> BlockId {
        let row = self.doc.as_ref().and_then(|doc| doc.row(block));
        row.map_or(block, Row::foot)
    }

    pub(crate) fn close_comments(&mut self, cx: &mut Context<Self>) {
        if let Some(block) = self.open_page.talk.open.take() {
            self.keyboard_goes_to(block, cx);
        }
        self.open_page.sight.rests();
        cx.notify();
    }

    pub(crate) fn comment_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(block) = self.open_page.selected.ids().first().copied() {
            self.open_comments(block, cx);
        }
    }

    pub(crate) fn start_comment(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.open_page.focus.row() else {
            return;
        };
        self.open_comments(block, cx);
    }

    pub(crate) fn reveal_block(&mut self, block: BlockId, cx: &Context<Self>) {
        self.scroll_to_block(block);
        self.keyboard_goes_to(block, cx);
        if cx.touch() {
            self.tops_the_page(block);
        }
    }

    pub(crate) fn scroll_to_block(&mut self, block: BlockId) {
        if let Some(doc) = &mut self.doc {
            doc.unfold_to(block);
        }
        self.open_page.reveals += 1;
        self.open_page.reveal = Some((block, self.open_page.reveals));
        self.turn_to(block);
    }

    fn keyboard_goes_to(&mut self, block: BlockId, cx: &Context<Self>) {
        let doc = self.doc.as_ref();
        let held = doc.and_then(|doc| page_lines::beside(&doc.rows, block));
        let row = held.map_or(block, |(row, _)| row);
        let held = doc.and_then(|doc| doc.row(row));
        let cell = held.and_then(|table| table.column_of(block));
        let cell = cell.map(|_| Place::Cell(row, block));
        let is_a_table = held.is_some_and(|row| row.block.kind.is_table());
        let stays_down = (is_a_table & cell.is_none()) | cx.touch();
        let place = cell.unwrap_or(Place::Block(row));
        let rests = doc
            .filter(|_| !stays_down)
            .and_then(|doc| doc.chooses_no_more(place));
        self.open_page
            .pending
            .extend(rests.map(|command| (place.words(), command)));
        self.open_page.focus = Focus::on(Some(row));
        self.open_page.pending_focus = (!stays_down).then_some(place);
    }

    fn turn_to(&mut self, block: BlockId) {
        if let Some(line) = self.line_of(block) {
            self.open_page.listed.aim(line);
        }
    }

    pub(crate) fn tops_the_page(&mut self, block: BlockId) {
        if let Some(line) = self.line_of(block) {
            self.open_page.listed.aim_at_the_top(line);
        }
    }

    fn line_of(&self, block: BlockId) -> Option<Line> {
        self.doc.as_ref()?.line_of(block)
    }

    pub(crate) fn people(&self) -> Vec<MentionChoice> {
        mention_view::roster::mention_choices(self.accounts.names(), &[], None)
    }

    pub(crate) fn name_of(&self, account: u64) -> String {
        let account = Principal::Account(account);
        self.accounts.names().member(&account)
    }

    pub(crate) fn faces(&self) -> &Faces {
        self.accounts.faces()
    }

    pub(crate) fn drag_comments(&mut self, dy: f32) {
        self.comments_h = Some((crate::ui::discussion::drag_start(self) + dy).max(0.));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_at_and_the_name_after_it_stand_apart_from_the_words_around_them() {
        let text = "@tech look, ask @chief. @twin a@";
        let found: Vec<(&str, &str)> = (called(text).into_iter())
            .map(|(at, name)| (&text[at], name))
            .collect();
        let named = [("@tech", "tech"), ("@chief", "chief"), ("@twin", "twin")];
        assert_eq!(found, named);
    }

    #[test]
    fn a_count_is_a_blocks_parts_and_any_other_anchor_counts_for_no_block() {
        let part = |anchor: Vec<conversations::Part>, count| conversations::PartHead {
            anchor,
            count,
            head: count,
        };
        let block = |id: &str| conversations::Part::new(pages::discussed::BLOCK, id);
        let mut view = Pages::default();
        *view.open_page.talk.parts = Loadable::Ready(vec![
            part(vec![block("5")], 2),
            part(vec![block("6")], 1),
            part(vec![conversations::Part::new("cell", "5")], 4),
            part(vec![block("x")], 3),
        ]);
        assert_eq!(view.discussed_blocks(), BTreeMap::from([(5, 2), (6, 1)]));
    }

    #[test]
    fn comments_are_on_blocks_alone_until_the_page_itself_is_spoken_on() {
        let on_a_block = conversations::PartHead {
            anchor: vec![conversations::Part::new(pages::discussed::BLOCK, "5")],
            count: 2,
            head: 2,
        };
        let mut view = Pages::default();
        *view.open_page.talk.parts = Loadable::Ready(vec![on_a_block]);
        assert_eq!(view.only_on_blocks(), None, "not known yet");
        *view.open_page.talk.is_page_spoken_on = Loadable::Ready(false);
        assert_eq!(view.only_on_blocks(), Some(2), "comments on blocks alone");
        *view.open_page.talk.is_page_spoken_on = Loadable::Ready(true);
        assert_eq!(
            view.only_on_blocks(),
            None,
            "the page's own are on the page"
        );
    }
}
