//! A page's comments, kept by the pages program: threads on blocks, each with its notes in order.
//! An `@name` naming exactly one account becomes a mention, which pages tells that account.
use pages::{BlockId, Marked, Note, Op, PageId, PageRequest, Style, Threaded};
use view::design;
use view::methods::Submit;
use view::prelude::*;

use crate::inline::Names;
use crate::{Pages, Side};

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

pub(crate) async fn threads(host: Host, page: PageId) -> Result<Vec<Threaded>, Error> {
    host.query_all(|after| pages::ask::Threads {
        page,
        block: None,
        list: PageRequest {
            after,
            ..PageRequest::every()
        },
    })
    .await
}

pub(crate) async fn notes(host: Host, page: PageId, thread: u64) -> Result<Vec<Note>, Error> {
    host.query_all(|after| pages::ask::Notes {
        page,
        thread,
        list: PageRequest {
            after,
            ..PageRequest::every()
        },
    })
    .await
}

impl Pages {
    pub(crate) fn read_threads(&mut self, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let read = threads(cx.host(), doc.page.id);
        cx.load(self, read, |view| &mut view.talk.threads);
        if let Some(open) = self.talk.open {
            self.read_notes(open, cx);
        }
    }

    fn read_notes(&mut self, thread: u64, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let read = notes(cx.host(), doc.page.id, thread);
        cx.load(self, read, |view| &mut view.talk.notes);
    }

    pub(crate) fn comments_on(&self) -> Option<BlockId> {
        match self.side {
            Side::Comments(block) => block,
            _ => None,
        }
    }

    pub(crate) fn open_comments(
        &mut self,
        block: BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.side = Side::Comments(Some(block));
        self.talk.open = None;
        self.talk.notes = Loadable::Idle;
        window.focus("pages-comment-draft");
        cx.notify();
    }

    pub(crate) fn start_comment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(block) = self.focus else { return };
        self.open_comments(block, window, cx);
    }

    pub(crate) fn reveal_block(&mut self, block: BlockId) {
        self.reveals += 1;
        self.reveal = Some((block, self.reveals));
        self.focus = Some(block);
        self.pending_focus = Some(block);
    }

    pub(crate) fn open_thread(&mut self, thread: u64, block: BlockId, cx: &mut Context<Self>) {
        let same = self.talk.open == Some(thread);
        self.talk.open = match same {
            true => None,
            false => Some(thread),
        };
        self.talk.notes = Loadable::Idle;
        if !same {
            self.read_notes(thread, cx);
            self.reveal_block(block);
        }
        cx.notify();
    }

    pub(crate) fn block_link(&self, block: BlockId) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let (page, block) = (doc.page.id.to_string(), block.to_string());
        ducklink::mint(&self.chain, pages::PROGRAM, &[&page, &block])
    }

    fn send(&mut self, op: Op, sent: fn(&mut Pages), cx: &mut Context<Self>) {
        self.talk.sending = true;
        let host = cx.host();
        let work = async move { host.ask::<Submit<pages::Pages>>(op).await };
        cx.land(work, move |view, answer, cx| {
            view.talk.sending = false;
            match answer {
                Ok(_) => sent(view),
                Err(refusal) => view.note = Some(design::sentence(&refusal)),
            }
            view.read_threads(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn send_comment(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(block)) = (&self.doc, self.comments_on()) else {
            return;
        };
        let text = self.talk.draft.text().trim().to_owned();
        if text.is_empty() | self.talk.sending {
            return;
        }
        let op = Op::Comment {
            page: doc.page.id,
            block,
            marks: marked(&text, &self.names),
            text,
        };
        self.send(op, |view| view.talk.draft.reset(""), cx);
    }

    pub(crate) fn send_reply(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(thread)) = (&self.doc, self.talk.open) else {
            return;
        };
        let text = self.talk.reply.text().trim().to_owned();
        if text.is_empty() | self.talk.sending {
            return;
        }
        let op = Op::Reply {
            page: doc.page.id,
            thread,
            marks: marked(&text, &self.names),
            text,
        };
        self.send(op, |view| view.talk.reply.reset(""), cx);
    }

    pub(crate) fn resolve(&mut self, thread: u64, resolved: bool, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let op = Op::Resolve {
            page: doc.page.id,
            thread,
            resolved,
        };
        self.send(op, |_| {}, cx);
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
}
