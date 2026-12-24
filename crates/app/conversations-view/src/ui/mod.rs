//! Native GPUI composition for the conversation. State and program operations stay in the
//! root view; this module only builds the element tree and installs listeners.

pub(crate) mod accessory;
pub(crate) mod answering;
pub(crate) mod attachment;
pub(crate) mod below;
pub(crate) mod bursts;
pub(crate) mod dust;
pub(crate) mod embedded;
pub(crate) mod emoji_add;
pub(crate) mod find;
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
pub(crate) mod snippet;
pub(crate) mod story;
pub(crate) mod strip;
pub(crate) mod timeline;
mod unspoken;
pub(crate) mod voice;

pub(crate) use view::design::{badge, button, empty_state, quiet};
use view::prelude::*;

use crate::Conversation;
use crate::words;
use view::design::Ladder;

pub(crate) const INSET: Pixels = px(24.);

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
            .id("chat-close-row")
            .flex()
            .flex_none()
            .items_center()
            .gap(design::space::SM)
            .child(div().flex_1().min_w_0().child(field))
            .child(design::icon_button(
                "chat-frame-close",
                design::icon("x", ladder.icon_row),
                "Close",
                ladder,
                cx.global::<Theme>(),
                close,
            ))
            .into_any_element()
    }

    pub(crate) fn fits_frame(&self) -> bool {
        self.frame_layout == view::methods::FrameLayout::Fit
    }

    fn frame_box<T: Styled>(&self, node: T) -> T {
        match self.fits_frame() {
            true => node.w_full().flex_initial().min_h_0().flex().flex_col(),
            false => node.size_full(),
        }
    }

    pub(crate) fn in_its_frame(&self, screen: AnyElement, touch: bool) -> AnyElement {
        let frame = div().id("chat-frame");
        match (self.fits_frame(), touch) {
            (true, _) => {
                let frame = frame.w_full().flex().flex_col().child(screen);
                fitted(frame, |size, style| style.max_h(size.height)).into_any_element()
            }
            (false, false) => frame.size_full().child(screen).into_any_element(),
            (false, true) => screen,
        }
    }
}

/// The desktop's conversation: a window under a pointer (a phone draws
/// [`phone::render`] instead).
pub fn render(chat: &Conversation, cx: &mut Context<Conversation>) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let escape = cx.listener(|chat, event: &KeyDownEvent, _window, cx| {
        if event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() && chat.holds()
        {
            chat.let_go();
            cx.notify();
        }
    });
    let find = cx.listener(|chat, event: &KeyDownEvent, window, cx| {
        let opens = view::find::asks_to_find(window, &event.keystroke) && chat.room.is_some();
        if opens {
            chat.find_open(window);
            cx.notify();
        }
    });
    let press = cx.listener(|chat, event: &MouseDownEvent, _window, cx| {
        let lets_go = !event.modifiers.shift && chat.holds() && !chat.pointer_on_clicked();
        if lets_go {
            chat.let_go();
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
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .role(Role::Group)
        .aria_label(words::CHAT)
        .on_key_down(escape)
        .capture_key_down(find)
        .when(chat.holds(), |screen| screen.consumes_keys(["escape"]))
        .on_any_mouse_down(press)
        // until the host hands a session, the panes draw their placeholders
        .child(if draws_the_room {
            connected(chat, cx, &theme, ladder).into_any_element()
        } else {
            let offline = empty_state(
                "chat-disconnected",
                "wifi-off",
                "Not connected",
                "Choose a network from the sidebar to reconnect.",
                ladder,
                &theme,
            );
            chat.with_close(offline, cx, ladder)
        })
        .children(crate::policies::sheet(chat, ladder, &theme))
        .children(voice::pieces(chat, cx))
        .into_any_element();
    let screen = with_menu(chat, screen, cx, &theme, ladder);
    let screen = picking::over(chat, screen, cx, &theme, ladder);
    let screen = attachment::over(chat, screen, cx, &theme, ladder);
    let screen = crate::peek::over(chat, screen, cx, &theme, ladder);
    let screen = crate::trust::over(chat, screen, ladder, &theme);
    with_adding(chat, screen, cx, &theme, ladder)
}

fn with_adding(
    chat: &Conversation,
    screen: AnyElement,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.cancel_emoji();
        cx.notify();
    });
    let card = emoji_add::dialog(chat, cx, theme, ladder);
    modal_overlay("chat-emoji-overlay", words::ADD_EMOJI, screen, card)
        .fit_base(chat.fits_frame())
        .flex()
        .items_center()
        .justify_center()
        .p(INSET)
        .backdrop(hsla(0., 0., 0., 0.55))
        .on_dismiss(dismiss)
        .into_any_element()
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
        Some(crate::Mode::Profile) => "Author card",
        Some(crate::Mode::Proof) => words::ENCRYPTED,
        _ => "Message menu",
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

fn connected(
    chat: &Conversation,
    cx: &mut Context<Conversation>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let pane = match &chat.room {
        Some(open) => room::render(chat, open, cx, theme, ladder).into_any_element(),
        None => chat.with_close(
            empty_state(
                "chat-no-conversation",
                "messages-square",
                words::NO_CONVERSATION,
                words::OPEN_A_CONVERSATION,
                ladder,
                theme,
            ),
            cx,
            ladder,
        ),
    };
    div()
        .id("chat-panes")
        .relative()
        .flex()
        .map(|panes| chat.frame_box(panes))
        .child(pane)
}
