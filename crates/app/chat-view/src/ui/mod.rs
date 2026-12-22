//! Native GPUI composition for Chat. State and program operations stay in the
//! root view; this module only builds the element tree and installs listeners.

pub(crate) mod browse;
pub(crate) mod channel_meta;
pub mod dialogs;
pub(crate) mod filters;
pub(crate) mod join;
pub(crate) mod notices;
pub(crate) mod phone;
pub(crate) mod placeholders;
pub mod room;
pub mod room_menu;
pub(crate) mod rules;
pub mod side;
pub mod sidebar;
pub(crate) mod widget;

pub(crate) use view::design::{badge, button, empty_state};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::words;
use view::design::Ladder;

/// The desktop's chat: a window under a pointer (a phone draws
/// [`phone::render`] instead).
pub fn render(chat: &Chat, cx: &mut Context<Chat>) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    let ladder = &design::POINTER;
    let fits = chat.fits_content();
    let screen = div()
        .id("chat-root")
        .relative()
        .flex()
        .when(fits, |screen| screen.w_full())
        .when(!fits, |screen| screen.size_full())
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_size(design::text::BODY)
        .role(Role::Group)
        .aria_label(words::CHAT)
        // until the host hands a session, the panes draw their placeholders
        .child(if chat.session.connected || !chat.session_heard {
            connected(chat, cx, &theme, ladder).into_any_element()
        } else {
            empty_state(
                "chat-disconnected",
                "wifi-off",
                "Not connected",
                "Choose a network from the sidebar to reconnect.",
                ladder,
                &theme,
            )
            .into_any_element()
        })
        .children(crate::policies::sheet(chat, cx, ladder, &theme))
        .into_any_element();
    let screen = room_menu::over(chat, screen, cx, &theme, ladder);
    let screen = crate::settings::over(chat, screen, cx, &theme, ladder);
    let screen = notices::over(chat, screen, cx, &theme, ladder);
    let screen = with_create(chat, screen, cx, &theme, ladder);
    let screen = with_dm_pick(chat, screen, cx, &theme, ladder);
    let screen = with_browse(chat, screen, cx, &theme, ladder);
    match fits {
        true => div()
            .id("chat-fit")
            .w_full()
            .child(screen)
            .into_any_element(),
        false => screen,
    }
}

fn with_create(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.create = None;
        cx.notify();
    });
    let create = dialogs::channel_create(chat, cx, theme, ladder);
    let overlay = modal_overlay("chat-create-overlay", "Create channel", screen, create)
        .flex()
        .items_center()
        .justify_center()
        .p_6()
        .backdrop(hsla(0., 0., 0., 0.55));
    match chat.create.as_ref().is_some_and(|create| create.busy) {
        true => overlay.into_any_element(),
        false => overlay.on_dismiss(dismiss).into_any_element(),
    }
}

fn with_dm_pick(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.dm_pick = None;
        cx.notify();
    });
    let pick = dialogs::dm_pick(chat, cx, theme, ladder);
    modal_overlay("chat-dm-pick-overlay", words::NEW_MESSAGE, screen, pick)
        .flex()
        .items_center()
        .justify_center()
        .p(dialogs::INSET)
        .backdrop(hsla(0., 0., 0., 0.55))
        .on_dismiss(dismiss)
        .into_any_element()
}

fn with_browse(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let dismiss = cx.listener(|chat, _: &(), _window, cx| {
        chat.browse = None;
        cx.notify();
    });
    let card = browse::dialog(chat, cx, theme, ladder);
    modal_overlay("chat-browse-overlay", words::BROWSE_CHANNELS, screen, card)
        .flex()
        .items_center()
        .justify_center()
        .p(dialogs::INSET)
        .backdrop(hsla(0., 0., 0., 0.55))
        .on_dismiss(dismiss)
        .into_any_element()
}

fn connected(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let details = chat.details.is_some() && chat.room.is_some();
    let thread = chat.thread_beside().is_some();
    let side = match (details, thread, chat.widget_side_shown()) {
        (true, _, _) | (false, false, true) => Some(chat.layout.details_pane()),
        (false, true, _) => Some(chat.layout.thread_pane()),
        (false, false, false) => None,
    };
    let docked = side.filter(|&side| cx.measure(move |size| side.docks(size.width)));
    let main = |main: Stateful<Div>| match docked {
        Some(side) => side.rest(main),
        None => main,
    };
    let main = match (chat.inbox_open, &chat.inbox, &chat.room) {
        (true, Some(inbox), _) => main(
            div()
                .id("chat-inbox")
                .flex_1()
                .min_w(px(0.))
                .h_full()
                .child(inbox.clone()),
        ),
        (_, _, Some(open)) => main(room::render(chat, open, cx, theme, ladder)),
        _ => main(sidebar::render(chat, cx, theme, ladder)),
    };
    let panes = div()
        .id("chat-panes")
        .relative()
        .flex()
        .size_full()
        .child(main);
    let room_drawn = chat.room.is_some() && !(chat.inbox_open && chat.inbox.is_some());
    let room_kept = match room_drawn {
        true => None,
        false => chat.room_out_of_sight("chat-room", cx),
    };
    let thread_drawn = thread && !details;
    let thread_kept = match thread_drawn {
        true => None,
        false => side::thread_kept(chat, cx),
    };
    let panes = panes.children(room_kept).children(thread_kept);
    if side.is_none() {
        return panes;
    }
    let pane = match (details, thread) {
        (true, _) => side::details(chat, cx, theme, ladder),
        (false, true) => side::thread(chat, cx, theme, ladder),
        (false, false) => widget::side(chat, cx, theme, ladder),
    };
    let Some(side) = docked else {
        return panes.child(design::over("chat-side-over", pane, theme));
    };
    let divider = match (details, thread) {
        (false, false) => design::divider(
            "chat-widget-resize",
            "Resize the widget",
            |chat: &Chat, size| chat.layout.details_pane().held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.details = width,
        ),
        (true, _) => design::divider(
            "chat-details-resize",
            "Resize channel details",
            |chat: &Chat, size| chat.layout.details_pane().held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.details = width,
        ),
        (false, true) => design::divider(
            "chat-thread-resize",
            "Resize the thread",
            |chat: &Chat, size| chat.layout.thread_pane().held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.thread = width,
        ),
    };
    panes.child(divider).child(side.pane(pane))
}
