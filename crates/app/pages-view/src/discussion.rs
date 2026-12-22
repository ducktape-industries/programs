//! A page's discussion, kept by conversations: the page's own conversation and one at each block
//! (`pages_contract::discussed`), each drawn by conversations-view: a block's in a box under the block, the
//! page's in the side panel; each block's count from `Parts`; `@name` marks.
use std::collections::BTreeMap;

use mention_view::MentionChoice;
use pages_contract::{BlockId, Marked, PageId, Style, TITLE};
use view::prelude::*;

use crate::Pages;
use crate::inline::Names;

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
    pub(crate) parts: Loadable<Vec<conversations_contract::PartHead>>,
    pub(crate) commenters: BTreeMap<BlockId, Commenters>,
    pub(crate) open: Option<BlockId>,
    pub(crate) stopped: bool,
    pub(crate) opened_to_write: bool,
    pub(crate) stored: conversations_contract::view::Stored,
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

pub(crate) fn marked(text: &str, names: &Names) -> Vec<Marked> {
    let mut marks = Vec::new();
    let bytes = text.as_bytes();
    let mut at = 0;
    while let Some(found) = text[at..].find('@') {
        let start = at + found;
        let rest = &bytes[start + 1..];
        let len = rest
            .iter()
            .position(|byte| name_ends(*byte))
            .unwrap_or(rest.len());
        let name = text[start + 1..start + 1 + len].trim_end_matches('.');
        let end = start + 1 + name.len();
        at = end.max(start + 1);
        if name.is_empty() {
            continue;
        }
        let mut named = names.iter().filter(|(_, held)| held.as_str() == name);
        let (Some((number, _)), None) = (named.next(), named.next()) else {
            continue;
        };
        marks.push(Marked {
            start: start as u32,
            end: end as u32,
            style: Style::Mention(format!("<@{number}>")),
        });
    }
    marks
}

async fn parts(host: Host, page: PageId) -> Result<Vec<conversations_contract::PartHead>, Error> {
    let resource = pages_contract::discussed::resource(page);
    host.query_all(|after| conversations_contract::ask::Parts {
        resource: resource.clone(),
        page: conversations_contract::PageRequest {
            after,
            ..conversations_contract::PageRequest::every()
        },
    })
    .await
}

async fn commenters(host: Host, page: PageId, block: BlockId) -> Result<Vec<u64>, Error> {
    let at = pages_contract::discussed::block_address(page, block);
    let roots: Vec<conversations_contract::MsgRow> = host
        .query_all(|after| conversations_contract::ask::Roots {
            at: at.clone(),
            viewer: Vec::new(),
            page: conversations_contract::PageRequest {
                after,
                ..conversations_contract::PageRequest::every()
            },
        })
        .await?;
    let threaded: Vec<u64> = (roots.iter())
        .filter(|row| row.reply_count > 0)
        .map(|row| row.seq)
        .collect();
    let replies = match threaded.is_empty() {
        true => Vec::new(),
        false => {
            host.query(conversations_contract::ask::Repliers {
                resource: pages_contract::discussed::resource(page),
                roots: threaded,
            })
            .await?
        }
    };
    let rows = (roots.iter().rev()).chain(replies.iter().flat_map(|(_, rows)| rows.iter()));
    let authors = (rows.filter(|row| !row.deleted)).filter_map(|row| row.author.account());
    let mut by = Vec::new();
    for author in authors {
        if !by.contains(&author) {
            by.push(author);
        }
    }
    Ok(by)
}

async fn editing(host: Host, page: PageId) -> Result<Vec<pages_contract::Editor>, Error> {
    host.query_all(|after| pages_contract::ask::Editing {
        page,
        list: pages_contract::PageRequest {
            after,
            ..pages_contract::PageRequest::every()
        },
    })
    .await
}

fn block_of(part: &conversations_contract::PartHead) -> Option<BlockId> {
    match part.anchor.as_slice() {
        [part] if part.kind == pages_contract::discussed::BLOCK => part.id.parse().ok(),
        _ => None,
    }
}

impl Pages {
    pub(crate) fn read_discussion(&mut self, cx: &mut Context<Self>) {
        self.read_editing(cx);
        self.read_parts(cx);
        self.read_working(cx);
    }

    pub(crate) fn read_editing(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let read = editing(cx.host(), page);
        cx.land(read, move |view, editors, cx| {
            view.editors_landed(page, editors, cx)
        })
        .detach();
    }

    pub(crate) fn editing_written(
        &mut self,
        change: &view::methods::Change,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let blocks: Vec<BlockId> = pages_contract::written::editing(&change.keys, page)
            .into_iter()
            .collect();
        let nothing_to_put = blocks.is_empty() || self.editing.ready().is_none();
        if nothing_to_put {
            return;
        }
        let (host, asked) = (cx.host(), blocks.clone());
        let read = async move {
            host.query_all(|after| pages_contract::ask::EditingOf {
                page,
                blocks: asked.clone(),
                list: pages_contract::PageRequest {
                    after,
                    ..pages_contract::PageRequest::every()
                },
            })
            .await
        };
        cx.land(read, move |view, read, cx| {
            view.editing_landed(page, &blocks, read, cx)
        })
        .detach();
    }

    fn editing_landed(
        &mut self,
        page: PageId,
        blocks: &[BlockId],
        read: Result<Vec<pages_contract::Editor>, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
            return;
        }
        let read = match read {
            Ok(read) => read,
            Err(refusal) => return cx.log_refused("the blocks being edited", &refusal),
        };
        let Some(editors) = self.editing.ready_mut() else {
            return;
        };
        editors.retain(|editor| !blocks.contains(&editor.block));
        editors.extend(read);
        editors.sort_by_key(|editor| editor.block);
        cx.notify();
    }

    fn editors_landed(
        &mut self,
        page: PageId,
        editors: Result<Vec<pages_contract::Editor>, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
            return;
        }
        match editors {
            Ok(editors) => self.editing = Loadable::Ready(editors),
            Err(refusal) if self.editing.ready().is_some() => {
                return cx.log_refused("the blocks being edited", &refusal);
            }
            Err(refusal) => self.editing = Loadable::Failed(refusal),
        }
        cx.notify();
    }

    pub(crate) fn read_parts(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        self.read_stored(cx);
        let read = parts(cx.host(), page);
        cx.land(read, move |view, parts, cx| {
            view.parts_landed(page, parts, cx)
        })
        .detach();
    }

    fn read_stored(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let read = async move {
            let names = host
                .query_all(|after| conversations_contract::ask::Renamed {
                    page: conversations_contract::PageRequest {
                        after,
                        ..conversations_contract::PageRequest::every()
                    },
                })
                .await?;
            Ok::<_, Error>(conversations_contract::view::Stored::of(names))
        };
        cx.land(read, |view, read, cx| match read {
            Ok(stored) => view.talk.stored = stored,
            Err(refusal) => cx.log_refused("the renamed programs", &refusal),
        })
        .detach();
    }

    pub(crate) fn renames_written(
        &mut self,
        change: &view::methods::Change,
        cx: &mut Context<Self>,
    ) {
        let renamed = conversations_contract::ask::Renamed {
            page: conversations_contract::PageRequest::every(),
        };
        if change.touches::<conversations_contract::Contract, _>(&renamed) {
            self.read_stored(cx);
        }
    }

    pub(crate) fn parts_written(&mut self, change: &view::methods::Change, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let resource = pages_contract::discussed::resource(page);
        let stored = &self.talk.stored;
        let anchors = conversations_contract::view::parts_written(&change.keys, &resource, stored);
        let nothing_to_put = anchors.is_empty() || self.talk.parts.ready().is_none();
        if nothing_to_put {
            return;
        }
        let (host, asked) = (cx.host(), anchors.clone());
        let read = async move {
            host.query_all(|after| conversations_contract::ask::PartHeads {
                resource: resource.clone(),
                parts: asked.clone(),
                page: conversations_contract::PageRequest {
                    after,
                    ..conversations_contract::PageRequest::every()
                },
            })
            .await
        };
        cx.land(read, move |view, read, cx| {
            view.heads_landed(page, &anchors, read, cx)
        })
        .detach();
    }

    fn heads_landed(
        &mut self,
        page: PageId,
        anchors: &[Vec<conversations_contract::Part>],
        read: Result<Vec<conversations_contract::PartHead>, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
            return;
        }
        let read = match read {
            Ok(read) => read,
            Err(refusal) => return cx.log_refused("the parts a block wrote", &refusal),
        };
        let Some(parts) = self.talk.parts.ready_mut() else {
            return;
        };
        parts.retain(|part| !anchors.contains(&part.anchor));
        parts.extend(read);
        self.read_commenters(cx);
        cx.notify();
    }

    fn parts_landed(
        &mut self,
        page: PageId,
        parts: Result<Vec<conversations_contract::PartHead>, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
            return;
        }
        match parts {
            Ok(parts) => self.talk.parts = Loadable::Ready(parts),
            Err(refusal) if self.talk.parts.ready().is_some() => {
                return cx.log_refused("the page's threads", &refusal);
            }
            Err(refusal) => self.talk.parts = Loadable::Failed(refusal),
        }
        self.read_commenters(cx);
        cx.notify();
    }

    fn read_commenters(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let heads: Vec<(BlockId, u64)> = (self.talk.parts.ready().into_iter().flatten())
            .filter_map(|part| Some((block_of(part)?, part.head)))
            .collect();
        let discussed = |block: &BlockId| heads.iter().any(|(held, _)| held == block);
        self.talk.commenters.retain(|block, _| discussed(block));
        for (block, head) in heads {
            let known = self.talk.commenters.entry(block).or_default();
            if known.asked >= head {
                continue;
            }
            known.asked = head;
            let read = commenters(cx.host(), page, block);
            cx.land(read, move |view, answer, cx| {
                let same_page = view.doc.as_ref().is_some_and(|doc| doc.page.id == page);
                let known = view.talk.commenters.get_mut(&block);
                let Some(known) = known.filter(|_| same_page) else {
                    return;
                };
                match answer {
                    Ok(by) if known.asked == head => {
                        known.by = by;
                        cx.notify();
                    }
                    Ok(_) => {}
                    Err(refusal) => cx.log_refused("who commented on a block", &refusal),
                }
            })
            .detach();
        }
    }

    pub(crate) fn discussed_blocks(&self) -> BTreeMap<BlockId, usize> {
        let mut counts = BTreeMap::new();
        for part in self.talk.parts.ready().into_iter().flatten() {
            if let Some(block) = block_of(part) {
                *counts.entry(block).or_default() += part.count as usize;
            }
        }
        counts
    }

    pub(crate) fn only_on_blocks(&self) -> Option<usize> {
        let parts = self.talk.parts.ready()?;
        let on_page = (parts.iter()).any(|part| part.anchor.is_empty() && part.count > 0);
        let on_blocks: usize = self.discussed_blocks().values().sum();
        (!on_page && on_blocks > 0).then_some(on_blocks)
    }

    pub(crate) fn editor_of(&self, block: BlockId) -> Option<u64> {
        (self.editing.ready()?.iter())
            .find(|editor| editor.block == block)
            .map(|editor| editor.by)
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
            view.talk.cancel_jump();
            match result {
                Ok(Some(seq)) => view.show_message(seq),
                Ok(None) => view.note = Some("This comment is not in Discussion".into()),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            cx.notify();
        });
        self.talk.jump = Jump::Resolving { _read: task };
    }

    fn show_message(&mut self, seq: u64) {
        self.side = crate::Side::Discussion;
        self.talk.jump = Jump::To(seq);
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
        let taken = landed.at == here && self.talk.destination() == Some(landed.seq);
        if taken {
            self.talk.cancel_jump();
            cx.notify();
        }
    }

    pub(crate) fn embedded_conversation_link(&self, block: Option<BlockId>) -> Option<String> {
        let page = self.doc.as_ref()?.page.id;
        let at = pages_contract::discussed::block_address(page, block.unwrap_or(TITLE));
        let seq = match block {
            None => self.talk.destination(),
            Some(_) => None,
        };
        let path = conversations_contract::link::path(&at, seq);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, conversations_contract::PROGRAM, &path)
    }

    pub(crate) fn open_comments(&mut self, block: BlockId, cx: &mut Context<Self>) {
        self.talk.cancel_jump();
        self.talk.stopped = false;
        self.talk.open = (self.talk.open != Some(block)).then_some(block);
        self.talk.opened_to_write = true;
        cx.notify();
    }

    pub(crate) fn show_comments(&mut self, block: BlockId) {
        self.talk.stopped = false;
        self.talk.open = Some(block);
        self.talk.opened_to_write = false;
    }

    pub(crate) fn close_comments(&mut self, cx: &mut Context<Self>) {
        if let Some(block) = self.talk.open.take() {
            self.pending_focus = Some(block);
        }
        cx.notify();
    }

    pub(crate) fn comment_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(block) = self.selected.ids().first().copied() {
            self.open_comments(block, cx);
        }
    }

    pub(crate) fn start_comment(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.focus else { return };
        self.open_comments(block, cx);
    }

    pub(crate) fn reveal_block(&mut self, block: BlockId) {
        self.scroll_to_block(block);
        self.focus = Some(block);
        self.pending_focus = Some(block);
    }

    pub(crate) fn scroll_to_block(&mut self, block: BlockId) {
        self.reveals += 1;
        self.reveal = Some((block, self.reveals));
        let line = (self.doc.as_ref()).and_then(|doc| crate::page_lines::line_of(&doc.rows, block));
        if let Some(line) = line {
            self.listed.aim(line);
        }
    }

    pub(crate) fn people(&self) -> Vec<MentionChoice> {
        mention_view::roster::mention_choices(&self.roster, &[])
            .iter()
            .map(|person| person.menu_choice())
            .collect()
    }

    pub(crate) fn drag_comments(&mut self, dy: f32) {
        self.comments_h = Some((crate::ui::discussion::drag_start(self) + dy).max(0.));
    }

    pub(crate) fn drag_side(&mut self, dx: f32) {
        self.side_w = crate::ui::side_w(self) - dx;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Names {
        Names::from([
            (21, "tech".to_owned()),
            (17, "chief".to_owned()),
            (5, "twin".to_owned()),
            (6, "twin".to_owned()),
        ])
    }

    #[test]
    fn an_at_name_of_one_account_is_a_mention_and_anything_else_stays_words() {
        let text = "@tech look, ask @chief. @twin @nobody a@";
        let marks = marked(text, &names());
        let found: Vec<(&str, String)> = marks
            .iter()
            .map(|marked| {
                let Style::Mention(id) = &marked.style else {
                    panic!()
                };
                (
                    &text[marked.start as usize..marked.end as usize],
                    id.clone(),
                )
            })
            .collect();
        assert_eq!(
            found,
            vec![
                ("@tech", "<@21>".to_owned()),
                ("@chief", "<@17>".to_owned())
            ]
        );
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
        view.talk.parts = Loadable::Ready(vec![
            part(vec![block("5")], 2),
            part(vec![block("6")], 1),
            part(vec![conversations::Part::new("cell", "5")], 4),
            part(vec![block("x")], 3),
        ]);
        assert_eq!(view.discussed_blocks(), BTreeMap::from([(5, 2), (6, 1)]));
    }

    #[test]
    fn the_pages_own_comments_count_for_the_page_and_never_as_a_block() {
        let part = |anchor, count| conversations::PartHead {
            anchor,
            count,
            head: count,
        };
        let block = |id: &str| conversations::Part::new(pages::discussed::BLOCK, id);
        let mut view = Pages::default();
        view.talk.parts = Loadable::Ready(vec![part(vec![block("5")], 2)]);
        assert_eq!(view.only_on_blocks(), Some(2), "comments on blocks alone");
        let on_the_page = pages::discussed::block_address(1, TITLE).anchor;
        view.talk.parts = Loadable::Ready(vec![part(on_the_page, 3), part(vec![block("5")], 2)]);
        assert_eq!(view.discussed_blocks(), BTreeMap::from([(5, 2)]));
        assert_eq!(
            view.only_on_blocks(),
            None,
            "the page's own are on the page"
        );
    }
}
