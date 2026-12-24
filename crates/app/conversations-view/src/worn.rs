//! What the face beside a message wears: its author's own, for the newest face of an agent in a
//! list whether that agent is at work here, and the ring round one writing an answer told as a story.
use view::design::{Face, Rim, Stirs};
use view::faces::Worn;
use view::prelude::*;
use view::{Div, Stateful};

use crate::message::ChatMessage;
use crate::working::at_work;
use crate::{Conversation, Pane};

/// A row's face, with the ring round it where it has one.
#[derive(Clone, PartialEq)]
pub(crate) struct Beside {
    worn: Worn,
    rim: Option<Rim>,
}

impl Beside {
    pub(crate) fn still(wearer: view::faces::Wearer) -> Self {
        Self {
            worn: wearer.into(),
            rim: None,
        }
    }

    pub(crate) fn drawn(
        self,
        id: impl Into<ElementId>,
        size: Face,
        theme: &Theme,
    ) -> Stateful<Div> {
        let face = design::stirring(self.worn, size, theme);
        match self.rim {
            Some(rim) => design::rimmed(id, face, size, Some(rim), theme),
            None => face.id(id),
        }
    }
}

pub(crate) fn worn(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
) -> Beside {
    let stirs = stirs(chat, pane, message, cx);
    let worn = match message.from.account() {
        Some(author) => chat.faces().stirring(author, stirs),
        None => chat.faces().by(&message.from).into(),
    };
    let rim = message.is_told_as_written().then_some(Rim::Runs);
    Beside { worn, rim }
}

fn stirs(chat: &Conversation, pane: Pane, message: &ChatMessage, cx: &App) -> Option<Stirs> {
    let speaks_for_its_agent = message.newest_face && message.network.is_none();
    let agent = message.from.account().filter(|_| speaks_for_its_agent)?;
    let another_face_works = crate::working::stands_at_the_end(chat, pane, agent);
    if another_face_works {
        return None;
    }
    let at_work = at_work(chat, agent)?;
    let shown = (at_work, message.id.clone());
    let moved = chat.drawn(pane).borrow().stirred.row(agent, shown, cx);
    let worked_on = moved.as_ref().map(|moved| {
        let (worked, on) = &moved.from;
        (*worked, *on == message.id)
    });
    let has_just_finished = worked_on.is_some_and(|(worked, _)| worked);
    let stirs = match (at_work, has_just_finished) {
        (true, _) => Stirs::AtWork {
            called: worked_on == Some((false, true)),
        },
        (false, true) => Stirs::Finished,
        (false, false) => Stirs::Asleep { nods_off: None },
    };
    Some(stirs)
}
