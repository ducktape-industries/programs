//! What each account says it is up to, as identity keeps it, said beside its name over its posts. A
//! line that changes while it is on screen rolls up out of the way of the next.
use std::collections::BTreeMap;

use view::prelude::*;
use view::{Div, Stateful};

use crate::message::ChatMessage;
use crate::state::Pane;
use crate::{Conversation, queries};

#[derive(Default)]
pub(crate) struct Statuses {
    read: Reread<BTreeMap<u64, String>>,
    moves: design::Moves<(Pane, String), Option<String>>,
}

/// One post's line, and its newest change on screen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Status {
    now: Option<String>,
    moved: Option<design::Moved<Option<String>>>,
}

impl Conversation {
    pub(crate) fn read_statuses(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |chat| &mut chat.statuses.read,
            |_, reading| queries::statuses(reading.host()),
            Self::read_statuses,
        );
    }

    pub(crate) fn status(&self, pane: Pane, message: &ChatMessage, cx: &App) -> Status {
        let read = self.statuses.read.ready();
        let Some(says) = read.filter(|_| message.show_author) else {
            return Status::default();
        };
        let now = (message.from.account())
            .and_then(|account| says.get(&account))
            .cloned();
        let row = (pane, message.id.clone());
        let moved = self.statuses.moves.row(row, now.clone(), cx);
        Status { now, moved }
    }
}

pub(crate) fn draw(
    chat: &Conversation,
    message: &ChatMessage,
    pane: Pane,
    cx: &App,
    theme: &Theme,
    ladder: &design::Ladder,
) -> Option<Stateful<Div>> {
    let Status { now, moved } = chat.status(pane, message, cx);
    let now = now?;
    let height = design::rem(18.);
    let pill = |part: &str, said: &str| {
        div()
            .id(format!("chat-message-{}-status{part}", message.id))
            .h(height)
            .min_w(px(0.))
            .max_w_full()
            .px(design::space::SM)
            .rounded_full()
            .bg(theme.surface_raised)
            .text_type(ladder.caption)
            .line_height(height)
            .text_color(theme.muted)
            .truncate()
            .child(said.to_owned())
    };
    let shown = pill("", &now);
    Some(match moved {
        None => shown,
        Some(design::Moved { from: None, .. }) => shown.motion(design::arrives()),
        Some(design::Moved {
            from: Some(was),
            times,
        }) => {
            let place = format!("chat-message-{}-status-{times}", message.id);
            design::rolls(place, design::rem(20.), pill("-was", &was), shown)
        }
    })
}
