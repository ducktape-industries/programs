//! Who is writing or thinking in a conversation and beside which message: where each agent's
//! mark from harness's Working stands in a pane, and the mark, its box and draft every view draws.
#[cfg(test)]
mod tests;

use harness::{ActivityState, Working};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, ElementId, Stateful};

/// What an agent is doing where its mark stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    /// Asking its model or running a tool.
    Thinking,
    /// Writing a post.
    Writing,
}

impl Doing {
    pub fn of(state: &ActivityState) -> Doing {
        match state {
            ActivityState::Answering => Doing::Writing,
            _ => Doing::Thinking,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            Doing::Thinking => "thinking…",
            Doing::Writing => "writing…",
        }
    }
}

/// Where a mark stands in one pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Beside the message at this seq.
    Beside(u64),
    /// After the pane's last message.
    End,
}

/// Where `work` stands in a pane: the conversation's own list (`thread_pane` None), where a mark
/// stands beside the message it answers when `drawn` holds it and at the end otherwise, or one
/// thread open in a pane of its own, which shows only the marks answering that thread, at its end.
pub fn spot(work: &Working, thread_pane: Option<u64>, drawn: impl Fn(u64) -> bool) -> Option<Spot> {
    match (thread_pane, work.place.root()) {
        (Some(open), Some(root)) if open == root => Some(Spot::End),
        (Some(_), _) => None,
        (None, Some(root)) if drawn(root) => Some(Spot::Beside(root)),
        (None, _) => Some(Spot::End),
    }
}

/// One mark as a pane draws it: whose, what it says, and whether its draft is open under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub conversation: u64,
    pub agent: u64,
    pub name: String,
    pub doing: Doing,
    pub draft: Option<String>,
}

impl Shown {
    pub fn of(work: &Working, name: String, open: Option<u64>) -> Shown {
        let pressed = open == Some(work.conversation);
        let has_words = !work.text.is_empty();
        let draft = (pressed && has_words).then(|| work.text.clone());
        Shown {
            conversation: work.conversation,
            agent: work.agent,
            name,
            doing: Doing::of(&work.state),
            draft,
        }
    }

    pub fn said(&self) -> String {
        format!("{} · {}", self.name, self.doing.words())
    }
}

/// The mark's face: the agent's name and what it does, on the agent tint, filled while its draft
/// is open. The caller gives it its role and what pressing it does.
pub fn mark(
    id: impl Into<ElementId>,
    shown: &Shown,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (ground, ink) = match shown.draft.is_some() {
        true => (theme.agent, theme.background),
        false => (theme.agent_soft, theme.agent),
    };
    div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .px(design::space::SM)
        .py(design::space::HAIR)
        .rounded(design::space::MD)
        .bg(ground)
        .text_color(ink)
        .text_type(ladder.caption)
        .whitespace_nowrap()
        .cursor_pointer()
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(shown.said())
        .child(shown.said())
}

pub fn under(
    id: impl Into<ElementId>,
    faces: impl IntoIterator<Item = impl IntoElement>,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_wrap()
        .gap(design::space::XXS)
        .children(faces)
}

/// An open mark's draft: the post as written so far, under a caption naming whose it is.
pub fn draft(
    id: impl Into<ElementId>,
    shown: &Shown,
    body: Vec<AnyElement>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .px(design::space::MD)
        .py(design::space::SM)
        .rounded(design::space::SM)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .role(Role::Status)
        .aria_live(view::accesskit::Live::Polite)
        .aria_label(format!("{}’s draft", shown.name))
        .child(
            div()
                .text_type(ladder.caption)
                .text_color(theme.muted)
                .child(format!("{}’s draft", shown.name)),
        )
        .child(
            div()
                .text_type(ladder.body)
                .text_color(theme.foreground)
                .children(body),
        )
}
