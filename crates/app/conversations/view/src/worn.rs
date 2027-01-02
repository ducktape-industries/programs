//! What the face beside a message wears: its author's own, for the newest face of an agent in a
//! list whether that agent is at work here, and the ring round one writing an answer told as a story.
use view::design::{Face, Rim, Stirs};
use view::faces::Worn;
use view::prelude::*;
use view::{Div, Stateful};

use crate::message::ChatMessage;
use crate::{Conversation, Pane};
use conversations_contract::Principal;

/// A row's face, with the ring round it where it has one.
#[derive(Clone, PartialEq)]
pub(crate) struct Beside {
    worn: Worn,
    rim: Option<Rim>,
}

impl Beside {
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

/// What the face on an author's card wears: an agent's says whether it is at work here, as its newest
/// one does, whichever of its messages the card was opened from.
pub(crate) fn on_a_card(chat: &Conversation, author: &Principal, account: u64) -> Worn {
    let names = chat.names();
    let is_run_here = crate::message::agent(names, author) && names.network(author).is_none();
    let at_work = is_run_here
        .then(|| (chat.work()).tells(move |work| work.at_work(account)))
        .flatten();
    let stirs = at_work.map(|at_work| match at_work {
        true => Stirs::AtWork { called: false },
        false => Stirs::Asleep { nods_off: None },
    });
    chat.faces().stirring(account, stirs)
}

/// Whether the message's agent stands at the pane's end with a face of its own, which tells of its work
/// in place of the one beside this message.
pub(crate) fn works_elsewhere(chat: &Conversation, pane: Pane, message: &ChatMessage) -> bool {
    let agent = message.from.account().filter(|_| message.newest_face);
    agent.is_some_and(|agent| crate::working::stands_at_the_end(chat, pane, agent))
}

fn stirs(chat: &Conversation, pane: Pane, message: &ChatMessage, cx: &App) -> Option<Stirs> {
    let speaks_for_its_agent = message.newest_face && message.network.is_none();
    let agent = message.from.account().filter(|_| speaks_for_its_agent)?;
    if crate::working::stands_at_the_end(chat, pane, agent) {
        return None;
    }
    let at_work = (chat.work()).tells(move |work| work.at_work(agent))?;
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
