//! A page's discussion, kept by conversations: the page's own conversation and one at each block
//! (`pages::discussed`), each drawn by conversations-view: a block's in a box under the block, the
//! page's in the side panel; each block's count from `Parts`; `@name` marks.
use std::collections::BTreeMap;

use mention_view::MentionChoice;
use pages::{BlockId, Marked, PageId, Style, TITLE};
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
pub(crate) struct Talk {
    pub(crate) listing: view::LiveAll<conversations::PartHead>,
    pub(crate) parts: Loadable<Vec<conversations::PartHead>>,
    pub(crate) commenters: BTreeMap<BlockId, Commenters>,
    pub(crate) open: Option<BlockId>,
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

async fn parts(host: Host, page: PageId) -> Result<Vec<conversations::PartHead>, Error> {
    let resource = pages::discussed::resource(page);
    host.query_all(|after| conversations::ask::Parts {
        resource: resource.clone(),
        page: conversations::PageRequest {
            after,
            ..conversations::PageRequest::every()
        },
    })
    .await
}

async fn commenters(host: Host, page: PageId, block: BlockId) -> Result<Vec<u64>, Error> {
    let at = pages::discussed::block_address(page, block);
    let roots: Vec<conversations::MsgRow> = host
        .query_all(|after| conversations::ask::Roots {
            at: at.clone(),
            viewer: Vec::new(),
            page: conversations::PageRequest {
                after,
                ..conversations::PageRequest::every()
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
            host.query(conversations::ask::Repliers {
                resource: pages::discussed::resource(page),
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

async fn editing(host: Host, page: PageId) -> Result<Vec<pages::Editor>, Error> {
    host.query_all(|after| pages::ask::Editing {
        page,
        list: pages::PageRequest {
            after,
            ..pages::PageRequest::every()
        },
    })
    .await
}

fn block_of(part: &conversations::PartHead) -> Option<BlockId> {
    match part.anchor.as_slice() {
        [part] if part.kind == pages::discussed::BLOCK => part.id.parse().ok(),
        _ => None,
    }
}

impl Pages {
    pub(crate) fn read_discussion(&mut self, cx: &mut Context<Self>) {
        self.read_editing(cx);
        self.read_parts(cx);
    }

    pub(crate) fn read_editing(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        cx.live_all(
            self,
            |view| &mut view.editors,
            move |after| pages::ask::Editing {
                page,
                list: pages::PageRequest {
                    after,
                    ..pages::PageRequest::every()
                },
            },
            move |view, editors, cx| view.editors_landed(page, editors, cx),
            move |_, cx| {
                let read = editing(cx.host(), page);
                cx.land(read, move |view, editors, cx| {
                    view.editors_landed(page, editors, cx)
                })
                .detach();
            },
        );
    }

    fn editors_landed(
        &mut self,
        page: PageId,
        editors: Result<Vec<pages::Editor>, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
            return;
        }
        self.editing = match editors {
            Ok(editors) => Loadable::Ready(editors),
            Err(refusal) => Loadable::Failed(refusal),
        };
        cx.notify();
    }

    pub(crate) fn read_parts(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let resource = pages::discussed::resource(page);
        cx.live_all(
            self,
            |view| &mut view.talk.listing,
            move |after| conversations::ask::Parts {
                resource: resource.clone(),
                page: conversations::PageRequest {
                    after,
                    ..conversations::PageRequest::every()
                },
            },
            move |view, parts, cx| view.parts_landed(page, parts, cx),
            move |_, cx| {
                let read = parts(cx.host(), page);
                cx.land(read, move |view, parts, cx| {
                    view.parts_landed(page, parts, cx)
                })
                .detach();
            },
        );
    }

    fn parts_landed(
        &mut self,
        page: PageId,
        parts: Result<Vec<conversations::PartHead>, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
            return;
        }
        self.talk.parts = match parts {
            Ok(parts) => Loadable::Ready(parts),
            Err(refusal) => Loadable::Failed(refusal),
        };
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

    pub(crate) fn embedded_conversation_link(&self, block: Option<BlockId>) -> Option<String> {
        let page = self.doc.as_ref()?.page.id;
        let at = pages::discussed::block_address(page, block.unwrap_or(TITLE));
        let path = conversations::link::path(&at, None);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, conversations::PROGRAM, &path)
    }

    pub(crate) fn framing(&self) -> Vec<u8> {
        conversations::frame::encode(&conversations::frame::Given::default())
    }

    pub(crate) fn open_comments(&mut self, block: BlockId, cx: &mut Context<Self>) {
        self.talk.open = (self.talk.open != Some(block)).then_some(block);
        cx.notify();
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
        self.reveals += 1;
        self.reveal = Some((block, self.reveals));
        self.focus = Some(block);
        self.pending_focus = Some(block);
    }

    pub(crate) fn people(&self) -> Vec<MentionChoice> {
        mention_view::roster::mention_choices(&self.roster, &[])
            .iter()
            .map(|person| person.menu_choice())
            .collect()
    }

    pub(crate) fn frame_asked(&mut self, asked: &view::FrameAsked, cx: &mut Context<Self>) {
        let Some(ask) = asked.ask else {
            return;
        };
        let body = self.part_asked(&asked.kind, &asked.body);
        cx.host()
            .notify::<view::methods::FrameAnswer>(view::methods::FrameAnswering { ask, body });
        cx.notify();
    }

    pub(crate) fn part_asked(&mut self, kind: &str, body: &[u8]) -> Vec<u8> {
        use conversations::frame::{self, PartOpened};
        match kind {
            frame::PART_LABEL => {
                let named = (frame::decode::<frame::PartLabel>(body))
                    .and_then(|label| self.block_at(&label.at))
                    .and_then(|block| self.first_line(block));
                frame::encode(&named)
            }
            frame::PART_OPEN => {
                let block = (frame::decode::<frame::PartOpen>(body))
                    .and_then(|open| self.block_at(&open.at));
                let opened = match block {
                    Some(block) => {
                        self.reveal_block(block);
                        self.talk.open = Some(block);
                        PartOpened::Opened
                    }
                    None => PartOpened::Elsewhere,
                };
                frame::encode(&opened)
            }
            _ => Vec::new(),
        }
    }

    fn block_at(&self, at: &conversations::Address) -> Option<BlockId> {
        let page = self.doc.as_ref()?.page.id;
        let [part] = at.anchor.as_slice() else {
            return None;
        };
        let block: BlockId = part.id.parse().ok()?;
        let ours = pages::discussed::block_address(page, block) == *at;
        ours.then_some(block)
    }

    fn first_line(&self, block: BlockId) -> Option<String> {
        let text = self.doc.as_ref()?.row(block)?.field.text();
        let line = text.lines().next()?.trim();
        (!line.is_empty()).then(|| line.to_owned())
    }

    pub(crate) fn drag_comments(&mut self, dy: f32) {
        self.comments_h = Some((crate::ui::discussion::comments_h(self) + dy).max(0.));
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

    fn doc() -> crate::doc::Doc {
        let block = |id, kind, text: &str, pos| pages::PageBlock {
            id,
            parent: None,
            pos: vec![pos],
            kind,
            text: text.into(),
            marks: Vec::new(),
            checked: false,
            rev: 1,
            by: 15,
        };
        let page = pages::Page {
            id: 1,
            place: pages::Place::Shared,
            parent: None,
            by: 15,
            made: 0,
            seq: 0,
        };
        let tree = crate::sync::Tree::of(vec![
            block(TITLE, pages::Kind::Title, "Plan", 1),
            block(
                2,
                pages::Kind::Paragraph,
                "Ship the beta\nwith its notes",
                2,
            ),
        ]);
        crate::doc::Doc::of(page, crate::sync::Sync::of(1, 0, tree), 100)
    }

    #[test]
    fn a_frame_asking_after_a_block_of_this_page_gets_its_first_line_and_opens_its_comments() {
        use conversations::frame::{self, PartLabel, PartOpen, PartOpened};
        let mut view = Pages {
            doc: Some(doc()),
            ..Default::default()
        };
        let at = pages::discussed::block_address(1, 2);
        let label = frame::encode(&PartLabel { at: at.clone() });
        let named = view.part_asked(frame::PART_LABEL, &label);
        assert_eq!(
            frame::decode::<Option<String>>(&named),
            Some(Some("Ship the beta".to_owned()))
        );
        let elsewhere = frame::encode(&PartOpen {
            at: pages::discussed::block_address(9, 2),
            seq: 4,
        });
        let opened = view.part_asked(frame::PART_OPEN, &elsewhere);
        assert_eq!(frame::decode(&opened), Some(PartOpened::Elsewhere));
        assert_eq!(
            view.talk.open, None,
            "another page's block opens nothing here"
        );
        let here = frame::encode(&PartOpen { at, seq: 4 });
        let opened = view.part_asked(frame::PART_OPEN, &here);
        assert_eq!(frame::decode(&opened), Some(PartOpened::Opened));
        assert_eq!(view.talk.open, Some(2), "the block's comments are open");
        assert_eq!(
            view.reveal.map(|(block, _)| block),
            Some(2),
            "the page shows the block"
        );
        assert!(
            view.part_asked("another.ask", &[]).is_empty(),
            "an ask this page does not know is answered with nothing"
        );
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
