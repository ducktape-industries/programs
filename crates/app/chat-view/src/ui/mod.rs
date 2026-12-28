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
        .children((is_waited_for && !fits).then(|| placeholders::room(&theme, ladder)))
        // until the host hands a session, the room list draws its placeholders
        .children((!is_waited_for).then(|| {
            if chat.session.connected || !chat.session_heard {
                return connected(chat, cx, &theme, ladder).into_any_element();
            }
            empty_state(
                "chat-disconnected",
                "wifi-off",
                says!("Not connected", "연결되지 않음"),
                says!(
                    "Choose a network from the sidebar to reconnect.",
                    "다시 연결하려면 사이드바에서 네트워크를 고르세요."
                ),
                ladder,
                &theme,
            )
            .into_any_element()
        }))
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
    let lists_topics = chat.lists_topics(cx);
    let beside = Beside::of(chat, cx);
    let docked = docked(chat, cx);
    let list = chat.layout.topics_pane(0.);
    let main = |main: Stateful<Div>| match docked {
        _ if lists_topics => list.pane(main),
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
    let thread = lists_topics.then(|| {
        let thread = list.rest(side::thread(chat, cx, theme, ladder));
        thread.role(Role::Group).aria_label(words::THREAD)
    });
    let (kept_beside, kept_over) = match beside {
        Some(Beside::Thread) => (None, None),
        _ if lists_topics => (None, None),
        _ => side::thread_kept(chat, cx),
    };
    let panes = panes
        .children(room_kept)
        .children(lists_topics.then(|| topics_divider(docked, cx, theme)))
        .children(thread)
        .children(kept_beside);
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
            (panes, Some(pane.relative().children(told)))
        }
        (Some((beside, pane)), Some(side)) => {
            let escape = cx.listener(move |chat: &mut Chat, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                let is_escape = key.key == "escape" && !key.modifiers.modified();
                if is_escape {
                    chat.shut(beside, window, cx);
                }
            });
            let pane = side
                .pane(pane)
                .on_key_down(escape)
                .consumes_keys(["escape"]);
            let divider = divider(beside, lists_topics, cx, theme);
            (panes.child(divider).child(pane), None)
        }
    };
    let close = cx.listener(move |chat, _: &(), window, cx| {
        if let Some(beside) = beside {
            chat.shut(beside, window, cx);
        }
    });
    let body = div().size_full().child(panes).children(kept_over);
    design::over("chat-side-over", title, body, over, theme).on_dismiss(close)
}

/// The pane beside the room, where the view is wide enough to dock it.
fn docked(chat: &Chat, cx: &App) -> Option<design::SidePane> {
    let side = match Beside::of(chat, cx)? {
        Beside::Details | Beside::Widget => chat.layout.details_pane(chat.lists_topics(cx)),
        Beside::Thread => chat.layout.thread_pane(),
    };
    Some(side).filter(|&side| cx.measure(move |size| side.docks(size.width)))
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

fn topics_divider(
    docked: Option<design::SidePane>,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> view::ResizeHandle {
    design::divider(
        "chat-topics-resize",
        says!("Resize the list of topics", "주제 목록 크기 조절"),
        move |chat: &Chat, size| {
            let beside = docked.map_or(0., |side| side.width(size.width));
            chat.layout.topics_pane(beside).held(size)
        },
        theme,
        cx,
        |chat: &mut Chat, width| chat.layout.topics = width,
    )
}

fn divider(
    beside: Beside,
    lists_topics: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
) -> view::ResizeHandle {
    match beside {
        Beside::Widget => design::divider(
            "chat-widget-resize",
            says!("Resize the widget", "위젯 크기 조절"),
            move |chat: &Chat, size| chat.layout.details_pane(lists_topics).held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.details = width,
        ),
        Beside::Details => design::divider(
            "chat-details-resize",
            says!("Resize channel details", "채널 정보 창 크기 조절"),
            move |chat: &Chat, size| chat.layout.details_pane(lists_topics).held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.details = width,
        ),
        Beside::Thread => design::divider(
            "chat-thread-resize",
            says!("Resize the thread", "스레드 크기 조절"),
            |chat: &Chat, size| chat.layout.thread_pane().held(size),
            theme,
            cx,
            |chat: &mut Chat, width| chat.layout.thread = width,
        ),
    }
}
