//! Native GPUI composition for the conversation. State and program operations stay in the
//! root view; this module only builds the element tree and installs listeners.

pub(crate) mod accessory;
pub(crate) mod answering;
pub(crate) mod at_the_end;
pub(crate) mod attachment;
pub(crate) mod below;
pub(crate) mod bursts;
pub(crate) mod columns;
pub(crate) mod dropped;
pub(crate) mod dust;
pub(crate) mod embedded;
pub(crate) mod emoji_add;
pub(crate) mod find;
pub(crate) mod floating;
pub(crate) mod folded;
pub(crate) mod foot;
pub(crate) mod full;
pub(crate) mod hosted;
pub(crate) mod joined;
pub(crate) mod link_card;
pub mod menu;
pub mod message;
pub(crate) mod phone;
pub(crate) mod picking;
pub(crate) mod pill;
pub(crate) mod placeholders;
pub(crate) mod proof;
pub(crate) mod proposal;
pub(crate) mod remark;
pub(crate) mod reply_mark;
pub(crate) mod reports;
pub mod room;
pub(crate) mod saved;
pub(crate) mod snippet;
pub(crate) mod standstill;
pub(crate) mod story;
pub(crate) mod strip;
pub(crate) mod timeline;
mod unspoken;
pub(crate) mod voice;

pub(crate) use view::design::{badge, button, empty_state, quiet};
use view::prelude::*;

use crate::compose::Replying;
use crate::words;
use crate::{Conversation, Pane};
use view::design::{Further, Ladder};
use view::methods::FrameLayout;

pub(crate) const REST: &str = "chat-keys-rest";

/// What a phone's Back does in the screen drawn beside it.
pub(crate) type Back = Box<dyn Fn(&BackEvent, &mut Window, &mut App)>;

/// What stands under a listing's rows, its first page refused among it.
fn further<T, V>(listed: &view::Paged<T, V>) -> Further<'_> {
    match listed.failed().or(listed.refused()) {
        Some(refusal) => Further::Refused(refusal),
        None => listed.further(),
    }
}

impl Conversation {
    fn with_close(
        &self,
        field: impl IntoElement,
        cx: &mut Context<Self>,
        ladder: &Ladder,
    ) -> AnyElement {
        if !self.closable {
            return field.into_any_element();
        }
        let close = cx.listener(|_, _: &ClickEvent, _, cx| {
            cx.host()
                .notify::<view::methods::FrameTell>(view::methods::FrameAsking {
                    kind: conversations_contract::frame::CLOSE.into(),
                    body: Vec::new(),
                });
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM)
            .child(div().flex_1().min_w_0().child(field))
            .child(design::icon_button(
                "chat-frame-close",
                design::icon("x", ladder.icon_row),
                say!(close),
                ladder,
                cx.global::<Theme>(),
                close,
            ))
            .into_any_element()
    }

    // With nothing to show and its frame not heard yet it takes no room, since a frame is as tall as
    // it may be for a view that fills it.
    pub(crate) fn fits_frame(&self) -> bool {
        let shows_a_page = self.reports.opened | self.saved_page.opened;
        let shows_nothing = self.room.is_none() & !shows_a_page;
        let waits_for_its_frame = self.framing.is_none() & shows_nothing;
        waits_for_its_frame || self.laid_out_as() != FrameLayout::Fill
    }

    fn frame_box<T: Styled>(&self, node: T) -> T {
        match self.fits_frame() {
            true => node.w_full().flex_initial().min_h_0().flex().flex_col(),
            false => node.size_full(),
        }
    }

    // The frame is the view's root, and the root alone hears a phone's Back.
    pub(crate) fn in_its_frame(&self, screen: AnyElement, back: Option<Back>) -> AnyElement {
        let frame = div()
            .id("chat-frame")
            .when_some(back, |frame, back| frame.on_back(back));
        let body = self.frame_box(div().id("chat-frame-body"));
        if !self.fits_frame() {
            let body = body.child(screen);
            return frame.size_full().child(body).into_any_element();
        }
        let frame = frame.w_full().flex().flex_col();
        let (frame, body) = match self.inline {
            true => (frame.overflow_hidden(), body.child(self.flush(screen))),
            false => (frame, body.child(screen)),
        };
        match self.laid_out_as() {
            FrameLayout::Flow => frame.child(body),
            FrameLayout::Fit | FrameLayout::Fill => {
                let body = fitted(body, |size, style| style.max_h(size.height));
                frame.max_h_full().child(body)
            }
        }
        .into_any_element()
    }

    /// The room a row leaves at either side of what it shows.
    fn sides(&self) -> view::Rems {
        let beside_faces = columns::Columns::of(self, Pane::Timeline, &self.layout.ladder).edge;
        full::edge_or(self, Pane::Timeline, beside_faces)
    }

    /// `screen` with its rows' words at its very sides: a card sets what it shows in by itself.
    fn flush(&self, screen: AnyElement) -> impl IntoElement + use<> {
        div()
            .id("chat-flush")
            .mx(-self.sides())
            .flex_initial()
            .min_h_0()
            .flex()
            .flex_col()
            .child(screen)
    }
}

fn bare_escape(event: &KeyDownEvent) -> bool {
    event.keystroke.key == "escape" && !event.keystroke.modifiers.modified()
}

/// The desktop's conversation: a window under a pointer (a phone draws
/// [`phone::render`] instead).
pub fn render(chat: &Conversation, cx: &mut Context<Conversation>) -> impl IntoElement {
    let theme = floating::theme(chat, cx.global::<Theme>());
    let ladder = &chat.layout.ladder;
    let escape = cx.listener(|chat, event: &KeyDownEvent, _window, cx| {
        let let_go = bare_escape(event) && chat.let_go();
        if let_go {
            cx.notify();
        }
    });
    let find = cx.listener(|chat, _: &KeyDownEvent, window, cx| {
        chat.find_open(window);
        cx.notify();
    });
    let press = cx.listener(|chat, event: &MouseDownEvent, _window, cx| {
        let presses_elsewhere = !event.modifiers.shift && !chat.pointer_on_chosen();
        let let_go = presses_elsewhere && chat.let_go();
        if let_go {
            cx.notify();
        }
    });
    let nothing_held = chat.room.is_none();
    let offline = chat.session_heard && !chat.session.connected && nothing_held;
    let draws_the_room = !offline;
    let screen = div()
        .id("chat-root")
        .relative()
        .flex()
        .map(|root| chat.frame_box(root))
        .when(!chat.floats, |root| root.bg(theme.background))
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .role(Role::Group)
        .aria_label(words::CHAT)
        .on_key_down(escape)
        .when(chat.room.is_some(), |screen| {
            screen.capture_shortcut(view::Shortcut::FIND, find)
        })
        .when(chat.holds(), |screen| screen.consumes_keys(["escape"]))
        .on_any_mouse_down(press)
        // until the host hands a session, the panes draw their placeholders
        .child(if draws_the_room {
            connected(chat, cx, &theme, ladder).into_any_element()
        } else {
            let offline = empty_state(
                "chat-disconnected",
                "wifi-off",
                say!(not_connected),
                say!(choose_network_from_sidebar_to),
                ladder,
                &theme,
            );
            chat.with_close(offline, cx, ladder)
        })
        .children(crate::policies::sheet(chat, ladder, &theme))
        .children(emoji_add::sheet(chat, cx, &theme, ladder))
        .children(voice::pieces(chat, cx))
        .children(crate::heard::told_of_the_room(chat, cx))
        .children(trust_view::told(chat.trust_held(), cx))
        .children(rest(chat, cx))
        .into_any_element();
    let screen = with_menu(chat, screen, cx, &theme, ladder);
    let screen = picking::over(chat, screen, cx, &theme, ladder);
    let screen = attachment::over(chat, screen, cx, &theme, ladder);
    crate::trust::over(chat, screen, ladder, &theme, cx)
}

fn rest(chat: &Conversation, cx: &mut Context<Conversation>) -> Option<AnyElement> {
    let keys = cx.listener(|chat, within: &bool, _window, cx| {
        if !within {
            chat.replying = Replying::No;
            cx.notify();
        }
    });
    chat.replying.is_beside().then(|| {
        div()
            .id(REST)
            .absolute()
            .size_0()
            .focusable()
            .tab_stop(false)
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .aria_label(words::OPENING_THE_THREAD)
            .aria_value(words::OPENING_THE_THREAD)
            .on_focus_within(keys)
            .into_any_element()
    })
}

fn with_menu(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.close_menu();
        cx.notify();
    });
    let mode = chat.menu.as_ref().map(|menu| menu.mode);
    let label = match mode {
        Some(crate::Mode::Reactions) => words::ADD_REACTION,
        Some(crate::Mode::Profile) => crate::sentences::author_card,
        Some(crate::Mode::Proof) => proof_view::ENCRYPTED,
        Some(crate::Mode::Delete) => words::DELETE_ASKED,
        _ => crate::sentences::message_menu,
    };
    let overlay = modal_overlay(
        "chat-menu-overlay",
        label,
        screen,
        menu::floating(chat, cx, theme, ladder),
    )
    .fit_base(chat.fits_frame())
    .on_dismiss(dismiss);
    let confirming = mode == Some(crate::Mode::Delete);
    match confirming {
        true => overlay.backdrop(hsla(0., 0., 0., 0.35)).into_any_element(),
        false => overlay.into_any_element(),
    }
}

fn no_room(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let stands_empty = !(chat.is_out_of_sight() | chat.is_reporting());
    let is_at_no_place = chat.knows_its_place & stands_empty;
    let nowhere = chat.nowhere.as_deref().map(design::nothing_opened);
    let says = nowhere.unwrap_or_else(|| words::OPEN_A_CONVERSATION.said().to_owned());
    let said = match is_at_no_place {
        true => empty_state(
            "chat-no-conversation",
            "messages-square",
            words::NO_CONVERSATION,
            says,
            ladder,
            theme,
        )
        .into_any_element(),
        false => div().into_any_element(),
    };
    chat.with_close(said, cx, ladder)
}

fn connected(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let pane = match &chat.room {
        Some(open) => room::render(chat, open, cx, theme, ladder).into_any_element(),
        None => no_room(chat, cx, theme, ladder),
    };
    div()
        .id("chat-panes")
        .relative()
        .flex()
        .map(|panes| chat.frame_box(panes))
        .child(pane)
}
