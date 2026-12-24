//! What the face beside a message wears: its author's own, and for the newest face of an agent in a
//! list whether that agent is at work here.
use view::design::Stirs;
use view::faces::Worn;
use view::prelude::*;

use crate::message::ChatMessage;
use crate::working::at_work;
use crate::{Conversation, Pane};

pub(crate) fn worn(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
) -> Worn {
    let stirs = stirs(chat, pane, message, cx);
    match message.from.account() {
        Some(author) => chat.faces().stirring(author, stirs),
        None => chat.faces().by(&message.from).into(),
    }
}

fn stirs(chat: &Conversation, pane: Pane, message: &ChatMessage, cx: &App) -> Option<Stirs> {
    let speaks_for_its_agent = message.newest_face && message.network.is_none();
    let agent = message.from.account().filter(|_| speaks_for_its_agent)?;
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
