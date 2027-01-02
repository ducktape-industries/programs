//! A page's discussion, kept by whoever keeps the network's conversations: the page's own and one at each
//! block (`pages_contract::discussed`), each drawn by the screen a conversation's link opens: a block's in a
//! box under the block, the page's in the side panel; how many each block holds; `@name` marks.
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use conversation::frame::ToWrite;
use mention_view::MentionChoice;
use messaging_trait::{Address, Gist, Head, Message, PageRequest, Places};
use pages_contract::{BlockId, Marked, PageId, Style, TITLE};
use view::accounts::Principal;
use view::faces::Faces;
use view::prelude::*;
use view::renamed::Renames;

use crate::Pages;
use crate::block::Shape;
use crate::doc::Row;
use crate::find::Place;
use crate::focus::Focus;
use crate::page_lines::{self, Beside, Line, drawn_at};
use crate::store;

/// How many messages around a block's comment are looked through for the one that tells of it.
const TOLD_BESIDE: u64 = 5;

/// Who commented on one block, newest head of its conversation asked, oldest commenter first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Commenters {
    pub(crate) asked: u64,
    pub(crate) by: Vec<u64>,
}

/// Where a link that names a message leads, until its reader is there.
#[derive(Default)]
enum Jump {
    #[default]
    Idle,
    Resolving {
        _read: Task<()>,
    },
    /// To a comment on a block that stands, and that the page, heard through `through`, does not hold yet.
    Unheard {
        block: BlockId,
        seq: u64,
        through: u64,
    },
    /// To a message of the block's conversation, in its box, or of the page's, in Discussion.
    To {
        block: Option<BlockId>,
        seq: u64,
    },
}

/// What is known of a comment whose block is not among the page's.
enum Found {
    /// Its block stands, and the page has not heard of it yet.
    Unheard,
    /// Its block is gone, and this message of the page's own conversation tells of it.
    Told(Option<u64>),
}

#[derive(Default)]
pub(crate) struct Talk {
    jump: Jump,
    pub(crate) parts: Reread<Vec<Head>>,
    pub(crate) gist: Reread<Option<Gist>>,
    /// Each block with comments, and its newest.
    heads: BTreeMap<BlockId, u64>,
    pub(crate) commenters: BTreeMap<BlockId, Commenters>,
    reads_commenters: BTreeMap<BlockId, Task<()>>,
    pub(crate) newest_heard: Option<u64>,
    pub(crate) open: Option<BlockId>,
    pub(crate) stopped: bool,
    pub(crate) opened_to_write: bool,
    pub(crate) asks_for_words: bool,
}

impl Talk {
    pub(crate) fn cancel_jump(&mut self) {
        self.jump = Jump::Idle;
    }

    pub(crate) fn destination(&self, of: Option<BlockId>) -> Option<u64> {
        match self.jump {
            Jump::To { block, seq } if block == of => Some(seq),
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
    let are = names.map(identity_role::Reference::Name).collect();
    let known = host.query(identity_role::ask::Who { are }).await?;
    let marks = called.into_iter().zip(known);
    let marks = marks.filter_map(|((at, _), known)| {
        let account = known?.read()?.number;
        Some(Marked {
            start: at.start as u32,
            end: at.end as u32,
            style: Style::Mention(format!("<@{account}>")),
        })
    });
    Ok(marks.collect())
}

async fn parts(host: Host, page: Option<PageId>) -> Result<Vec<Head>, Error> {
    let Some(page) = page else {
        return Ok(Vec::new());
    };
    let resource = pages_contract::discussed::resource(page);
    let heads = host.query_all(|page| messaging_trait::ask::Heads {
        of: Places::PartsOf(resource.clone()),
        page,
    });
    let heads = heads.await?;
    Ok(heads.iter().filter_map(|head| head.read()).collect())
}

/// Whether a notice of the page's own conversation links the comment `seq` at `at`. The program its link
/// goes to is whichever keeps the conversations.
fn tells_of(said: &Message, at: &Address, seq: u64) -> bool {
    let link = (said.notice()).and_then(|notice| ducklink::parts(notice.link.as_deref()?));
    let named = link.and_then(|(_, tail)| {
        let tail: Vec<&str> = tail.iter().map(String::as_str).collect();
        messaging_trait::link::of(&tail)
    });
    let is_of_it = |(named, of): (Address, Option<u64>)| {
        let is_there = named.resource.id == at.resource.id && named.anchor == at.anchor;
        is_there & (of == Some(seq))
    };
    !said.deleted & named.is_some_and(is_of_it)
}

/// The message by which the page's own conversation tells of the comment `seq` on a block of it: told
/// in the act that took the comment, so it stands right after.
async fn told_of(host: Host, at: Address, seq: u64) -> Result<Option<u64>, Error> {
    let around = messaging_trait::ask::Messages {
        at: Address::of(at.resource.clone()),
        around: Some(seq),
        reader: None,
        page: PageRequest::first(TOLD_BESIDE),
    };
    let around = host.query(around).await?.items;
    let told = around.iter().find(|said| tells_of(said, &at, seq));
    Ok(told.map(|said| said.seq))
}

async fn look_for(host: Host, at: Address, seq: u64, is_heard: bool) -> Result<Found, Error> {
    let stands = !is_heard && store::block_stands(host.clone(), at.clone()).await?;
    match stands {
        true => Ok(Found::Unheard),
        false => told_of(host, at, seq).await.map(Found::Told),
    }
}

async fn commenters(host: Host, page: PageId, block: BlockId) -> Result<Vec<u64>, Error> {
    let asked = messaging_trait::ask::Speakers {
        at: pages_contract::discussed::block_address(page, block),
        page: PageRequest::default(),
    };
    let speakers = host.query(asked).await?.items;
    let mut speakers: Vec<_> = (speakers.iter())
        .filter_map(|speaker| speaker.read())
        .collect();
    speakers.sort_by_key(|speaker| speaker.first);
    let by = speakers.iter().filter_map(|speaker| speaker.who.account());
    Ok(by.collect())
}

fn block_of(part: &Head) -> Option<BlockId> {
    match part.at.timeline() {
        [part] if part.kind == pages_contract::discussed::BLOCK => part.id.parse().ok(),
        _ => None,
    }
}

impl Pages {
    pub(crate) fn read_discussion(&mut self, cx: &mut Context<Self>) {
        self.read_presence(cx);
        self.read_parts(cx);
        self.read_renames(cx);
        self.read_working(cx);
    }

    pub(crate) fn renames(&self) -> Rc<Renames> {
        self.renames.ready().cloned().unwrap_or_default()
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

    fn read_renames(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.renames,
            |_, reading| {
                let read = Renames::read(reading.host());
                async move { read.await.map(Rc::new) }
            },
            Self::read_renames,
            Self::settle_pictures,
        );
    }

    fn hear_parts(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.shown_page() else {
            return;
        };
        let parts = self.open_page.talk.parts.ready().into_iter().flatten();
        let heads: BTreeMap<BlockId, u64> = parts
            .filter_map(|part| Some((block_of(part)?, part.newest?)))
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
                *counts.entry(block).or_default() += part.shown.unwrap_or_default() as usize;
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

    pub(crate) fn open_message(
        &mut self,
        block: Option<BlockId>,
        seq: u64,
        cx: &mut Context<Self>,
    ) {
        let Some(block) = block else {
            return self.show_message(seq);
        };
        let Some(doc) = &self.doc else { return };
        if doc.holds(block) {
            return self.show_comment(block, seq, cx);
        }
        let through = doc.sync.seq;
        let at = pages_contract::discussed::block_address(doc.page.id, block);
        let found = look_for(cx.host(), at, seq, self.is_in_page(block));
        let read = cx.land(found, move |view, found, cx| {
            let talk = &mut view.open_page.talk;
            talk.cancel_jump();
            match found {
                Ok(Found::Unheard) => {
                    talk.jump = Jump::Unheard {
                        block,
                        seq,
                        through,
                    }
                }
                Ok(Found::Told(Some(seq))) => view.show_message(seq),
                Ok(Found::Told(None)) => view.note = Some(say!(this_comment_is_not_in).into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        });
        self.open_page.talk.jump = Jump::Resolving { _read: read };
    }

    pub(crate) fn settle_jump(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let (block, seq) = match self.open_page.talk.jump {
            Jump::Unheard {
                block,
                seq,
                through,
            } if doc.sync.seq > through => (block, seq),
            Jump::To {
                block: Some(block),
                seq,
            } if !doc.holds(block) => (block, seq),
            _ => return,
        };
        self.open_page.talk.open.take_if(|open| *open == block);
        self.open_message(Some(block), seq, cx);
        cx.notify();
    }

    fn show_message(&mut self, seq: u64) {
        self.side = crate::Side::Discussion;
        self.open_page.talk.asks_for_words = false;
        self.open_page.talk.jump = Jump::To { block: None, seq };
    }

    fn show_comment(&mut self, block: BlockId, seq: u64, cx: &mut Context<Self>) {
        self.reveal_block(block, cx);
        self.show_comments(block);
        let block = Some(block);
        self.open_page.talk.jump = Jump::To { block, seq };
    }

    pub(crate) fn pressed_to_write(&mut self) {
        self.presses_to_write += 1;
        self.open_page.talk.asks_for_words = true;
    }

    pub(crate) fn to_write(&self) -> Option<ToWrite> {
        let page = self.doc.as_ref()?.page.id;
        self.open_page.talk.asks_for_words.then(|| ToWrite {
            press: self.presses_to_write,
            at: pages_contract::discussed::block_address(page, TITLE),
        })
    }

    pub(crate) fn discussion_asked(&mut self, asked: &view::FrameAsked, cx: &mut Context<Self>) {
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
        self.told_it_landed(None, asked, cx);
    }

    pub(crate) fn told_it_landed(
        &mut self,
        block: Option<BlockId>,
        told: &view::FrameAsked,
        cx: &mut Context<Self>,
    ) {
        use conversation::frame::{self, LANDED, Landed};

        if told.kind != LANDED {
            return;
        }
        let Some(landed) = frame::decode::<Landed>(&told.body) else {
            return;
        };
        let Some(doc) = &self.doc else { return };
        let here = pages_contract::discussed::block_address(doc.page.id, block.unwrap_or(TITLE));
        let is_named = self.open_page.talk.destination(block) == Some(landed.seq);
        let taken = landed.at == here && is_named;
        if taken {
            self.open_page.talk.cancel_jump();
            cx.notify();
        }
    }

    pub(crate) fn embedded_conversation_link(&self, block: Option<BlockId>) -> Option<String> {
        let page = self.doc.as_ref()?.page.id;
        let at = pages_contract::discussed::block_address(page, block.unwrap_or(TITLE));
        self.conversation_link(&at, self.open_page.talk.destination(block))
    }

    pub(crate) fn conversation_link(&self, at: &Address, seq: Option<u64>) -> Option<String> {
        view::talk::link_to(&self.chain, self.talks.program()?, at, seq)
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
        self.open_page.talk.cancel_jump();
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
            let was_led_there = self.open_page.talk.destination(Some(block)).is_some();
            if was_led_there {
                self.open_page.talk.cancel_jump();
            }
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

    pub(crate) fn reveal_block(&mut self, block: BlockId, cx: &mut Context<Self>) {
        if cx.touch() {
            self.show_side(crate::Side::None, cx);
        }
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
        if let Some(paper) = self.open_page.language.paper() {
            paper.unfold_to(block);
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
        self.on_paper()?.line_of(block)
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
        use messaging_trait::Part;
        let part = |anchor: Vec<Part>, count| Head {
            newest: Some(count),
            shown: Some(count),
            ..Head::at(Address::at(pages::discussed::resource(1), anchor))
        };
        let block = |id: &str| Part::new(pages::discussed::BLOCK, id);
        let mut view = Pages::default();
        *view.open_page.talk.parts = Loadable::Ready(vec![
            part(vec![block("5")], 2),
            part(vec![block("6")], 1),
            part(vec![Part::new("cell", "5")], 4),
            part(vec![block("x")], 3),
        ]);
        assert_eq!(view.discussed_blocks(), BTreeMap::from([(5, 2), (6, 1)]));
    }
}
