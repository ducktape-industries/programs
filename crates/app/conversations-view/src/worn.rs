//! What the face beside a message wears: its author's own, and for the newest face of an agent in a
//! list whether that agent is at work here.
use view::design::Stirs;
use view::faces::Wearer;
use view::prelude::*;

use crate::message::ChatMessage;
use crate::working::at_work;
use crate::{Conversation, Pane};

/// Who a row's face is and how it stirs.
#[derive(Clone, PartialEq)]
pub(crate) struct Worn {
    pub wearer: Wearer,
    pub stirs: Option<Stirs>,
}

pub(crate) fn worn(
    chat: &Conversation,
    pane: Pane,
    message: &ChatMessage,
    cx: &mut Context<Conversation>,
) -> Worn {
    let wearer = chat.faces().by(&message.from, cx);
    let stirs = stirs(chat, pane, message, cx);
    Worn { wearer, stirs }
}

fn stirs(chat: &Conversation, pane: Pane, message: &ChatMessage, cx: &App) -> Option<Stirs> {
    let speaks_for_its_agent = message.newest_face && message.network.is_none();
    let agent = message.from.account().filter(|_| speaks_for_its_agent)?;
    let at_work = at_work(chat, agent)?;
    let shown = (at_work, message.id.clone());
    let moved = chat.stirred.row((pane, agent), shown, cx);
    let worked_on = moved.as_ref().map(|moved| {
        let (worked, on) = &moved.from;
        (*worked, *on == message.id)
    });
    let stirs = match at_work {
        true => Stirs::AtWork {
            called: worked_on == Some((false, true)),
        },
        false => Stirs::Asleep {
            nods_off: worked_on.filter(|(worked, _)| *worked).map(|_| 0),
        },
    };
    Some(stirs)
}
