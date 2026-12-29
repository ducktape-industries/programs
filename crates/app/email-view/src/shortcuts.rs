//! The keys Email hears wherever the focus is, but in a field: through the mail of the list, and what
//! is done with the one that is open.
use view::Shortcut;
use view::design::Way;
use view::prelude::*;
use view::{Div, Stateful};
use writing_view::Format;

use crate::Email;
use crate::inboxes::FIND;
use crate::writing::SEND;

const NEXT: Shortcut =
    Shortcut::new("email/next", crate::sentences::next_mail, &["j"]).while_not_typing();
const PREVIOUS: Shortcut =
    Shortcut::new("email/previous", crate::sentences::previous_mail, &["k"]).while_not_typing();
const ANSWER: Shortcut =
    Shortcut::new("email/answer", crate::sentences::write_answer, &["r"]).while_not_typing();
const ARCHIVE: Shortcut = Shortcut::new(
    "email/archive",
    crate::sentences::archive_or_bring_back,
    &["e"],
)
.while_not_typing();
const SEARCH: Shortcut =
    Shortcut::new("email/search", crate::sentences::search_mail, &["/"]).while_not_typing();

pub(crate) const SHORTCUTS: &[Shortcut] = &[
    SEND,
    NEXT,
    PREVIOUS,
    ANSWER,
    ARCHIVE,
    SEARCH,
    Shortcut::FIND,
    Format::Bold.shortcut(),
    Format::Italic.shortcut(),
    Format::Link.shortcut(),
    Format::List.shortcut(),
    Format::Quote.shortcut(),
    Format::Code.shortcut(),
    Format::CodeBlock.shortcut(),
];

/// The root of the view with the keys it hears, those of the list only while that is on screen.
pub(crate) fn hears(
    root: Stateful<Div>,
    sees_list: bool,
    cx: &mut Context<Email>,
) -> Stateful<Div> {
    let steps = |way: Way, cx: &mut Context<Email>| {
        cx.listener(move |view: &mut Email, _: &KeyDownEvent, _, cx| view.step_to(way, cx))
    };
    let (next, previous) = (steps(Way::Down, cx), steps(Way::Up, cx));
    let answer =
        cx.listener(|view: &mut Email, _: &KeyDownEvent, window, cx| view.begin_answer(window, cx));
    let archive = cx.listener(|view: &mut Email, _: &KeyDownEvent, _, cx| view.turn_archived(cx));
    let look = |cx: &mut Context<Email>| {
        cx.listener(|view: &mut Email, _: &KeyDownEvent, window, cx| view.look(window, cx))
    };
    let root = root
        .on_shortcut(NEXT, next)
        .on_shortcut(PREVIOUS, previous)
        .on_shortcut(ANSWER, answer)
        .on_shortcut(ARCHIVE, archive);
    match sees_list {
        true => (root.on_shortcut(SEARCH, look(cx))).on_shortcut(Shortcut::FIND, look(cx)),
        false => root,
    }
}

impl Email {
    /// Opens the mail next to the open one in the list, or its first.
    fn step_to(&mut self, way: Way, cx: &mut Context<Self>) {
        let Some(inbox) = &self.inbox else {
            return;
        };
        let held = inbox.get();
        let shown: Vec<_> = held.shown().collect();
        let open = self.route.thread();
        let at = shown.iter().position(|thread| Some(thread.id) == open);
        let to = match (at, way) {
            (None, _) => Some(0),
            (Some(at), Way::Down) => Some(at + 1),
            (Some(at), Way::Up) => at.checked_sub(1),
        };
        let to = to.and_then(|to| shown.get(to).copied().cloned());
        drop(shown);
        drop(held);
        if let Some(thread) = to {
            self.select(&thread, cx);
        }
    }

    /// Puts the caret in the field that looks through what stands there: the inboxes or the mail.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pane.is_open() {
            return window.focus(FIND);
        }
        self.look_for_mail(true, window, cx);
    }

    /// Puts the caret in the answer under the open mail, where one can be written.
    fn begin_answer(&mut self, window: &mut Window, _: &mut Context<Self>) {
        let is_open = self.route.thread().is_some();
        let draft = self.drafts.get(&self.route.letter()).filter(|_| is_open);
        if let Some(draft) = draft {
            window.focus(draft.text.first().id());
        }
    }

    /// Archives the open mail, or brings it back to the inbox.
    fn turn_archived(&mut self, cx: &mut Context<Self>) {
        let archived = self.talk.as_ref().and_then(|talk| {
            let talk = talk.get();
            let held = talk.thread()?;
            Some((held.thread.id, held.thread.archived))
        });
        if let Some((thread, archived)) = archived {
            self.archive(thread, !archived, cx);
        }
    }
}
