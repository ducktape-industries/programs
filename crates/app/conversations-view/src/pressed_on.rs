//! What in a message its menu was opened on: a picture it carries or a link in it, which the menu then
//! copies by itself. A right press, a held finger or the Menu key on one opens the menu there.
use std::ops::Range;

use view::prelude::*;
use view::{Div, InteractiveText, Stateful};

use crate::attach::FileKey;
use crate::message::ChatMessage;
use crate::state::Spot;
use crate::{Conversation, Mode, Pane, words};
use conversations_contract::Block;

pub(crate) type Holder = (Pane, u64);

pub(crate) fn holder(pane: Pane, message: &ChatMessage) -> Option<Holder> {
    (!message.pending && !message.deleted && message.seq > 0).then_some((pane, message.seq))
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum PressedOn {
    Picture(FileKey),
    Link(String),
}

impl PressedOn {
    /// None where the words name an account: whoever wrote a mention wrote no link.
    fn leading_to(target: &str) -> Option<Self> {
        let is_a_mention = target.parse::<u64>().is_ok();
        (!is_a_mention).then(|| Self::Link(target.to_owned()))
    }
}

impl Conversation {
    pub(crate) fn menu_picture(&self) -> Option<&FileKey> {
        match &self.menu_on {
            Some(PressedOn::Picture(picture)) => Some(picture),
            _ => None,
        }
    }

    pub(crate) fn menu_link(&self) -> Option<&String> {
        match &self.menu_on {
            Some(PressedOn::Link(link)) => Some(link),
            _ => None,
        }
    }

    fn acts_on(&self, (pane, seq): Holder) -> bool {
        (self.menu.as_ref()).is_some_and(|menu| {
            let is_whole = matches!(menu.mode, Mode::More | Mode::Lifted);
            is_whole && (menu.pane, menu.seq) == (pane, seq)
        })
    }

    /// Opens the menu of the message that holds `on`, or turns the one open over it to `on`.
    pub(crate) fn open_menu_on(
        &mut self,
        on: Option<PressedOn>,
        holder: Holder,
        from: Spot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let (pane, seq) = holder;
        if !self.acts_on(holder) {
            let by_hand = matches!(from, Spot::Window(_));
            match (cx.touch(), by_hand) {
                (true, true) => _ = self.show_menu(pane, seq, Mode::Lifted, from, cx),
                (true, false) => _ = self.show_menu(pane, seq, Mode::More, from, cx),
                (false, _) => {
                    self.open_menu(pane, seq, Mode::More, from, window, cx);
                    self.menu_at_pointer = by_hand && self.acts_on(holder);
                }
            }
        }
        if self.acts_on(holder) {
            self.menu_on = on;
        }
    }

    /// The link the menu copies: the one it was opened on, else the only one the message has beside
    /// the message it quotes.
    pub(crate) fn link_to_copy(&self, pane: Pane, seq: u64) -> Option<String> {
        if let Some(on) = &self.menu_on {
            return match on {
                PressedOn::Link(link) => Some(link.clone()),
                PressedOn::Picture(_) => None,
            };
        }
        let messages = self.messages(pane);
        let message = messages.iter().find(|message| message.seq == seq)?;
        if message.deleted {
            return None;
        }
        let quoted: Vec<String> = (message.blocks.iter())
            .filter_map(|block| match block {
                Block::Quote(spans) => self.quoted("", spans),
                _ => None,
            })
            .map(|(link, _)| link)
            .collect();
        let mut links = self.message_links(message);
        links.retain(|(_, link)| !quoted.contains(link));
        match links.as_slice() {
            [(_, only)] => Some(only.clone()),
            _ => None,
        }
    }

    pub(crate) fn copy_link(&mut self, link: String, cx: &mut Context<Self>) {
        self.close_menu();
        self.copy_text(link, &words::LINK_ADDRESS, cx);
    }
}

pub(crate) fn opens_its_menu(
    shown: Stateful<Div>,
    on: PressedOn,
    holder: Holder,
    touch: bool,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    match touch {
        true => shown.on_aux_click(cx.listener(move |chat, event: &ClickEvent, window, cx| {
            let from = chat.layout.pressed_by(event);
            chat.open_menu_on(Some(on.clone()), holder, from, window, cx)
        })),
        false => shown.on_mouse_down(
            MouseButton::Right,
            cx.listener(move |chat, event: &MouseDownEvent, window, cx| {
                let from = chat.layout.press_at(event.position);
                chat.open_menu_on(Some(on.clone()), holder, from, window, cx)
            }),
        ),
    }
}

/// What a link is drawn as, other than its words: `shown` opens the menu on it.
pub(crate) fn opens_the_menu_of(
    shown: Stateful<Div>,
    link: &str,
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
) -> Stateful<Div> {
    let Some(holder) = holder else {
        return shown;
    };
    let on = PressedOn::Link(link.to_owned());
    opens_its_menu(shown, on, holder, cx.touch(), cx)
}

type Held = Box<dyn Fn(&String, &ClickEvent, &mut Window, &mut App)>;

/// What a press of the second button or a held finger does on words that lead to an address.
pub(crate) fn held_on_a_link(holder: Holder, cx: &mut Context<Conversation>) -> Held {
    let opens = cx.processor(
        move |chat, (target, click): (String, ClickEvent), window, cx| {
            let from = chat.layout.pressed_by(&click);
            chat.open_menu_on(PressedOn::leading_to(&target), holder, from, window, cx)
        },
    );
    Box::new(move |target, click, window, cx| opens((target.clone(), click.clone()), window, cx))
}

pub(crate) fn heard_on_its_links(
    words: InteractiveText,
    links: Vec<Range<usize>>,
    targets: Vec<String>,
    holder: Option<Holder>,
    cx: &mut Context<Conversation>,
) -> InteractiveText {
    let Some(holder) = holder else {
        return words;
    };
    let held = held_on_a_link(holder, cx);
    words.on_aux_click(links, move |at, click, window, cx| {
        held(&targets[at], click, window, cx)
    })
}
