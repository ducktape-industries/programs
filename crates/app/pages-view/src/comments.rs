//! A page's comments, kept by the pages program: one discussion on each block with its notes in
//! order, the one open at its block, a note shown at once while it lands, and its mentions picked
//! whole from the shared @ picker. A version's note still names an `@name` by its words.
use mention_view::MentionChoice;
use pages::{BlockId, Marked, Note, Op, PageId, PageRequest, Style, Threaded};
use view::TextField;
use view::design;
use view::methods::Submit;
use view::prelude::*;

use crate::inline::Names;
use crate::ui::talk::DRAFT;
use crate::{Pages, Pending};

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

pub(crate) fn note_of(field: &TextField) -> (String, Vec<Marked>) {
    let typed = field.text();
    let lead = typed.len() - typed.trim_start().len();
    let text = typed.trim().to_owned();
    let marks = field
        .tokens()
        .into_iter()
        .filter_map(|token| {
            mention_view::mentioned(&token.id)?;
            let start = (token.range.start as usize).checked_sub(lead)?;
            let end = (token.range.end as usize).checked_sub(lead)?;
            (end <= text.len()).then(|| Marked {
                start: start as u32,
                end: end as u32,
                style: Style::Mention(token.id.clone()),
            })
        })
        .collect();
    (text, marks)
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

pub(crate) async fn editing(host: Host, page: PageId) -> Result<Vec<pages::Editor>, Error> {
    host.query_all(|after| pages::ask::Editing {
        page,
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

async fn discussion(host: Host, page: PageId, block: BlockId) -> Result<Vec<Note>, Error> {
    let mut threads = host
        .query_all(|after| pages::ask::Threads {
            page,
            block: Some(block),
            list: PageRequest {
                after,
                ..PageRequest::every()
            },
        })
        .await?;
    threads.sort_by_key(|threaded| threaded.thread.thread);
    let mut said = Vec::new();
    for threaded in threads {
        said.extend(notes(host.clone(), page, threaded.thread.thread).await?);
    }
    Ok(said)
}

impl Pages {
    pub(crate) fn read_threads(&mut self, cx: &mut Context<Self>) {
        self.read_pins(cx);
        if let Some(block) = self.talk.on {
            self.read_notes(block, cx);
        }
    }

    fn read_pins(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let read = threads(cx.host(), page);
        cx.load(self, read, |view| &mut view.talk.threads);
        let read = editing(cx.host(), page);
        cx.load(self, read, |view| &mut view.editing);
    }

    fn read_notes(&mut self, block: BlockId, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let read = discussion(cx.host(), doc.page.id, block);
        cx.load(self, read, |view| &mut view.talk.notes);
    }

    pub(crate) fn editor_of(&self, block: BlockId) -> Option<u64> {
        self.editing
            .ready()?
            .iter()
            .find(|editor| editor.block == block)
            .map(|editor| editor.by)
    }

    pub(crate) fn discussion_of(&self, block: BlockId) -> Option<&Threaded> {
        self.talk
            .threads
            .ready()?
            .iter()
            .filter(|threaded| threaded.thread.block == block)
            .max_by_key(|threaded| threaded.thread.thread)
    }

    pub(crate) fn open_comments(
        &mut self,
        block: BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.talk.on == Some(block) {
            return self.close_comments(cx);
        }
        self.talk.on = Some(block);
        self.talk.notes = Loadable::Idle;
        self.talk.refused = None;
        self.talk.take_unsent();
        self.read_notes(block, cx);
        window.focus(DRAFT);
        cx.notify();
    }

    pub(crate) fn close_comments(&mut self, cx: &mut Context<Self>) {
        self.talk.on = None;
        self.talk.notes = Loadable::Idle;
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

    pub(crate) fn block_link(&self, block: BlockId) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let (page, block) = (doc.page.id.to_string(), block.to_string());
        ducklink::mint(&self.chain, pages::PROGRAM, &[&page, &block])
    }

    pub(crate) fn people(&self) -> Vec<MentionChoice> {
        mention_view::roster::mention_choices(&self.roster, &[])
            .iter()
            .map(|person| person.menu_choice())
            .collect()
    }

    pub(crate) fn comment_menu(&self) -> Vec<MentionChoice> {
        if self.talk.menu_closed {
            return Vec::new();
        }
        let Some((sigil, partial)) = mention_view::typed(&self.talk.draft) else {
            return Vec::new();
        };
        let people = self.people();
        mention_view::matching_choices(&people, sigil, &partial)
            .into_iter()
            .cloned()
            .collect()
    }

    pub(crate) fn comment_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.comment_menu().len();
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let active = self.talk.menu_active.min(last);
        match event.keystroke.key.as_str() {
            "up" => self.talk.menu_active = (active + last) % count,
            "down" => self.talk.menu_active = (active + 1) % count,
            "enter" => return self.pick_for_comment(active, window, cx),
            "escape" => self.talk.menu_closed = true,
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn comment_changed(&mut self, cx: &mut Context<Self>) {
        self.talk.menu_closed = false;
        self.talk.menu_active = 0;
        cx.notify();
    }

    pub(crate) fn pick_for_comment(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(choice) = self.comment_menu().into_iter().nth(index) else {
            return;
        };
        let target = ElementId::Name(DRAFT.into());
        for command in mention_view::pick(&self.talk.draft, &target, &choice) {
            window.dispatch(command);
        }
        self.talk.menu_active = 0;
        window.focus(target);
        cx.notify();
    }

    pub(crate) fn send_comment(&mut self, cx: &mut Context<Self>) {
        let (Some(doc), Some(block)) = (&self.doc, self.talk.on) else {
            return;
        };
        let (text, marks) = note_of(&self.talk.draft);
        let busy = self.talk.pending.is_some();
        if text.is_empty() | busy {
            return;
        }
        let page = doc.page.id;
        let op = Op::Comment {
            page,
            block,
            text: text.clone(),
            marks: marks.clone(),
        };
        self.sends += 1;
        let sent = self.sends;
        self.talk.pending = Some(Pending {
            sent,
            block,
            text,
            marks,
            typed: self.talk.draft.text(),
            tokens: self.talk.draft.tokens(),
        });
        self.talk.refused = None;
        self.talk.draft.reset("");
        let host = cx.host();
        let work = async move {
            host.clone().ask::<Submit<pages::Pages>>(op).await?;
            Ok::<_, Error>(discussion(host, page, block).await)
        };
        cx.land(work, move |view, answer, cx| {
            if !view.talk.sending(sent) {
                return;
            }
            let here = view.talk.on == Some(block);
            match answer {
                Ok(Ok(said)) if here => {
                    view.talk.notes = Loadable::Ready(said);
                    view.talk.pending = None;
                }
                Ok(_) => {
                    view.talk.pending = None;
                    if here {
                        view.read_notes(block, cx);
                    }
                }
                Err(refusal) => {
                    if here {
                        view.talk.refused = Some(design::sentence(&refusal));
                    }
                    if let Some(pending) = view.talk.pending.take() {
                        view.talk.give_back(pending);
                    }
                }
            }
            view.read_pins(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn resolve(&mut self, block: BlockId, resolved: bool, cx: &mut Context<Self>) {
        let (Some(doc), Some(threaded)) = (&self.doc, self.discussion_of(block)) else {
            return;
        };
        let page = doc.page.id;
        let op = Op::Resolve {
            page,
            thread: threaded.thread.thread,
            resolved,
        };
        let host = cx.host();
        let work = async move { host.ask::<Submit<pages::Pages>>(op).await };
        cx.land(work, move |view, answer, cx| {
            if view.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
                return;
            }
            if let Err(refusal) = &answer
                && view.talk.on == Some(block)
            {
                view.talk.refused = Some(design::sentence(refusal));
            }
            view.read_threads(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }
}

impl crate::Talk {
    fn sending(&self, sent: u64) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.sent == sent)
    }

    fn give_back(&mut self, pending: Pending) {
        let here = self.on == Some(pending.block);
        match here & self.draft.text().is_empty() {
            true => self.draft.reset_with_tokens(pending.typed, pending.tokens),
            false => self.unsent.push(pending),
        }
    }

    fn take_unsent(&mut self) {
        let Some(block) = self.on else { return };
        let at = self.unsent.iter().position(|unsent| unsent.block == block);
        if let Some(at) = at.filter(|_| self.draft.text().is_empty()) {
            let pending = self.unsent.remove(at);
            self.draft.reset_with_tokens(pending.typed, pending.tokens);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Talk;

    fn refused_note(block: BlockId, typed: &str) -> Pending {
        Pending {
            sent: 1,
            block,
            text: typed.to_owned(),
            marks: Vec::new(),
            typed: typed.to_owned(),
            tokens: Vec::new(),
        }
    }

    #[test]
    fn only_the_send_still_pending_takes_its_answer_after_the_page_was_left_and_opened_again() {
        let mut talk = Talk {
            pending: Some(refused_note(1, "first")),
            ..Talk::default()
        };
        assert!(talk.sending(1));
        talk = Talk::default();
        talk.pending = Some(Pending {
            sent: 2,
            ..refused_note(1, "second")
        });
        assert!(!talk.sending(1));
        assert!(talk.sending(2));
    }

    #[test]
    fn a_refused_note_comes_back_only_into_its_own_blocks_empty_box() {
        let mut talk = Talk {
            on: Some(1),
            ..Talk::default()
        };
        talk.give_back(refused_note(1, "first"));
        assert_eq!(talk.draft.text(), "first");
        talk.draft.reset("typed since");
        talk.give_back(refused_note(1, "second"));
        assert_eq!(talk.draft.text(), "typed since");
        talk.draft.reset("");
        talk.on = Some(2);
        talk.take_unsent();
        assert_eq!(talk.draft.text(), "");
        talk.on = Some(1);
        talk.take_unsent();
        assert_eq!(
            (talk.draft.text().as_str(), talk.unsent.len()),
            ("second", 0)
        );
    }

    fn names() -> Names {
        Names::from([
            (21, "tech".to_owned()),
            (17, "chief".to_owned()),
            (5, "twin".to_owned()),
            (6, "twin".to_owned()),
        ])
    }

    #[test]
    fn a_note_takes_its_mentions_from_the_field_tokens_and_trims_around_them() {
        let mut field = TextField::default();
        let token = |range: std::ops::Range<usize>, id: &str| view::wire::TextToken {
            range: view::wire::TextRange::from(range),
            id: id.into(),
        };
        field.reset_with_tokens(
            "  hi @tech look ",
            vec![token(5..10, "<@21>"), token(11..15, "[#x](y)")],
        );
        let (text, marks) = note_of(&field);
        assert_eq!(text, "hi @tech look");
        assert_eq!(
            marks,
            vec![Marked {
                start: 3,
                end: 8,
                style: Style::Mention("<@21>".into()),
            }]
        );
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
