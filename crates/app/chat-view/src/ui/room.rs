//! The open room, search results, notices, and composer.

use view::prelude::*;

use conversations::MsgRow;

use super::timeline;
use crate::composer::Target;
use crate::session::Gate;
use crate::ui::{badge, button, empty_state, quiet};
use crate::words;
use crate::{Chat, Hits, Pane, Room};
use view::design::Ladder;
use view::methods::{HostShow, Place};

pub fn render(
    chat: &Chat,
    room: &Room,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let fits = chat.fits_content();
    let pane = div()
        .id("chat-room")
        .flex_1()
        .min_w(px(0.))
        .when(!fits, |pane| pane.h_full())
        .flex()
        .flex_col()
        .bg(theme.background)
        .text_color(theme.foreground);
    if chat.inline_post().is_some() {
        return pane.child(timeline::list(
            chat,
            Pane::Timeline,
            px(0.),
            cx,
            theme,
            ladder,
        ));
    }
    let over_the_timeline = !fits && chat.search.query.is_empty() && chat.write_gate().is_none();
    let beneath = match over_the_timeline {
        true => px(chat.layout.composer),
        false => px(0.),
    };
    let body = match chat.search.query.is_empty() {
        true => timeline::list(chat, Pane::Timeline, beneath, cx, theme, ladder).into_any_element(),
        false => search_results(chat, cx, theme, ladder).into_any_element(),
    };
    let compose = compose(chat, room, cx, theme, ladder);
    let compose = match fits {
        true => in_flow(compose, cx),
        false => compose,
    };
    let is_room = crate::place::is_room(&room.id);
    let place_in_chat_s_pane = !is_room && !chat.framed;
    let pane = pane
        .when(is_room, |pane| {
            pane.child(header(chat, room, cx, theme, ladder))
        })
        .when(place_in_chat_s_pane, |pane| {
            pane.child(place_header(chat, room, cx, theme, ladder))
        })
        .children(super::find::bar(chat, cx, theme, ladder))
        .children(names_unread(chat, theme))
        .children(notice(chat, cx, theme, ladder))
        .children(confirmation(chat, cx, theme, ladder))
        .children(super::widget::pinned(chat, cx, theme, ladder))
        .children(
            super::filters::chips(chat, cx, theme, ladder).filter(|_| chat.search.query.is_empty()),
        );
    match over_the_timeline {
        true => pane.child(
            div()
                .id("chat-room-under-composer")
                .relative()
                .flex_1()
                .min_h(px(0.))
                .flex()
                .flex_col()
                .child(body)
                .child(floating(compose, cx)),
        ),
        false => pane.child(body).child(compose),
    }
}

fn floating(compose: AnyElement, cx: &mut Context<Chat>) -> impl IntoElement {
    let placed = composer_placed(cx);
    sensor("chat-room-composer", compose)
        .absolute()
        .left_0()
        .right(design::size::SCROLLBAR)
        .bottom_0()
        .on_bounds(placed)
}

fn in_flow(compose: AnyElement, cx: &Context<Chat>) -> AnyElement {
    let placed = composer_placed(cx);
    sensor("chat-room-composer", compose)
        .on_bounds(placed)
        .into_any_element()
}

pub(crate) fn composer_placed(
    cx: &Context<Chat>,
) -> impl Fn(&Bounds<Pixels>, &mut Window, &mut App) + 'static + use<> {
    cx.listener(|chat, bounds: &Bounds<Pixels>, _window, cx| {
        let composer = f32::from(bounds.size.height);
        if chat.layout.composer != composer {
            chat.layout.composer = composer;
            cx.notify();
        }
    })
}

fn names_unread(chat: &Chat, theme: &Theme) -> Option<impl IntoElement> {
    let refusal = chat.names.failed()?;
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
    let older_failed = chat
        .room
        .as_ref()
        .and_then(|room| room.older_failed.as_deref());
    let said = match (chat.notice.is_empty(), older_failed) {
        (false, _) => chat.notice.clone(),
        (true, Some(why)) => words::unreadable_room(why),
        (true, None) => return None,
    };
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.notice.clear();
        if let Some(room) = &mut chat.room {
            room.older_failed = None;
        }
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
) -> Option<impl IntoElement> {
    if chat.confirmation.is_empty() {
        return None;
    }
    let dismiss = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.confirmation.clear();
        cx.notify();
    });
    Some(
        div()
            .id("chat-room-confirmation")
            .mx_3()
            .my_2()
            .px_2()
            .h(design::size::CONTROL)
            .border_1()
            .border_color(theme.border)
            .bg(theme.surface)
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(chat.confirmation.clone()))
            .child(design::icon_button(
                "chat-room-confirmation-dismiss",
                "✕",
                words::DISMISS,
                ladder,
                theme,
                dismiss,
            )),
    )
}

fn compose(
    chat: &Chat,
    room: &Room,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if let Some(gate) = chat.write_gate() {
        let failure = chat.key_failure().to_owned();
        return write_gate(gate, &failure, Pane::Timeline, cx, theme, ladder);
    }
    let target = Target::Post {
        channel: room.id.clone(),
        thread: None,
    };
    let editable = chat.session.connected;
    let above = super::join::above(chat, &target, cx, theme, ladder);
    let rules = crate::ui::rules::line(chat, cx, theme, ladder)
        .map(|line| div().flex().child(div().bg(theme.background).child(line)));
    div()
        .id("chat-room-compose")
        .p_3()
        .block_mouse_except_scroll()
        .children(rules)
        .children(above)
        .child(div().shadow_md().child(composer(
            chat,
            target,
            &chat.composer_hint(room),
            editable,
            cx,
        )))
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
    let direct = chat::is_direct(&room.id);
    let peer = chat.dm_peer();
    let mut title = div().flex().items_center().gap(design::space::SM);
    title = title.child(room_back(chat, cx, theme, ladder));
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
        .map(chat::Principal::Account)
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
    let seal_line = crate::sealing::header_line(chat).map(|line| {
        div()
            .id("chat-room-seal")
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(line)
    });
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

fn room_back(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let back = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.back_from_room(cx);
        cx.notify();
    });
    match chat.back_label() {
        Some(to) => design::back_button("chat-room", to, back, ladder, theme),
        None => design::back_arrow("chat-room", back, ladder, theme),
    }
}

fn place_header(
    chat: &Chat,
    room: &Room,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let title = div()
        .flex()
        .items_center()
        .gap(design::space::SM)
        .child(room_back(chat, cx, theme, ladder))
        .child(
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
        Loadable::Idle | Loadable::Loading(_) => {
            vec![quiet("Searching…", theme).into_any_element()]
        }
        Loadable::Failed(refusal) => {
            vec![quiet(design::sentence(refusal), theme).into_any_element()]
        }
        Loadable::Ready(hits) | Loadable::Reloading(hits, _) if hits.rows.is_empty() => vec![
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
    div()
        .id("chat-search-results")
        .flex_1()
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
        ))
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
    let count = design::plural(hits.rows.len() as u64, "result", "results");
    let mut list = vec![
        div()
            .text_size(design::text::SECONDARY)
            .text_color(theme.muted)
            .child(format!("{count} for “{}”", chat.search.query))
            .into_any_element(),
    ];
    list.extend(hits.rows.iter().map(|row| hit(chat, row, cx, theme)));
    if hits.has_more {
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
    let room = match chat::is_direct(&crate::message::room_id(row)) {
        true => names.zip(chat.my_account()).and_then(|(names, me)| {
            let peer = crate::names::direct_peer_of(names, me, &crate::message::room_id(row))?;
            Some(names.member(&peer))
        }),
        false => chat
            .info(&crate::message::room_id(row))
            .map(|info| format!("#{}", info.channel.name)),
    };
    let author = names.map(|names| names.member(&row.author));
    let place = [room, author]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
    let id = crate::message::room_id(row).clone();
    let seq = row.seq;
    let key = format!("chat-search-hit-{id}-{seq}");
    let open = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        cx.notify();
        chat.open_hit(id.clone(), seq, cx)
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

pub fn write_gate(
    gate: Gate,
    failure: &str,
    pane: Pane,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    if gate == Gate::Opening {
        return div().into_any_element();
    }
    let why = words::gate(gate, failure);
    let (refusal_id, unarchive_id, unlock_id) = match pane {
        Pane::Timeline => (
            "chat-room-write-refusal",
            "chat-room-unarchive",
            "chat-room-unlock",
        ),
        Pane::Thread(_) => (
            "chat-thread-write-refusal",
            "chat-thread-unarchive",
            "chat-thread-unlock",
        ),
    };
    let mut notice = div()
        .id(refusal_id)
        .mx_3()
        .my_2()
        .p_3()
        .bg(match gate {
            Gate::Archived => theme.surface,
            Gate::NotMember | Gate::NoAccount | Gate::Locked | Gate::Opening | Gate::Failed => {
                theme.warning_soft
            }
        })
        .text_color(theme.muted)
        .flex()
        .items_center()
        .gap_2()
        .child(div().flex_1().min_w_0().child(why));
    if gate == Gate::Archived {
        let reopen = cx.listener(|chat, _: &ClickEvent, _window, cx| {
            cx.notify();
            chat.set_archived(false, cx);
        });
        notice = notice.child(button(
            unarchive_id,
            words::UNARCHIVE,
            ladder,
            theme,
            reopen,
        ));
    }
    if gate == Gate::Locked {
        let unlock = cx.listener(|_, _: &ClickEvent, _window, cx| {
            cx.host().notify::<HostShow>(Place::Account);
        });
        notice = notice.child(button(unlock_id, words::UNLOCK, ladder, theme, unlock));
    }
    notice.into_any_element()
}

pub fn composer(
    chat: &Chat,
    target: Target,
    hint: &str,
    editable: bool,
    cx: &mut Context<Chat>,
) -> impl IntoElement {
    let key = target.key();
    let draft = chat
        .drafts
        .get(&key)
        .expect("seated by `Chat::seat_drafts` when the place or the drafts moved");
    let choices = draft.typed().map_or_else(Vec::new, |(sigil, typed)| {
        chat.naming_choices(sigil, &typed)
    });
    let (commit, cancel) = match target {
        Target::Post { .. } => (words::SEND, None),
        Target::Edit { .. } => (
            "Save",
            Some(Box::new(cx.listener(|chat, _: &ClickEvent, _, cx| {
                chat.close_menu(cx);
                cx.notify();
            })) as crate::composer::Click),
        ),
    };
    let offers_channel = matches!(
        target,
        Target::Post {
            thread: Some(_),
            ..
        }
    );
    let label = match target {
        Target::Post { thread: None, .. } => words::NEW_MESSAGE,
        Target::Post {
            thread: Some(_), ..
        } => words::REPLY,
        Target::Edit { .. } => words::EDITED_MESSAGE,
    };
    crate::composer::view(
        draft,
        &key,
        label,
        hint,
        commit,
        cancel,
        editable,
        offers_channel,
        &choices,
        &|file| chat.shown_picture(file),
        cx,
        move |chat, event, window, cx| chat.composer(target.clone(), event, window, cx),
    )
}

pub fn selection_bar(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let count = chat.copy_count();
    if count == 0 {
        return div().into_any_element();
    }
    let copy = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.copy_range(cx)
    });
    div()
        .id("chat-selection-bar")
        .flex()
        .items_center()
        .gap_2()
        .p_2()
        .bg(theme.accent_soft)
        .occlude()
        .child(div().flex_1().child(format!(
            "{} selected",
            design::plural(count as u64, "message", "messages")
        )))
        .child(button("chat-selection-copy", "Copy", ladder, theme, copy))
        .into_any_element()
}
