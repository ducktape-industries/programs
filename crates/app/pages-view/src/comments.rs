//! A page's comments, kept by the pages program: one discussion on each block with its notes in
//! order, the one open at its block, a note shown at once while it lands, and its mentions picked
//! whole from the shared @ picker. A version's note still names an `@name` by its words.
use std::cell::RefCell;
use std::collections::BTreeMap;

use mention_view::MentionChoice;
use pages::{BlockId, Marked, Note, Op, PageId, PageRequest, Style, Threaded};
use view::TextField;
use view::design;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::inline::Names;
use crate::ui::talk::DRAFT;
use crate::{Pages, Pending, Side, words};

const OVERDRAW: f32 = 600.;

pub(crate) enum Entry<'a> {
    Note(usize, &'a Note),
    Thread(&'a Threaded),
    Sending(&'a Pending),
}

impl Entry<'_> {
    pub(crate) fn key(&self) -> String {
        match self {
            Self::Note(at, note) => format!("note-{}-{at}", note.height),
            Self::Thread(threaded) => format!("thread-{}", threaded.thread.thread),
            Self::Sending(pending) => format!("sending-{}", pending.sent),
        }
    }

    fn height(&self) -> u64 {
        match self {
            Self::Note(_, note) => note.height,
            Self::Thread(threaded) => threaded.opening.height,
            Self::Sending(_) => u64::MAX,
        }
    }
}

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
                    view.talk.heard(block, said, me);
                }
                Err(refusal) => cx.log_refused("the block's comments", &refusal),
            }
            cx.notify();
        })
        .detach();
    }

    pub(crate) fn comment_head(&mut self, height: u64, cx: &mut Context<Self>) {
        let Some(pending) = &self.talk.pending else {
            return;
        };
        let (sent, block) = (pending.sent, pending.block);
        let Some((frame, until)) = pending.frame else {
            return;
        };
        let read = crate::store::landed(cx.host(), frame);
        cx.land(read, move |view, landed, cx| {
            let Ok(landed) = landed else { return };
            if !view.talk.sending(sent) {
                return;
            }
            let carried = view.talk.carried(landed, height > until);
            match (carried, view.talk.on == Some(block)) {
                (true, true) => view.read_notes(block, cx),
                (true, false) => view.talk.pending = None,
                (false, _) => {}
            }
            cx.notify();
        })
        .detach();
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
        self.show_comments(block, cx);
        window.focus(DRAFT);
    }

    pub(crate) fn show_comments(&mut self, block: BlockId, cx: &mut Context<Self>) {
        if self.talk.on == Some(block) {
            return;
        }
        self.talk.stash_draft();
        self.talk.on = Some(block);
        self.talk.notes = Loadable::Idle;
        self.talk.refused = None;
        self.talk.unfolded = false;
        self.talk.take_unsent();
        self.read_notes(block, cx);
        cx.notify();
    }

    pub(crate) fn resting(&self) -> Option<BlockId> {
        (self.side == Side::Discussion).then_some(pages::TITLE)
    }

    pub(crate) fn close_comments(&mut self, cx: &mut Context<Self>) {
        if let Some(block) = self.resting() {
            return self.show_comments(block, cx);
        }
        self.talk.stash_draft();
        self.talk.on = None;
        self.talk.notes = Loadable::Idle;
        cx.notify();
    }

    pub(crate) fn talk_follows(&mut self, block: BlockId, cx: &mut Context<Self>) {
        let discussed =
            (self.discussion_of(block)).is_some_and(|threaded| !threaded.thread.resolved);
        match (discussed, self.talk.on) {
            (true, _) => self.show_comments(block, cx),
            (false, Some(_)) => self.close_comments(cx),
            (false, None) => {}
        }
    }

    pub(crate) fn pressed_away(&mut self, cx: &mut Context<Self>) {
        if self.pointer.row() != self.talk.on {
            self.close_comments(cx);
        }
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

    pub(crate) fn comment_told(&self) -> Vec<String> {
        let (Some(doc), Some(me)) = (&self.doc, self.me) else {
            return Vec::new();
        };
        let (_, marks) = note_of(&self.talk.draft);
        let previous = (self.talk.notes.ready())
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

    pub(crate) fn timeline(&self) -> Vec<Entry<'_>> {
        let mut newest: BTreeMap<BlockId, &Threaded> = BTreeMap::new();
        for threaded in self.talk.threads.ready().into_iter().flatten() {
            let block = threaded.thread.block;
            let newer =
                (newest.get(&block)).is_none_or(|held| held.thread.thread < threaded.thread.thread);
            if newer {
                newest.insert(block, threaded);
            }
        }
        newest.remove(&pages::TITLE);
        let page: &[Note] = match self.talk.on {
            Some(pages::TITLE) => self
                .talk
                .notes
                .ready()
                .map(Vec::as_slice)
                .unwrap_or_default(),
            _ => &[],
        };
        let sending = (self.talk.pending.as_ref()).filter(|pending| pending.block == pages::TITLE);
        let mut entries: Vec<Entry<'_>> = (page.iter().enumerate())
            .map(|(at, note)| Entry::Note(at, note))
            .chain(newest.into_values().map(Entry::Thread))
            .chain(sending.map(Entry::Sending))
            .collect();
        entries.sort_by_key(Entry::height);
        entries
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
            block,
            text,
            marks,
            typed: self.talk.draft.text(),
            tokens: self.talk.draft.tokens(),
            frame: None,
            known: 0,
        };
        if !self.talk.send(pending, self.me.unwrap_or_default()) {
            return;
        }
        self.sends = sent;
        let host = cx.host();
        let work = async move { host.ask::<Submit<pages::Pages>>(op).await };
        cx.land(work, move |view, answer, cx| {
            if !view.talk.sending(sent) {
                return;
            }
            view.talk.submitted(answer);
            if view.talk.sending(sent) & (view.talk.on == Some(block)) {
                view.read_notes(block, cx);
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

fn held(notes: &[Note], me: u64, pending: &Pending) -> usize {
    notes
        .iter()
        .filter(|note| {
            (note.by == me) & (note.text == pending.text) & (note.marks == pending.marks)
        })
        .count()
}

impl crate::Talk {
    pub(crate) fn can_send(&self) -> bool {
        self.pending.is_none() & self.notes.ready().is_some()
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
        let here = (self.pending.as_ref()).is_some_and(|pending| self.on == Some(pending.block));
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
        if here {
            self.refused = refusal.map(|refusal| design::sentence(&refusal));
        }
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
            if self.on == Some(pending.block) {
                self.refused = Some(why.into());
            }
            self.give_back(pending);
        }
        false
    }

    fn heard(&mut self, block: BlockId, said: Vec<Note>, me: u64) {
        if self.on != Some(block) {
            return;
        }
        let landed = (self.pending.as_ref())
            .filter(|pending| pending.block == block)
            .is_some_and(|pending| held(&said, me, pending) > pending.known);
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
        let here = self.on == Some(pending.block);
        match here & self.draft.text().is_empty() {
            true => self.draft.reset_with_tokens(pending.typed, pending.tokens),
            false => self.unsent.push(pending),
        }
    }

    fn stash_draft(&mut self) {
        let Some(block) = self.on else { return };
        if self.draft.text().trim().is_empty() {
            return;
        }
        self.unsent.push(Pending {
            sent: 0,
            block,
            text: String::new(),
            marks: Vec::new(),
            typed: self.draft.text(),
            tokens: self.draft.tokens(),
            frame: None,
            known: 0,
        });
        self.draft.reset("");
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

    fn shown(talk: &Talk, text: &str) -> bool {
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
            let mut talk = Talk {
                on: Some(1),
                notes: Loadable::Ready(vec![note(0, "again")]),
                ..Talk::default()
            };
            assert!(talk.send(refused_note(1, "again"), 21));
            talk.submitted(Ok(answer));
            assert_eq!(talk.refused.is_some(), predicted_refusal);
            talk.heard(1, vec![note(0, "again")], 21);
            assert!(talk.pending.is_some() & shown(&talk, "again"));
            assert!(!talk.carried(None, false));
            assert!(talk.pending.is_some());
            assert!(talk.carried(Some(true), false));
            talk.heard(1, vec![note(0, "again"), note(1, "again")], 21);
            assert!(talk.pending.is_none() & shown(&talk, "again"));
            assert_eq!(talk.draft.text(), "");
        }
    }

    #[test]
    fn no_note_is_sent_before_the_block_s_notes_are_read_or_while_one_is_pending() {
        let mut talk = Talk {
            on: Some(1),
            ..Talk::default()
        };
        talk.draft.reset("again");
        assert!(!talk.can_send() & !talk.send(refused_note(1, "again"), 21));
        assert!(talk.pending.is_none());
        assert_eq!(talk.draft.text(), "again");
        talk.notes = Loadable::Ready(vec![note(0, "again")]);
        assert!(talk.can_send() & talk.send(refused_note(1, "again"), 21));
        assert_eq!(talk.pending.as_ref().map(|pending| pending.known), Some(1));
        assert!(!talk.can_send() & !talk.send(refused_note(1, "more"), 21));
    }

    #[test]
    fn a_note_goes_back_to_its_box_only_once_no_block_carried_it_by_its_last_height() {
        let mut talk = Talk {
            on: Some(1),
            ..Talk::default()
        };
        talk.pending = Some(refused_note(1, "first"));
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

    #[test]
    fn a_draft_left_unsent_waits_for_its_block_and_comes_back_when_it_opens_again() {
        let mut talk = Talk {
            on: Some(1),
            ..Talk::default()
        };
        talk.draft.reset("half a thought");
        talk.stash_draft();
        talk.on = Some(2);
        talk.take_unsent();
        assert_eq!(talk.draft.text(), "");
        talk.stash_draft();
        talk.on = Some(1);
        talk.take_unsent();
        assert_eq!(
            (talk.draft.text().as_str(), talk.unsent.len()),
            ("half a thought", 0)
        );
    }

    fn threaded(thread: u64, block: BlockId) -> Threaded {
        Threaded {
            thread: pages::Thread {
                thread,
                block,
                by: 21,
                height: 0,
                resolved: false,
                notes: 1,
            },
            opening: note(1, "why"),
        }
    }

    fn opened_at(thread: u64, block: BlockId, height: u64) -> Threaded {
        let mut threaded = threaded(thread, block);
        threaded.opening.height = height;
        threaded
    }

    #[test]
    fn the_timeline_runs_page_notes_and_block_threads_by_height_then_the_note_sending() {
        let mut view = Pages::default();
        view.talk.threads = Loadable::Ready(vec![
            opened_at(1, 4, 20),
            opened_at(2, pages::TITLE, 5),
            opened_at(3, 9, 40),
            opened_at(4, 4, 30),
        ]);
        view.talk.on = Some(pages::TITLE);
        view.talk.notes = Loadable::Ready(vec![
            Note {
                height: 10,
                ..note(0, "first")
            },
            Note {
                height: 35,
                ..note(1, "second")
            },
        ]);
        view.talk.pending = Some(refused_note(pages::TITLE, "next"));
        let keys: Vec<String> = view.timeline().iter().map(Entry::key).collect();
        assert_eq!(
            keys,
            [
                "note-10-0",
                "thread-4",
                "note-35-1",
                "thread-3",
                "sending-1"
            ]
        );
        view.talk.on = Some(4);
        let keys: Vec<String> = view.timeline().iter().map(Entry::key).collect();
        assert_eq!(keys, ["thread-4", "thread-3", "sending-1"]);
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
