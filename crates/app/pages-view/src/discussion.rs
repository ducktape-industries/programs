//! A page's discussion, kept by conversations: the page's own conversation and one at each block
//! (`pages::discussed`), each drawn by chat-view: a block's in its bubble or in the side panel, as
//! the reader keeps it, the page's in the panel; each block's count from `Parts`; `@name` marks.
use std::collections::BTreeMap;

use mention_view::MentionChoice;
use pages::{BlockId, Marked, PageId, Style, TITLE};
use view::prelude::*;
use view::store;

use crate::inline::Names;
use crate::{Pages, Side};

const IN_PANEL: &str = "comments-in-panel";

#[derive(Default)]
pub(crate) struct Talk {
    pub(crate) at: Option<BlockId>,
    pub(crate) parts: Loadable<Vec<conversations::PartHead>>,
    pub(crate) open: Option<BlockId>,
    pub(crate) panel_h: f32,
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
        let read = editing(cx.host(), page);
        cx.load(self, read, |view| &mut view.editing);
    }

    pub(crate) fn read_parts(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let read = parts(cx.host(), page);
        cx.load(self, read, |view| &mut view.talk.parts);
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

    pub(crate) fn editor_of(&self, block: BlockId) -> Option<u64> {
        (self.editing.ready()?.iter())
            .find(|editor| editor.block == block)
            .map(|editor| editor.by)
    }

    pub(crate) fn conversation_link(&self, block: Option<BlockId>) -> Option<String> {
        let page = self.doc.as_ref()?.page.id;
        let at = pages::discussed::block_address(page, block.unwrap_or(TITLE));
        let path = chat::conversation_path(&at, 0);
        let path: Vec<&str> = path.iter().map(String::as_str).collect();
        ducklink::mint(&self.chain, chat::PROGRAM, &path)
    }

    pub(crate) fn block_words(&self, block: BlockId) -> String {
        let text = (self.doc.as_ref())
            .and_then(|doc| doc.row(block))
            .map(|row| row.block.inline.text.trim().to_owned());
        match text {
            Some(text) if !text.is_empty() => text,
            Some(_) => crate::words::BLOCK.to_owned(),
            None => crate::words::REMOVED_BLOCK.to_owned(),
        }
    }

    pub(crate) fn open_comments(&mut self, block: BlockId, cx: &mut Context<Self>) {
        match self.comments_in_panel {
            true => {
                self.talk.open = None;
                self.talk.at = (block != TITLE).then_some(block);
                self.side = Side::Discussion;
            }
            false => self.talk.open = (self.talk.open != Some(block)).then_some(block),
        }
        cx.notify();
    }

    pub(crate) fn show_list(&mut self, cx: &mut Context<Self>) {
        self.talk.at = None;
        cx.notify();
    }

    pub(crate) fn move_to_panel(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.talk.open.take() else {
            return;
        };
        self.talk.at = Some(block);
        self.side = Side::Discussion;
        self.keep_comments_in(true, cx);
    }

    pub(crate) fn move_to_bubble(&mut self, cx: &mut Context<Self>) {
        let Some(block) = self.talk.at.take() else {
            return;
        };
        self.talk.open = Some(block);
        self.keep_comments_in(false, cx);
    }

    fn keep_comments_in(&mut self, panel: bool, cx: &mut Context<Self>) {
        self.comments_in_panel = panel;
        store::set(&cx.host(), IN_PANEL, Some(&panel));
        cx.notify();
    }

    pub(crate) fn load_comments_in(&mut self, cx: &mut Context<Self>) {
        let kept = store::get::<bool>(&cx.host(), IN_PANEL);
        cx.land(kept, |view, kept, cx| match kept {
            Ok(kept) => {
                view.comments_in_panel = kept.unwrap_or_default();
                cx.notify();
            }
            Err(refusal) => cx.log_refused("where comments open", &refusal),
        })
        .detach();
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
}
