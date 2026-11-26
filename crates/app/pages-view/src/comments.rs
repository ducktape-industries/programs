//! A page's comments, kept by the pages program: one discussion on each block with its notes in
//! order, a box open under each block asked for, a note shown at once while it lands, and its
//! mentions picked whole from the shared @ picker. A version's note names an `@name` by its words.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use mention_view::MentionChoice;
use pages::{BlockId, Marked, Note, Op, PageId, PageRequest, Style, Threaded};
use view::TextField;
use view::design;
use view::methods::{BlockAsk, BlockRef, ChainBlock, Submit, Submitted};
use view::prelude::*;

use crate::inline::Names;
use crate::ui::talk::draft_id;
use crate::{Opened, Pages, Pending, words};

const OVERDRAW: f32 = 600.;

pub(crate) struct Feed {
    state: ListState,
    keys: RefCell<Vec<String>>,
}

impl Default for Feed {
    fn default() -> Self {
        let state = ListState::new(0, ListAlignment::Bottom, px(OVERDRAW));
        state.set_follow_mode(FollowMode::Tail);
        Self {
            state,
            keys: RefCell::default(),
        }
    }
}

impl Feed {
    pub(crate) fn rows(&self, keys: &[String]) -> ListState {
        let mut held = self.keys.borrow_mut();
        if *held != keys {
            let kept = (held.iter().zip(keys))
                .take_while(|(held, key)| held == key)
                .count();
            self.state.splice(kept..held.len(), keys.len() - kept);
            *held = keys.to_vec();
        }
        self.state.clone()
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

pub(crate) async fn followers(
    host: Host,
    page: PageId,
) -> Result<Vec<pages::AccountNumber>, Error> {
    host.query_all(|after| pages::ask::Followers {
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
        let open: Vec<BlockId> = self.talk.open.keys().copied().collect();
        for block in open {
            self.read_notes(block, cx);
        }
    }

    fn read_pins(&mut self, cx: &mut Context<Self>) {
        let Some(page) = self.doc.as_ref().map(|doc| doc.page.id) else {
            return;
        };
        let read = threads(cx.host(), page);
        cx.load_then(
            self,
            read,
            |view| &mut view.talk.threads,
            |view, cx| view.read_times(cx),
        );
        let read = editing(cx.host(), page);
        cx.load(self, read, |view| &mut view.editing);
        let read = followers(cx.host(), page);
        cx.load(self, read, |view| &mut view.talk.followers);
    }

    fn read_notes(&mut self, block: BlockId, cx: &mut Context<Self>) {
        let Some(doc) = &self.doc else { return };
        let page = doc.page.id;
        let read = discussion(cx.host(), page, block);
        cx.land(read, move |view, said, cx| {
            if view.doc.as_ref().is_none_or(|doc| doc.page.id != page) {
                return;
            }
            match said {
                Ok(said) => {
                    let me = view.me.unwrap_or_default();
                    if let Some(opened) = view.talk.open.get_mut(&block) {
                        opened.heard(said, me);
                    }
                    view.read_times(cx);
                }
                Err(refusal) => cx.log_refused("the block's comments", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn comment_head(&mut self, height: u64, cx: &mut Context<Self>) {
        let landing: Vec<(BlockId, u64, [u8; 32], u64)> = (self.talk.open.iter())
            .filter_map(|(block, opened)| {
                let pending = opened.pending.as_ref()?;
                let (frame, until) = pending.frame?;
                Some((*block, pending.sent, frame, until))
            })
            .collect();
        for (block, sent, frame, until) in landing {
            let read = crate::store::landed(cx.host(), frame);
            cx.land(read, move |view, landed, cx| {
                let Ok(landed) = landed else { return };
                let opened = view.talk.open.get_mut(&block);
                let Some(opened) = opened.filter(|opened| opened.sending(sent)) else {
                    return;
                };
                if opened.carried(landed, height > until) {
                    view.read_notes(block, cx);
                }
                cx.notify();
            })
            .detach();
        }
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

    pub(crate) fn read_times(&mut self, cx: &mut Context<Self>) {
        let notes =
            (self.talk.open.values()).flat_map(|opened| opened.notes.ready().into_iter().flatten());
        let threads = self.talk.threads.ready().into_iter().flatten();
        let openings = threads.map(|threaded| &threaded.opening);
        let heights: BTreeSet<u64> = (notes.chain(openings))
            .map(|note| note.height)
            .filter(|height| !self.talk.times.contains_key(height))
            .collect();
        for height in heights {
            self.talk.times.insert(height, None);
            let ask = BlockAsk {
                by: BlockRef::Height(height),
                most: 0,
            };
            let read = cx.host().ask::<ChainBlock>(ask);
            cx.land(read, move |view, block, cx| match block {
                Ok(block) => {
                    view.talk.times.insert(height, block.map(|block| block.time));
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("a note's block time", &refusal),
            })
            .detach();
        }
    }

    pub(crate) fn open_comments(
        &mut self,
        block: BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_box(block, cx);
        window.focus(draft_id(block));
    }

    pub(crate) fn open_box(&mut self, block: BlockId, cx: &mut Context<Self>) {
        if self.talk.open.contains_key(&block) {
            return;
        }
        self.talk.open.insert(block, Opened::default());
        self.read_notes(block, cx);
        cx.notify();
    }

    pub(crate) fn close_box(&mut self, block: BlockId, cx: &mut Context<Self>) {
        if !self.talk.open.get(&block).is_some_and(Opened::closable) {
            return;
        }
        self.talk.open.remove(&block);
        self.pending_focus = Some(block);
        cx.notify();
    }

    pub(crate) fn comment_selected(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(block) = self.selected.ids().first().copied() {
            self.open_comments(block, window, cx);
        }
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

    pub(crate) fn comment_told(&self, block: BlockId) -> Vec<String> {
        let (Some(doc), Some(me), Some(opened)) = (&self.doc, self.me, self.talk.open.get(&block))
        else {
            return Vec::new();
        };
        let (_, marks) = note_of(&opened.draft);
        let previous = (opened.notes.ready())
            .and_then(|notes| notes.last())
            .map(|note| pages::Previous {
                by: note.by,
                said_to: None,
            });
        let followers = (self.talk.followers.ready())
            .map(Vec::as_slice)
            .unwrap_or_default();
        pages::told_of_note(doc.page.by, me, &marks, previous.as_ref(), followers)
            .into_iter()
            .map(|(by, _)| self.name_of(by))
            .collect()
    }

    pub(crate) fn name_of(&self, account: u64) -> String {
        self.names
            .get(&account)
            .cloned()
            .unwrap_or_else(|| account.to_string())
    }

    pub(crate) fn block_text(&self, block: BlockId) -> Option<String> {
        let doc = self.doc.as_ref()?;
        let text = doc.sync.heard.nodes.get(&block)?.text.clone();
        (!text.trim().is_empty()).then_some(text)
    }

    pub(crate) fn timeline(&self) -> Vec<&Threaded> {
        let mut newest: BTreeMap<BlockId, &Threaded> = BTreeMap::new();
        for threaded in self.talk.threads.ready().into_iter().flatten() {
            let block = threaded.thread.block;
            let newer =
                (newest.get(&block)).is_none_or(|held| held.thread.thread < threaded.thread.thread);
            if newer {
                newest.insert(block, threaded);
            }
        }
        let mut threads: Vec<&Threaded> = newest.into_values().collect();
        threads.sort_by_key(|threaded| threaded.opening.height);
        threads
    }

    pub(crate) fn open_discussion(
        &mut self,
        block: BlockId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.reveals += 1;
        self.reveal = Some((block, self.reveals));
        self.open_comments(block, window, cx);
    }

    pub(crate) fn comment_menu(&self, block: BlockId) -> Vec<MentionChoice> {
        let opened = self.talk.open.get(&block);
        let Some(opened) = opened.filter(|opened| !opened.menu_closed) else {
            return Vec::new();
        };
        let Some((sigil, partial)) = mention_view::typed(&opened.draft) else {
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
        block: BlockId,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = self.comment_menu(block).len();
        let Some(last) = count.checked_sub(1) else {
            let plain = !event.keystroke.modifiers.shift & !self.touch;
            match event.keystroke.key.as_str() {
                "escape" => self.close_box(block, cx),
                "enter" if plain => self.send_comment(block, cx),
                _ => {}
            }
            return;
        };
        let Some(opened) = self.talk.open.get_mut(&block) else {
            return;
        };
        let active = opened.menu_active.min(last);
        match event.keystroke.key.as_str() {
            "up" => opened.menu_active = (active + last) % count,
            "down" => opened.menu_active = (active + 1) % count,
            "enter" => return self.pick_for_comment(block, active, window, cx),
            "escape" => opened.menu_closed = true,
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn comment_changed(&mut self, block: BlockId, cx: &mut Context<Self>) {
        if let Some(opened) = self.talk.open.get_mut(&block) {
            opened.menu_closed = false;
            opened.menu_active = 0;
        }
        cx.notify();
    }

    pub(crate) fn pick_for_comment(
        &mut self,
        block: BlockId,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(choice) = self.comment_menu(block).into_iter().nth(index) else {
            return;
        };
        let Some(opened) = self.talk.open.get_mut(&block) else {
            return;
        };
        let target = draft_id(block);
        for command in mention_view::pick(&opened.draft, &target, &choice) {
            window.dispatch(command);
        }
        opened.menu_active = 0;
        window.focus(target);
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
            let refusal = match &answer {
                Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Some(refusal),
                Ok(_) => None,
            };
            if let Some(refusal) = refusal
                && let Some(opened) = view.talk.open.get_mut(&block)
            {
                opened.refused = Some(design::sentence(refusal));
            }
            view.read_threads(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn send_comment(&mut self, block: BlockId, cx: &mut Context<Self>) {
        let (Some(doc), Some(opened)) = (&self.doc, self.talk.open.get(&block)) else {
            return;
        };
        let (text, marks) = note_of(&opened.draft);
        if text.is_empty() {
            return;
        }
        let page = doc.page.id;
        let op = Op::Comment {
            page,
            block,
            text: text.clone(),
            marks: marks.clone(),
        };
        let sent = self.sends + 1;
        let pending = Pending {
            sent,
            text,
            marks,
            typed: opened.draft.text(),
            tokens: opened.draft.tokens(),
            frame: None,
            known: 0,
        };
        let me = self.me.unwrap_or_default();
        let Some(opened) = self.talk.open.get_mut(&block) else {
            return;
        };
        if !opened.send(pending, me) {
            return;
        }
        self.sends = sent;
        let host = cx.host();
        let work = async move { host.ask::<Submit<pages::Pages>>(op).await };
        cx.land(work, move |view, answer, cx| {
            let opened = view.talk.open.get_mut(&block);
            let Some(opened) = opened.filter(|opened| opened.sending(sent)) else {
                return;
            };
            opened.submitted(answer);
            if opened.sending(sent) {
                view.read_notes(block, cx);
            }
            view.read_pins(cx);
            cx.notify();
        })
        .detach();
        cx.notify();
    }

}

fn held(notes: &[Note], me: u64, pending: &Pending) -> usize {
    notes
        .iter()
        .filter(|note| {
            (note.by == me) & (note.text == pending.text) & (note.marks == pending.marks)
        })
        .count()
}

impl Opened {
    pub(crate) fn can_send(&self) -> bool {
        self.pending.is_none() & self.notes.ready().is_some()
    }

    pub(crate) fn closable(&self) -> bool {
        self.pending.is_none()
    }

    fn send(&mut self, mut pending: Pending, me: u64) -> bool {
        let Some(notes) = self.notes.ready().filter(|_| self.pending.is_none()) else {
            return false;
        };
        pending.known = held(notes, me, &pending);
        self.pending = Some(pending);
        self.refused = None;
        self.draft.reset("");
        true
    }

    fn submitted(&mut self, answer: Result<Submitted, Error>) {
        let (frame, refusal) = match answer {
            Ok(Submitted::Applied { frame, until, .. } | Submitted::InDoubt { frame, until }) => {
                (Some((frame, until)), None)
            }
            Ok(Submitted::Refused {
                frame,
                until,
                refusal,
            }) => (Some((frame, until)), Some(refusal)),
            Err(refusal) => (None, Some(refusal)),
        };
        self.refused = refusal.map(|refusal| design::sentence(&refusal));
        match (frame, self.pending.take()) {
            (Some(frame), Some(mut pending)) => {
                pending.frame = Some(frame);
                self.pending = Some(pending);
            }
            (None, Some(pending)) => self.give_back(pending),
            (_, None) => {}
        }
    }

    fn carried(&mut self, landed: Option<bool>, past: bool) -> bool {
        let why = match landed {
            Some(true) => return true,
            Some(false) => words::COMMENT_REFUSED,
            None if past => words::COMMENT_LAPSED,
            None => return false,
        };
        if let Some(pending) = self.pending.take() {
            self.refused = Some(why.into());
            self.give_back(pending);
        }
        false
    }

    fn heard(&mut self, said: Vec<Note>, me: u64) {
        let landed =
            (self.pending.as_ref()).is_some_and(|pending| held(&said, me, pending) > pending.known);
        if landed {
            self.pending = None;
            self.refused = None;
        }
        self.notes = Loadable::Ready(said);
    }

    fn sending(&self, sent: u64) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|pending| pending.sent == sent)
    }

    fn give_back(&mut self, pending: Pending) {
        let since = self.draft.text();
        if since.is_empty() {
            return self.draft.reset_with_tokens(pending.typed, pending.tokens);
        }
        let shift = pending.typed.len() + 1;
        let moved = self.draft.tokens().into_iter().map(|token| {
            let (start, end) = (token.range.start as usize, token.range.end as usize);
            view::wire::TextToken {
                range: view::wire::TextRange::from(start + shift..end + shift),
                id: token.id,
            }
        });
        let tokens = pending.tokens.into_iter().chain(moved).collect();
        let typed = format!("{}\n{since}", pending.typed);
        self.draft.reset_with_tokens(typed, tokens);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn refused_note(typed: &str) -> Pending {
        Pending {
            sent: 1,
            text: typed.to_owned(),
            marks: Vec::new(),
            typed: typed.to_owned(),
            tokens: Vec::new(),
            frame: None,
            known: 0,
        }
    }

    fn note(n: u64, text: &str) -> Note {
        Note {
            n,
            by: 21,
            height: 0,
            text: text.to_owned(),
            marks: Vec::new(),
        }
    }

    fn shown(talk: &Opened, text: &str) -> bool {
        let listed = (talk.notes.ready()).is_some_and(|notes| notes.iter().any(|n| n.text == text));
        listed
            | talk
                .pending
                .as_ref()
                .is_some_and(|pending| pending.text == text)
    }

    #[test]
    fn a_sent_note_stays_listed_through_each_answer_and_a_stale_read_until_a_read_holds_it() {
        let answers = [
            Submitted::Applied {
                frame: [7; 32],
                until: 10,
                output: Vec::new(),
            },
            Submitted::Refused {
                frame: [7; 32],
                until: 10,
                refusal: view::host::malformed("refused by the test".to_owned()),
            },
            Submitted::InDoubt {
                frame: [7; 32],
                until: 10,
            },
        ];
        for answer in answers {
            let predicted_refusal = matches!(answer, Submitted::Refused { .. });
            let mut talk = Opened {
                notes: Loadable::Ready(vec![note(0, "again")]),
                ..Opened::default()
            };
            assert!(talk.send(refused_note("again"), 21));
            talk.submitted(Ok(answer));
            assert_eq!(talk.refused.is_some(), predicted_refusal);
            talk.heard(vec![note(0, "again")], 21);
            assert!(talk.pending.is_some() & shown(&talk, "again"));
            assert!(!talk.carried(None, false));
            assert!(talk.pending.is_some());
            assert!(talk.carried(Some(true), false));
            talk.heard(vec![note(0, "again"), note(1, "again")], 21);
            assert!(talk.pending.is_none() & shown(&talk, "again"));
            assert_eq!(talk.draft.text(), "");
        }
    }

    #[test]
    fn no_note_is_sent_before_the_block_s_notes_are_read_or_while_one_is_pending() {
        let mut talk = Opened::default();
        talk.draft.reset("again");
        assert!(!talk.can_send() & !talk.send(refused_note("again"), 21));
        assert!(talk.pending.is_none());
        assert_eq!(talk.draft.text(), "again");
        talk.notes = Loadable::Ready(vec![note(0, "again")]);
        assert!(talk.can_send() & talk.send(refused_note("again"), 21));
        assert_eq!(talk.pending.as_ref().map(|pending| pending.known), Some(1));
        assert!(!talk.can_send() & !talk.send(refused_note("more"), 21));
    }

    #[test]
    fn a_note_goes_back_to_its_box_only_once_no_block_carried_it_by_its_last_height() {
        let mut talk = Opened {
            pending: Some(refused_note("first")),
            ..Opened::default()
        };
        talk.submitted(Ok(Submitted::InDoubt {
            frame: [7; 32],
            until: 10,
        }));
        assert!(!talk.carried(None, false));
        assert!(talk.pending.is_some() & talk.draft.text().is_empty());
        assert!(!talk.carried(None, true));
        assert!(talk.pending.is_none());
        assert_eq!(talk.draft.text(), "first");
        assert_eq!(talk.refused.as_deref(), Some(words::COMMENT_LAPSED));
    }

    #[test]
    fn only_the_send_still_pending_takes_its_answer_after_the_page_was_left_and_opened_again() {
        let mut talk = Opened {
            pending: Some(refused_note("first")),
            ..Opened::default()
        };
        assert!(talk.sending(1));
        talk = Opened::default();
        talk.pending = Some(Pending {
            sent: 2,
            ..refused_note("second")
        });
        assert!(!talk.sending(1));
        assert!(talk.sending(2));
    }

    #[test]
    fn a_refused_note_comes_back_in_front_of_what_was_typed_since_with_its_mentions_kept() {
        let mut talk = Opened::default();
        talk.give_back(refused_note("first"));
        assert_eq!(talk.draft.text(), "first");
        let token = view::wire::TextToken {
            range: view::wire::TextRange::from(3..8),
            id: "<@21>".into(),
        };
        talk.draft.reset_with_tokens("hi @tech", vec![token]);
        talk.give_back(refused_note("back"));
        assert_eq!(talk.draft.text(), "back\nhi @tech");
        let ranges: Vec<(usize, usize)> = (talk.draft.tokens().iter())
            .map(|token| (token.range.start as usize, token.range.end as usize))
            .collect();
        assert_eq!(ranges, [(8, 13)]);
    }

    fn threaded(thread: u64, block: BlockId) -> Threaded {
        Threaded {
            thread: pages::Thread {
                thread,
                block,
                by: 21,
                height: 0,
                notes: 1,
            },
            resolved: false,
            opening: note(1, "why"),
        }
    }

    fn opened_at(thread: u64, block: BlockId, height: u64) -> Threaded {
        let mut threaded = threaded(thread, block);
        threaded.opening.height = height;
        threaded
    }

    #[test]
    fn the_timeline_holds_each_blocks_newest_thread_by_its_opening_height_whatever_is_open() {
        let mut view = Pages::default();
        view.talk.threads = Loadable::Ready(vec![
            opened_at(1, 4, 20),
            opened_at(2, pages::TITLE, 5),
            opened_at(3, 9, 40),
            opened_at(4, 4, 30),
        ]);
        let threads = |view: &Pages| -> Vec<u64> {
            (view.timeline().iter())
                .map(|threaded| threaded.thread.thread)
                .collect()
        };
        assert_eq!(threads(&view), [2, 4, 3]);
        view.talk.open.insert(4, Opened::default());
        view.talk.open.insert(pages::TITLE, Opened::default());
        assert_eq!(threads(&view), [2, 4, 3]);
    }

    #[test]
    fn the_feed_splices_from_the_first_row_that_changed() {
        let feed = Feed::default();
        let keys = |keys: &[&str]| keys.iter().map(|key| key.to_string()).collect::<Vec<_>>();
        assert_eq!(feed.rows(&keys(&["a", "b"])).item_count(), 2);
        assert_eq!(feed.rows(&keys(&["a", "b", "c"])).item_count(), 3);
        assert_eq!(feed.rows(&keys(&["a", "x"])).item_count(), 2);
        assert_eq!(feed.rows(&keys(&[])).item_count(), 0);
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
