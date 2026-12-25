//! The rooms its embedder names (chat's rooms): asked again when the embedder moves `Given::rooms`,
//! and linked where a message's `#word` is one room's name alone. The menu a `#` opens is asked for
//! as a person starts one, and drawn once it is answered; an embedder that never moves
//! `Given::rooms` names none.
use conversations_contract::Address;
use conversations_contract::frame::{NamedRoom, NamedRooms, ROOMS, ROOMS_OFFERED, RoomsAsk};
use view::methods::{FrameAsk, FrameAsking};
use view::prelude::*;

use crate::Conversation;
use crate::composer::MentionChoice;

/// The rooms the embedder named at its `given` move.
#[derive(Default)]
pub(crate) struct Named {
    pub(crate) given: u64,
    asked_at: u64,
    rooms: NamedRooms,
    menu: Menu,
    _asking: Option<Task<()>>,
}

/// What the `#` a person writes offers.
#[derive(Default)]
enum Menu {
    #[default]
    Unsought,
    Sought,
    Asked,
    Offered(NamedRooms),
}

impl Named {
    pub(crate) fn seek(&mut self) {
        self.menu = Menu::Sought;
    }

    /// Each room's name, by its link.
    pub(crate) fn links(&self) -> Vec<(String, String)> {
        (self.rooms.rooms.iter())
            .map(|room| (room.name.clone(), room.link.clone()))
            .collect()
    }

    fn offered(&self) -> Option<&[NamedRoom]> {
        match &self.menu {
            Menu::Offered(offered) => Some(&offered.rooms),
            Menu::Unsought | Menu::Sought | Menu::Asked => None,
        }
    }
}

fn asking(kind: &str, at: &Address) -> FrameAsking {
    let ask = RoomsAsk { at: at.clone() };
    FrameAsking {
        kind: kind.to_owned(),
        body: conversations_contract::frame::encode(&ask),
    }
}

fn read(answered: Result<Vec<u8>, Error>) -> Option<NamedRooms> {
    let body = answered.ok()?;
    conversations_contract::frame::decode::<NamedRooms>(&body)
}

impl Conversation {
    pub(crate) fn settle_named(&mut self, cx: &mut Context<Self>) {
        let hears = self.reads.hears;
        let Some(room) = self.room.as_ref().filter(|_| hears) else {
            return;
        };
        let at = crate::place::address(&room.id);
        if self.named.asked_at != self.named.given {
            self.ask_which_rooms(&at, cx);
        }
        let is_sought = matches!(self.named.menu, Menu::Sought) & (self.named.given != 0);
        if is_sought {
            self.ask_what_to_offer(&at, cx);
        }
    }

    fn ask_which_rooms(&mut self, at: &Address, cx: &mut Context<Self>) {
        let given = self.named.given;
        self.named.asked_at = given;
        let answer = cx.host().ask::<FrameAsk>(asking(ROOMS, at));
        cx.land(answer, move |chat, answered, cx| {
            if chat.named.asked_at != given {
                return;
            }
            let named = read(answered).unwrap_or_default();
            if chat.named.rooms != named {
                chat.named.rooms = named;
                cx.notify();
            }
        })
        .detach();
    }

    fn ask_what_to_offer(&mut self, at: &Address, cx: &mut Context<Self>) {
        let answer = cx.host().ask::<FrameAsk>(asking(ROOMS_OFFERED, at));
        self.named.menu = Menu::Asked;
        self.named._asking = Some(cx.land(answer, |chat, answered, cx| {
            let offered = read(answered).unwrap_or_else(|| chat.named.rooms.clone());
            chat.named.menu = Menu::Offered(offered);
            cx.notify();
        }));
    }

    /// The rooms the menu offers after `#`, in the order the embedder named them.
    pub(crate) fn room_choices(&self) -> Vec<MentionChoice> {
        choices(self.named.offered().unwrap_or_default())
    }

    /// The rooms a `#` sent may name, answered for the menu or not.
    pub(crate) fn named_choices(&self) -> Vec<MentionChoice> {
        choices(self.named.offered().unwrap_or(&self.named.rooms.rooms))
    }
}

fn choices(rooms: &[NamedRoom]) -> Vec<MentionChoice> {
    rooms
        .iter()
        .map(|room| {
            let label: String = (room.name.chars())
                .filter(|c| !matches!(c, '[' | ']' | '\n' | '\r'))
                .collect();
            MentionChoice {
                token: format!("[#{label}]({})", room.link),
                label: room.name.clone(),
                hint: None,
                picture: None,
                offered: room.offered,
                sigil: '#',
                typed: true,
                group: room.group.clone(),
                network: None,
                logo: None,
            }
        })
        .collect()
}
