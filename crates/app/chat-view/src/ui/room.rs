//! The open room: its header, notices and filter chips over the conversation conversations-view
//! draws in an embed, the strip under it (rules, joining), and search results while a search stands.

use view::prelude::*;
use view::{Div, Stateful};

use conversations_contract::MsgRow;
use files_sealed::settings::Shared;

use crate::ui::{badge, button, empty_state};
use crate::words;
use crate::{Chat, Hits, Room};
use view::design::Ladder;

pub fn render(
    chat: &Chat,
    room: &Room,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let pane = div()
        .id("chat-room")
        .flex_1()
        .min_w(px(0.))
        .when(!chat.inline, |pane| pane.h_full())
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground);
    if chat.inline {
        return pane.child(frame(chat, "chat-room-frame", &room.id, None, cx));
    }
    let conversation = frame(chat, "chat-room-frame", &room.id, None, cx);
    let body = match chat.search.query.is_empty() {
        true => vec![conversation],
        false => vec![
            search_results(chat, cx, theme, ladder).into_any_element(),
            div().hidden().child(conversation).into_any_element(),
        ],
    };
    let is_room = crate::place::is_room(&room.id);
    let place_in_chat_s_pane = !is_room && !chat.framed;
    pane.when(is_room, |pane| {
        pane.child(header(chat, room, cx, theme, ladder))
    })
    .when(place_in_chat_s_pane, |pane| {
        pane.child(place_header(chat, room, theme, ladder))
    })
    .children(names_unread(chat, theme))
    .children(notice(chat, cx, theme, ladder))
    .children(confirmation(chat, cx, theme, ladder))
    .children(settings_started_again(chat, cx, theme, ladder))
    .children(super::widget::pinned(chat, cx, theme, ladder))
    .children(
        super::filters::chips(chat, cx, theme, ladder).filter(|_| chat.search.query.is_empty()),
    )
    .children(body)
    .children(strip(chat, cx, theme, ladder))
}

pub(crate) fn seal_line(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let line = crate::sealing::header_line(chat)?;
    let room = chat.room_id();
    let seal = chat.seals.rooms.get(&room);
    let restarts = seal.is_some_and(|seal| seal.borrow().restarts());
    let without = restarts.then(|| div().child(words::SEAL_NOBODY));
    let start = restarts.then(|| {
        let press = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
            chat.start_again(room.clone(), true, cx);
        });
        let label = words::SEAL_START_AGAIN;
        design::button("chat-room-start-again", label, ladder, theme, press)
            .busy(seal.is_some_and(|seal| seal.borrow().starting))
    });
    let line = div()
        .id("chat-room-seal")
        .flex()
        .flex_col()
        .items_start()
        .gap(design::space::SM)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .child(line)
        .children(without)
        .children(start);
    Some(line)
}

/// The conversation of room `id` (its thread under `root`), as conversations-view draws it.
pub(crate) fn frame(
    chat: &Chat,
    key: &'static str,
    id: &str,
    root: Option<u64>,
    cx: &mut Context<Chat>,
) -> AnyElement {
    match (chat.frame(key, id, root, cx), chat.inline) {
        (Some(embed), true) => embed.w_full().into_any_element(),
        (Some(embed), false) => embed.flex_1().min_h(px(0.)).w_full().into_any_element(),
        (None, _) => div().id(key).flex_1().into_any_element(),
    }
}

/// What stands under the room's conversation: its rules line, and joining's strip.
pub(crate) fn strip(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let rules = super::rules::line(chat, cx, theme, ladder);
    let joining = super::join::above(chat, cx, theme, ladder);
    let archived = archived(chat, cx, theme, ladder);
    let nothing_under = rules.is_none() && joining.is_none() && archived.is_none();
    if nothing_under {
        return None;
    }
    let strip = div()
        .id("chat-room-strip")
        .flex()
        .flex_col()
        .gap_1()
        .px(design::space::BLOCK)
        .pb(design::space::SM)
        .children(archived)
        .children(rules)
        .children(joining);
    Some(strip.into_any_element())
}

fn names_unread(chat: &Chat, theme: &Theme) -> Option<impl IntoElement> {
    let refusal = chat.roster.failed()?;
    Some(
        div()
            .id("chat-names-unread")
            .mx_3()
            .my_2()
            .p_2()
            .bg(theme.warning_soft)
            .text_color(theme.warning)
            .role(Role::Status)
            .aria_live(view::accesskit::Live::Polite)
            .child(words::unreadable_names(&design::sentence(refusal))),
    )
}

fn notice(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<impl IntoElement> {
    if chat.notice.is_empty() {
        return None;
    }
    let said = chat.notice.clone();
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.notice.clear();
        cx.notify();
    });
    Some(
        div()
            .id("chat-room-notice")
            .mx_3()
            .my_2()
            .p_2()
            .bg(theme.danger_soft)
            .text_color(theme.danger)
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().min_w_0().child(said))
            .child(button(
                "chat-room-notice-dismiss",
                words::DISMISS,
                ladder,
                theme,
                dismiss,
            )),
    )
}

fn confirmation(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if chat.confirmation.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.confirmation.clear();
        cx.notify();
    });
    let dismiss = design::icon_button(
        "chat-room-confirmation-dismiss",
        design::icon("x", ladder.icon),
        words::DISMISS,
        ladder,
        theme,
        dismiss,
    );
    let said = chat.confirmation.clone();
    Some(quiet("chat-room-confirmation", said, dismiss, theme))
}

fn settings_started_again(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    if !chat.shared.started_again() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        Shared::heard_started_again(chat, cx);
    });
    let dismiss = design::icon_button(
        "chat-settings-started-again-dismiss",
        design::icon("x", ladder.icon),
        words::DISMISS,
        ladder,
        theme,
        dismiss,
    );
    let said = words::SETTINGS_STARTED_AGAIN;
    Some(quiet("chat-settings-started-again", said, dismiss, theme))
}

fn quiet(
    id: &'static str,
    said: impl Into<SharedString>,
    dismiss: impl IntoElement,
    theme: &Theme,
) -> AnyElement {
    div()
        .id(id)
        .motion(view::design::appears())
        .mx_3()
        .my_2()
        .px_2()
        .min_h(design::size::CONTROL)
        .border_1()
        .border_color(theme.border)
        .bg(theme.surface)
        .text_size(design::text::SECONDARY)
        .text_color(theme.muted)
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_1().min_w_0().child(said.into()))
        .child(dismiss)
        .into_any_element()
}

fn header(
    chat: &Chat,
    room: &Room,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let info = chat.info(&room.id);
    let name = info.map_or_else(
        || view::design::short_hex(&room.id),
        |info| info.channel.name.clone(),
    );
    let details = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.toggle_details(cx);
        cx.notify();
    });
    let direct = chat_contract::is_direct(&room.id);
    let peer = chat.dm_peer();
    let mut title = div().flex().items_center().gap(design::space::SM);
    let picture = chat.dm_peer_picture(cx);
    if direct {
        let (name, agent) = peer.clone().unwrap_or((name.clone(), false));
        title = title.child(super::sidebar::avatar(
            "chat-room-avatar",
            &name,
            agent,
            picture,
            theme.surface_raised,
            theme,
        ));
    }
    title = title.child(
        div()
            .id("chat-room-title")
            .text_type(ladder.body)
            .font_weight(view::FontWeight::MEDIUM)
            .role(Role::Heading)
            .aria_level(2)
            .child(match (direct, peer) {
                (true, Some((peer, _))) => peer,
                (true, None) => name,
                (false, _) => format!("#{name}"),
            }),
    );
    if info.is_some_and(|info| info.channel.archived) {
        title = title.child(badge(
            "chat-room-archived",
            words::ARCHIVED,
            ladder,
            theme.warning,
            theme.warning_soft,
        ));
    }
    if !direct && info.is_some_and(|info| info.channel.members_only()) {
        title = title.child(badge(
            "chat-room-members-only",
            words::MEMBERS_ONLY,
            ladder,
            theme.muted,
            theme.surface_raised,
        ));
    }
    let unanswered = chat
        .my_account()
        .and_then(|me| crate::names::dm_peer_of(me, &room.id))
        .map(chat_contract::Principal::Account)
        .and_then(|peer| {
            let name = chat.names.ready()?.member(&peer);
            let why = chat.unanswered(&peer)?;
            Some(format!("{name} answers {why}. Messages here get no reply."))
        })
        .map(|line| {
            div()
                .id("chat-room-unanswered")
                .text_size(design::text::SECONDARY)
                .text_color(theme.muted)
                .child(line)
        });
    let seal_line = seal_line(chat, cx, theme, ladder);
    let huddle_line = chat.huddles.room.as_ref().map(|placed| {
        div()
            .id("chat-room-huddle-live")
            .text_size(design::text::SECONDARY)
            .text_color(theme.success)
            .child(words::huddle_live(placed.joined))
    });
    let named = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .child(title)
        .children(
            chat.room_description()
                .and_then(|text| text.lines().next())
                .map(|line| {
                    div()
                        .id("chat-room-description")
                        .min_w_0()
                        .truncate()
                        .text_size(design::text::SECONDARY)
                        .text_color(theme.muted)
                        .child(line.to_owned())
                }),
        )
        .children(unanswered)
        .children(seal_line)
        .children(huddle_line)
        .children(super::widget::line(chat, theme, ladder));
    let buttons = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .children(super::widget::side_button(chat, cx, theme, ladder))
        .children(chat.reading_unjoined().then(|| {
            let join = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.join_room(true, cx)
            });
            button("chat-room-join", words::JOIN, ladder, theme, join).kind(design::Kind::Primary)
        }))
        .children(chat.huddles.runs().then(|| {
            let open = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.open_huddle(None, cx));
            let label = crate::huddles::label(chat.huddles.room.as_ref());
            button("chat-room-huddle", label, ladder, theme, open)
        }))
        .child(button(
            "chat-room-details",
            if direct {
                words::CONVERSATION_DETAILS
            } else {
                words::CHANNEL_DETAILS
            },
            ladder,
            theme,
            details,
        ));
    design::section(theme)
        .id("chat-room-header")
        .child(design::section_bar(named, buttons))
}

fn place_header(chat: &Chat, room: &Room, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let title = div().flex().items_center().gap(design::space::SM).child(
        div()
            .id("chat-room-title")
            .min_w_0()
            .truncate()
            .text_type(ladder.body)
            .font_weight(view::FontWeight::MEDIUM)
            .role(Role::Heading)
            .aria_level(2)
            .child(chat.room_name(&room.id)),
    );
    let named = div().flex_1().min_w_0().flex().flex_col().child(title);
    design::section(theme)
        .id("chat-room-header")
        .child(design::section_bar(named, div()))
}

pub(crate) fn search_results(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let found = match &chat.search.hits {
        Loadable::Idle | Loadable::Loading(_) => vec![searching(theme)],
        Loadable::Reloading(hits, _) if hits.rows.is_empty() => vec![searching(theme)],
        Loadable::Failed(refusal) => {
            let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.search_now(cx)
            });
            let sentence = design::sentence(refusal);
            vec![design::refused("chat-search", sentence, ladder, theme, retry).into_any_element()]
        }
        Loadable::Ready(hits) if hits.rows.is_empty() => vec![
            empty_state(
                "chat-search-empty",
                "search-x",
                "No results",
                "Nothing matched this message search.",
                ladder,
                theme,
            )
            .into_any_element(),
        ],
        Loadable::Ready(hits) | Loadable::Reloading(hits, _) => {
            hit_list(chat, hits, cx, theme, ladder)
        }
    };
    let clear = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.search_clear();
        cx.notify();
    });
    let results = div()
        .id("chat-search-results")
        .size_full()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .children(room_matches(chat, cx, theme))
        .children(found)
        .child(button(
            "chat-search-clear",
            "Clear message search",
            ladder,
            theme,
            clear,
        ));
    searched(chat, results, theme)
}

pub(super) fn searching(theme: &Theme) -> AnyElement {
    design::waiting("chat-search-waiting", words::SEARCHING, theme).into_any_element()
}

// The results as they stand; while a new search reads, a thin bar runs along their top.
pub(super) fn searched(chat: &Chat, results: Stateful<Div>, theme: &Theme) -> Div {
    let held = |hits: &Hits| !hits.rows.is_empty();
    let reading = matches!(&chat.search.hits, Loadable::Reloading(hits, _) if held(hits));
    div()
        .relative()
        .flex_1()
        .min_h(px(0.))
        .child(results)
        .children(reading.then(|| design::top_bar("chat-search-again", words::SEARCHING, theme)))
}

// The rooms whose names hold the search, under how many, a row each that opens it; nothing when no
// room's name does.
fn room_matches(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme) -> Vec<AnyElement> {
    let found = chat.found_rooms();
    if found.is_empty() {
        return Vec::new();
    }
    let count = design::plural(found.len() as u64, "room", "rooms");
    let mut list = vec![
        div()
            .id("chat-search-rooms-head")
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(format!("{count} for “{}”", chat.search.query))
            .into_any_element(),
    ];
    for info in found {
        let room = info.channel.id.clone();
        let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
            cx.notify();
            chat.open_found(room.clone(), cx)
        });
        let name = format!("#{}", info.channel.name);
        let row = div()
            .id(format!("chat-search-room-{}", info.channel.id))
            .p_2()
            .bg(theme.surface)
            .cursor_pointer()
            .hover(|s| s.bg(theme.surface_raised))
            .role(view::Role::Button)
            .aria_label(name.clone())
            .focusable()
            .on_click(open)
            .child(name);
        list.push(row.into_any_element());
    }
    list
}

/// How many hits, a row per hit, and the way to more.
fn hit_list(
    chat: &Chat,
    hits: &Hits,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let said = match &chat.search.hits {
        Loadable::Reloading(..) => words::SEARCHING.to_owned(),
        _ => {
            let count = design::plural(hits.rows.len() as u64, "result", "results");
            format!("{count} for “{}”", chat.search.query)
        }
    };
    let mut list = vec![
        div()
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(said)
            .into_any_element(),
    ];
    list.extend(hits.rows.iter().map(|row| hit(chat, row, cx, theme)));
    if chat.search.has_more() {
        let more = cx.listener(|chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.search_more(cx)
        });
        list.push(
            button("chat-search-more", words::MORE_RESULTS, ladder, theme, more).into_any_element(),
        );
    }
    list
}

fn hit(chat: &Chat, row: &MsgRow, cx: &mut Context<Chat>, theme: &Theme) -> AnyElement {
    let names = chat.names.ready();
    let at = crate::place::of(row);
    let room = match chat_contract::is_direct(&at) {
        true => names.zip(chat.my_account()).and_then(|(names, me)| {
            let peer = crate::names::direct_peer_of(names, me, &at)?;
            Some(names.member(&peer))
        }),
        false => chat.info(&at).map(|info| format!("#{}", info.channel.name)),
    };
    let author = names.map(|names| names.member(&row.author));
    let place = [room, author]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let seq = row.seq;
    let key = format!("chat-search-hit-{at}-{seq}");
    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        cx.notify();
        chat.open_hit(at.clone(), seq, cx)
    });
    div()
        .id(key)
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .bg(theme.surface)
        .cursor_pointer()
        .hover(|s| s.bg(theme.surface_raised))
        .role(view::Role::Button)
        .focusable()
        .on_click(open)
        .child(
            div()
                .text_size(design::text::SECONDARY)
                .child(row.text.clone()),
        )
        .child(
            div()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(place),
        )
        .into_any_element()
}

/// The archived room's line under its conversation, with the way to reopen it.
fn archived(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<AnyElement> {
    let shut = chat.room_info().is_some_and(|info| info.channel.archived);
    if !shut {
        return None;
    }
    let reopen = chat.may_change_room().then(|| {
        let reopen = cx.listener(|chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.set_archived(false, cx);
        });
        button(
            "chat-room-unarchive",
            words::UNARCHIVE,
            ladder,
            theme,
            reopen,
        )
    });
    let line = div()
        .id("chat-room-archived")
        .p_2()
        .bg(theme.surface)
        .text_color(theme.muted)
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(words::gate(crate::session::Gate::Archived, "")),
        )
        .children(reopen);
    Some(line.into_any_element())
}
