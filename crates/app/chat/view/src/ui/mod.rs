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
pub(crate) mod seal;
pub(crate) mod sealing;
pub mod side;
pub mod sidebar;
pub(crate) mod widget;

pub(crate) use view::design::{badge, button, empty_state};
use view::prelude::*;
use view::{Div, Stateful};

use crate::Chat;
use crate::ui::side::Beside;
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
    let is_side_over = Beside::of(chat, cx).is_some() && docked(chat, cx).is_none();
    let is_told_here = chat.browse.is_none() && !is_side_over;
    let draws_a_room = chat.room.is_some() && !chat.inbox_open;
    let is_waited_for = draws_a_room && chat.choices_are_out();
    let mut sheets = [
        crate::policies::sheet(chat, ladder, &theme),
        dialogs::channel_create(chat, cx, &theme, ladder),
        dialogs::dm_pick(chat, cx, &theme, ladder),
        browse::dialog(chat, cx, &theme, ladder),
    ]
    .into_iter()
    .flatten();
    let screen = div()
        .id("chat-root")
        .relative()
        .flex()
        .when(fits, |screen| screen.w_full())
        .when(!fits, |screen| screen.size_full())
        .bg(theme.background)
        .text_color(theme.foreground)
        .text_type(design::text::BODY)
        .role(Role::Group)
        .aria_label(words::CHAT)
        .children((is_waited_for && !fits).then(|| placeholders::room(&theme, ladder)))
        // until the host hands a session, the room list draws its placeholders
        .children((!is_waited_for).then(|| {
            if chat.session.connected || !chat.session_heard {
                return connected(chat, cx, &theme, ladder, &mut sheets).into_any_element();
            }
            empty_state(
                "chat-disconnected",
                "wifi-off",
                say!(not_connected),
                say!(choose_network_from_sidebar_to),
                ladder,
                &theme,
            )
            .into_any_element()
        }))
        .children(sheets)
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

fn inbox(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let close = cx.listener(|chat, _: &ClickEvent, _, cx| {
        chat.close_inbox();
        cx.notify();
    });
    let nav = design::Nav::back(1, close);
    div()
        .id("chat-inbox")
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .child(crate::inbox::screen(chat, nav, theme, ladder))
}

fn connected(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
    sheets: &mut impl Iterator<Item = AnyElement>,
) -> impl IntoElement {
    let beside = Beside::of(chat, cx);
    let docked = docked(chat, cx);
    let room = chat.room.as_ref().map(|room| room.id.clone());
    let turn = chat.beside.row(room, beside, cx);
    let main = |main: Stateful<Div>| match docked {
        Some(side) => side.rest(main),
        None => main,
    };
    let main = match (chat.inbox_open, &chat.room) {
        (true, _) => main(inbox(chat, cx, theme, ladder)),
        (false, Some(open)) => main(room::render(chat, open, cx, theme, ladder, docked)),
        (false, None) => main(sidebar::render(chat, cx, theme, ladder)),
    };
    let panes = div()
        .id("chat-panes")
        .relative()
        .flex()
        .size_full()
        .overflow_hidden()
        .child(main);
    let room_drawn = chat.room.is_some() && !chat.inbox_open;
    let room_kept = match room_drawn {
        true => None,
        false => chat.room_out_of_sight("chat-room", cx),
    };
    let (mut shut, mut kept_over) = (Vec::new(), None);
    let others = Beside::EVERY.into_iter();
    for other in others.filter(|other| beside != Some(*other)) {
        match (other.docked(chat, cx), other) {
            (Some(side), _) => {
                let goes = other.goes(beside, turn.as_ref());
                shut.push(side::shut(chat, other, side, goes, cx, theme, ladder));
            }
            (None, Beside::Thread) => kept_over = side::thread_kept_over(chat, cx),
            (None, Beside::Details | Beside::Widget) => {}
        }
    }
    let panes = panes.children(room_kept).children(shut);
    let title = match beside {
        Some(Beside::Details) => side::details_title(chat),
        Some(Beside::Thread) => words::THREAD.said(),
        Some(Beside::Widget) | None => widget::side_title(chat),
    };
    let pane = beside.map(|beside| {
        let pane = drawn(chat, beside, cx, theme, ladder);
        let named = pane.role(Role::Group).aria_label(title.to_owned());
        (beside, named)
    });
    let (panes, over) = match (pane, docked) {
        (None, _) => (panes, None),
        (Some((_, pane)), None) => {
            let told = crate::heard::told(chat, "side", cx);
            let pane = pane.size_full().relative().children(told);
            let modal = div().child(pane).children(sheets.by_ref());
            (panes, Some(modal))
        }
        (Some((beside, pane)), Some(side)) => {
            let escape = cx.listener(move |chat: &mut Chat, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                let is_escape = key.key == "escape" && !key.modifiers.modified();
                if is_escape {
                    chat.shut(beside, window, cx);
                }
            });
            let pane = pane
                .size_full()
                .on_key_down(escape)
                .consumes_keys(["escape"]);
            let goes = beside.goes(Some(beside), turn.as_ref());
            let pane = side::open(beside, side, goes, pane, theme);
            let divider = divider(chat, beside, cx, theme);
            (panes.child(divider).child(pane), None)
        }
    };
    let close = cx.listener(move |chat, _: &(), window, cx| {
        if let Some(beside) = beside {
            chat.shut(beside, window, cx);
        }
    });
    let body = div()
        .size_full()
        .child(panes)
        .children(kept_over)
        .children(sheets);
    design::over("chat-side-over", title, body, over, theme).on_dismiss(close)
}

/// The pane beside the room, where the view is wide enough to dock it.
fn docked(chat: &Chat, cx: &App) -> Option<design::SidePane> {
    Beside::of(chat, cx)?.docked(chat, cx)
}

/// Use the width the pane actually gets, not the enclosing viewport once two panes dock.
fn heading_ladder(
    cx: &App,
    ladder: &Ladder,
    available: impl Fn(Pixels) -> Pixels + 'static,
) -> Ladder {
    let compact = design::rem(design::width::COMPACT_BELOW).to_pixels(cx.rem_size());
    Ladder {
        narrow: cx.measure(move |size| available(size.width) < compact),
        ..*ladder
    }
}

fn drawn(
    chat: &Chat,
    beside: Beside,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    match beside {
        Beside::Details => side::details(chat, cx, theme, ladder),
        Beside::Thread => side::thread(chat, cx, theme, ladder),
        Beside::Widget => widget::side(chat, cx, theme, ladder),
    }
}

fn divider(
    chat: &Chat,
    beside: Beside,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> view::ResizeHandle {
    let is_wide = chat.draws_full_width(cx);
    match beside {
        Beside::Widget => design::divider(
            "chat-widget-resize",
            say!(resize_widget),
            |chat: &Chat, size| chat.layout.details_pane().held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.details = width,
        ),
        Beside::Details => design::divider(
            "chat-details-resize",
            say!(resize_channel_details),
            |chat: &Chat, size| chat.layout.details_pane().held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.details = width,
        ),
        Beside::Thread => design::divider(
            "chat-thread-resize",
            say!(resize_thread),
            move |chat: &Chat, size| chat.layout.thread_pane(is_wide).held(size),
            theme,
            cx,
            move |chat: &mut Chat, width| chat.layout.thread_dragged(is_wide, width),
        ),
    }
}
