//! An embedder's accessory drawn in its slot of a message row: its pieces but links, its hint on
//! hover, and one press for the whole of it where the embedder gave it an action.
use conversations_contract::frame::{Piece, Slot};
use view::design::Ladder;
use view::prelude::*;
use view::{Div, Stateful};

use crate::message::ChatMessage;
use crate::{Control, Conversation, Pane};

pub(crate) fn key(message: &ChatMessage, slot: Slot) -> String {
    let slot = match slot {
        Slot::Byline => "byline",
        Slot::Gutter => "gutter",
        Slot::Under => "under",
    };
    format!("chat-message-{}-accessory-{slot}", message.id)
}

pub(crate) fn pressable(chat: &Conversation, message: &ChatMessage, slot: Slot) -> bool {
    let held = chat.accessory_in(&message.id, slot);
    held.is_some_and(|held| held.accessory.action.is_some())
}

pub(crate) fn control(message: &ChatMessage, slot: Slot) -> Control {
    Control::Accessory {
        message: message.id.clone(),
        slot,
    }
}

pub(crate) fn drawn(
    chat: &Conversation,
    message: &ChatMessage,
    slot: Slot,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let held = chat.accessory_in(&message.id, slot)?;
    let key = key(message, slot);
    let shown = (held.accessory.pieces.iter()).filter(|piece| !matches!(piece, Piece::Link { .. }));
    let pieces: Vec<AnyElement> = shown
        .enumerate()
        .map(|(index, piece)| {
            crate::ui::hosted::piece(chat, &format!("{key}-{index}"), piece, theme, ladder)
        })
        .collect();
    let accessory = div()
        .id(key)
        .flex()
        .flex_wrap()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.secondary)
        .text_color(theme.muted)
        .role(view::Role::Label)
        .children(pieces);
    let hint = held.accessory.hint.clone();
    if hint.is_empty() {
        return Some(accessory);
    }
    Some(hinted(accessory, hint, theme))
}

pub(crate) fn hinted(element: Stateful<Div>, hint: String, theme: &Theme) -> Stateful<Div> {
    let said: SharedString = hint.clone().into();
    let tip = *theme;
    element.aria_label(hint).tooltip(move |_, cx| {
        cx.new(|_| Hint {
            said: said.clone(),
            theme: tip,
        })
        .into()
    })
}

pub(crate) fn pressed(
    chat: &Conversation,
    message: &ChatMessage,
    slot: Slot,
    pane: Pane,
    cx: &mut Context<Conversation>,
    (theme, ladder): (&Theme, &Ladder),
) -> Option<AnyElement> {
    let drawn = drawn(chat, message, slot, theme, ladder)?;
    if !pressable(chat, message, slot) {
        return Some(drawn.into_any_element());
    }
    let control = control(message, slot);
    let press = crate::ui::message::acts(pane, message.seq, control, cx);
    let button = drawn
        .role(view::Role::Button)
        .focusable()
        .on_click(press)
        .consumes_click();
    let button = design::focus_shown(design::pressed(button, ladder), theme, |style| style);
    Some(button.into_any_element())
}

struct Hint {
    said: SharedString,
    theme: Theme,
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("chat-accessory-hint")
            .px(design::space::SM)
            .py(design::space::XXS)
            .border_1()
            .border_color(self.theme.border_strong)
            .bg(self.theme.background)
            .text_color(self.theme.foreground)
            .text_type(design::text::SECONDARY)
            .child(self.said.clone())
    }
}
