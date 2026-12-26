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
pub(crate) mod rooms_board;
pub(crate) mod rules;
pub mod side;
pub mod sidebar;
pub(crate) mod widget;

pub(crate) use view::design::{badge, button, empty_state};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::words;
use chat_contract::Principal;
use view::design::{Further, Ladder};
use view::faces::Wearer;

/// Whether what holds a listing keeps the room at its rows' sides, or the rows reach the edges.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Sides {
    Kept,
    Reached,
}

/// Show more under a listing of chat's, in line with the rows over it.
pub(crate) fn show_more(
    further: Further<'_>,
    name: (&str, &str),
    sides: Sides,
    ladder: &Ladder,
    theme: &Theme,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Option<Stateful<Div>> {
    let is_offered = !matches!(further, Further::Refused(_));
    let more = design::show_more(further, name, ladder, theme, press)?;
    Some(more.when(is_offered & (sides == Sides::Kept), |more| more.px(px(0.))))
}

/// Who a direct room's row shows it is with.
#[derive(Clone, PartialEq)]
pub(crate) struct With {
    pub key: String,
    pub name: String,
    pub spoken: String,
    pub is_agent: bool,
    pub face: Wearer,
}

impl With {
    pub(crate) fn of(chat: &Chat, peer: &Principal) -> Self {
        let names = chat.names();
        Self {
            key: crate::names::peer_key(peer),
            name: names.member(peer),
            spoken: names.spoken(peer),
            is_agent: crate::names::agent(names, peer),
            face: chat.faces().by(peer),
        }
    }
}

/// The desktop's chat: a window under a pointer (a phone draws
/// [`phone::render`] instead).
pub fn render(chat: &Chat, ladder: &Ladder, cx: &mut Context<Chat>) -> impl IntoElement {
    let theme = *cx.global::<Theme>();
    let fits = chat.fits_content();
    let is_told_here = chat.browse.is_none() && !is_side_over(chat, cx);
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
        .children(crate::policies::sheet(chat, ladder, &theme))
        .children(dialogs::channel_create(chat, cx, &theme, ladder))
        .children(dialogs::dm_pick(chat, cx, &theme, ladder))
        .children(browse::dialog(chat, cx, &theme, ladder))
        .children(
            (is_told_here.then(|| crate::heard::told(chat, "view", cx)))
                .into_iter()
                .flatten(),
        )
        .into_any_element();
    let screen = rooms_board::over(chat, screen, cx, &theme, ladder);
    let screen = room_menu::over(chat, screen, cx, &theme, ladder);
    let screen = crate::settings::over(chat, screen, cx, &theme, ladder);
    let screen = notices::over(chat, screen, cx, &theme, ladder);
    match fits {
        true => div()
            .id("chat-fit")
            .w_full()
            .child(screen)
            .into_any_element(),
        false => screen,
    }
}

fn connected(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let Side {
        details,
        thread,
        pane: side,
    } = side_pane(chat);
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
    let (kept_beside, kept_over) = match thread_drawn {
        true => (None, None),
        false => side::thread_kept(chat, cx),
    };
    let panes = panes.children(room_kept).children(kept_beside);
    let (panes, over) = match (side, docked) {
        (None, _) => (panes, None),
        (Some(_), None) => {
            let pane = beside(chat, details, thread, cx, theme, ladder);
            let told = crate::heard::told(chat, "side", cx);
            (panes, Some(pane.relative().children(told)))
        }
        (Some(_), Some(side)) => {
            let divider = divider(details, thread, cx, theme);
            let pane = beside(chat, details, thread, cx, theme, ladder);
            (panes.child(divider).child(side.pane(pane)), None)
        }
    };
    let close = cx.listener(move |chat, _: &(), _, cx| {
        match (details, thread) {
            (true, _) => chat.toggle_details(cx),
            (false, true) => chat.close_thread_beside(cx),
            (false, false) => chat.toggle_widget_side(cx),
        }
        cx.notify();
    });
    let title = match (details, thread) {
        (true, _) => side::details_title(chat),
        (false, true) => words::THREAD,
        (false, false) => widget::side_title(chat),
    };
    let body = div().size_full().child(panes).children(kept_over);
    design::over("chat-side-over", title, body, over, theme).on_dismiss(close)
}

/// What stands beside the room, and the pane it is laid out by.
struct Side {
    details: bool,
    thread: bool,
    pane: Option<design::SidePane>,
}

fn side_pane(chat: &Chat) -> Side {
    let details = chat.details.is_some() && chat.room.is_some();
    let thread = chat.thread_beside().is_some();
    let pane = match (details, thread, chat.widget_side_shown()) {
        (true, _, _) | (false, false, true) => Some(chat.layout.details_pane()),
        (false, true, _) => Some(chat.layout.thread_pane()),
        (false, false, false) => None,
    };
    Side {
        details,
        thread,
        pane,
    }
}

fn is_side_over(chat: &Chat, cx: &App) -> bool {
    (side_pane(chat).pane).is_some_and(|side| cx.measure(move |size| !side.docks(size.width)))
}

fn beside(
    chat: &Chat,
    details: bool,
    thread: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    match (details, thread) {
        (true, _) => side::details(chat, cx, theme, ladder),
        (false, true) => side::thread(chat, cx, theme, ladder),
        (false, false) => widget::side(chat, cx, theme, ladder),
    }
}

fn divider(
    details: bool,
    thread: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> view::ResizeHandle {
    match (details, thread) {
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
    }
}
