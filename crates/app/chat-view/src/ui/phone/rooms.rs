//! The rooms, the chat's first page (Expo `app/(tabs)/chat/index.tsx`, boards 10-12): the title
//! row, every channel its room's rules list for the reader, under the workspace folders filing them,
//! then their direct rooms newest first.
use std::collections::HashMap;

use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::parts::{self, quiet};
use crate::ChannelInfo;
use crate::Chat;
use crate::room_list::{DmEntry, FolderLine, Line};
use crate::words;

use view::design::Ladder;

const DOT: Pixels = px(8.);
const ROOMS: &str = "chat-rooms";

type Came = HashMap<String, usize>;

pub(super) fn screen(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let search = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.open_search();
        window.focus("search");
        cx.notify();
    });
    let create = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.begin_create();
        cx.notify();
    });
    let page = design::page(
        "chat-rooms-page",
        words::CHAT,
        design::Nav::root(chat.reader_face()),
        ladder,
        theme,
    )
    .caption(caption(chat))
    .trailing(design::icon_button(
        "chat-rooms-search",
        design::icon("search", ladder.icon),
        "Search",
        ladder,
        theme,
        search,
    ))
    .trailing(design::icon_button(
        "chat-rooms-new-channel",
        design::icon("plus", ladder.icon),
        words::NEW_CHANNEL,
        ladder,
        theme,
        create,
    ))
    .trailing(crate::settings::gear(
        "chat-rooms-settings",
        ladder,
        theme,
        cx,
    ));
    let (page, room) = page.shrinks(ROOMS);
    if !chat.session.connected && chat.session_heard {
        return page
            .children(room)
            .child(quiet(
                "chat-rooms-offline",
                "Not connected to a node.",
                theme,
                ladder,
            ))
            .into_any_element();
    }
    match chat.channels.failed() {
        Some(refusal) => {
            let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.load_channels(cx);
            });
            let refused = design::refused(
                "chat-rooms",
                design::sentence(refusal),
                ladder,
                theme,
                retry,
            );
            let refused = [refused.into_any_element()];
            page.children(room)
                .children(parts::band("chat-rooms-unread", refused, ladder))
        }
        None => page.child(rooms(chat, room, cx, theme, ladder)),
    }
    .into_any_element()
}

fn caption(chat: &Chat) -> String {
    [chat.network().to_owned(), chat.reader_name()]
        .into_iter()
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn rooms(
    chat: &Chat,
    room: Option<Stateful<Div>>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    // which rooms are the reader's waits on who reads
    if !chat.session_heard {
        return div()
            .id(ROOMS)
            .flex_1()
            .min_h(px(0.))
            .flex()
            .flex_col()
            .children(room)
            .child(design::section_head(
                "chat-rooms-channels-head",
                words::CHANNELS,
                ladder,
                theme,
            ))
            .child(crate::ui::placeholders::phone_rooms(theme, ladder));
    }
    let list = chat.room_list();
    let count = |rows: usize| (rows > 0).then(|| rows.to_string());
    let loading = matches!(*chat.channels, Loadable::Idle | Loadable::Loading(_));
    // the empty state says the network holds no channel: keyed on every room, the ones left out
    // of the list too
    let mut every = chat.channels.ready().into_iter().flatten();
    let none = every.all(|info| chat_contract::is_direct(&info.channel.id));
    let empty = (!loading && none).then(|| no_rooms(chat, cx, theme, ladder));
    let lines = chat.lines(&list.channels);
    let came = chat.rooms_came(&lines, &list.dms, cx);
    let mine = rows(chat, lines, &came, cx, theme, ladder);
    let mut dms = Vec::new();
    for dm in &list.dms {
        dms.push(dm_row(chat, dm, &came, cx, theme, ladder));
    }
    div()
        .id(ROOMS)
        .flex_1()
        .min_h(px(0.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .role(Role::Group)
        .aria_label(words::ROOMS)
        .children(room)
        .child(inbox_row(cx, theme, ladder))
        .child(
            design::section_head("chat-rooms-channels-head", words::CHANNELS, ladder, theme)
                .children(count(list.channels.len()))
                .child(browse_channels(cx, theme, ladder)),
        )
        .children(mine)
        .when(loading, |rooms| {
            rooms.child(crate::ui::placeholders::phone_rooms(theme, ladder))
        })
        .children(empty)
        .child(
            design::section_head("chat-rooms-dms-head", words::DIRECT_MESSAGES, ladder, theme)
                .motion(design::slides())
                .children(count(list.dms.len()))
                .child(new_message(cx, theme, ladder)),
        )
        .children(dms)
}

fn rows(
    chat: &Chat,
    lines: Vec<Line<'_>>,
    came: &Came,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    lines
        .into_iter()
        .map(|line| match line {
            Line::Room { info, depth } => channel_row(chat, info, depth, came, cx, theme, ladder),
            Line::Folder(folder) => folder_row(&folder, cx, theme, ladder),
        })
        .collect()
}

fn browse_channels(cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let open = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.begin_browse(cx);
        window.focus(crate::ui::browse::FIELD);
        cx.notify();
    });
    design::icon_button(
        "chat-rooms-browse",
        design::icon("compass", ladder.icon),
        words::BROWSE_CHANNELS,
        ladder,
        theme,
        open,
    )
}

fn new_message(cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let open = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.begin_dm();
        window.focus(crate::ui::dialogs::DM_PICK_FIELD);
        cx.notify();
    });
    design::icon_button(
        "chat-rooms-new-dm",
        design::icon("plus", ladder.icon),
        words::NEW_MESSAGE,
        ladder,
        theme,
        open,
    )
}

fn channel_row(
    chat: &Chat,
    info: &ChannelInfo,
    depth: usize,
    came: &Came,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let channel = &info.channel;
    let id = format!("chat-rooms-channel-{}", channel.id);
    let hash = design::icon("hash", ladder.icon_row);
    let tail = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::SM)
        .when(channel.members_only(), |tail| {
            tail.child(design::badge(
                format!("{id}-members-only"),
                words::MEMBERS_ONLY,
                ladder,
                theme.muted,
                theme.surface_raised,
            ))
        })
        .when(chat.unread(info), |tail| tail.child(dot(&id, theme)));
    let name = channel.name.clone();
    row(
        &id,
        crate::heard::row(chat, info, name.clone(), false),
        channel.id.clone(),
        came,
        cx,
        theme,
        ladder,
    )
    .pl(indent(depth))
    .child(design::lead(hash.text_color(theme.muted)))
    .child(goes_on(&channel.id, title(name, theme, ladder)))
    .child(tail)
    .into_any_element()
}

fn indent(depth: usize) -> Rems {
    design::space::BLOCK + design::space::SM * depth as f32
}

fn folder_row(
    folder: &FolderLine,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = format!("chat-rooms-folder-{}", folder.id);
    let held = folder.id;
    let toggle = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        chat.toggle_folder(held, cx);
        cx.notify();
    });
    let mark = design::fold_mark(folder.open, ladder.icon_row);
    let chevron = design::lead(mark.text_color(theme.muted));
    let tail = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::SM)
        .when(folder.unread > 0, |tail| {
            tail.child(design::badge(
                format!("{id}-count"),
                folder.unread.to_string(),
                ladder,
                theme.foreground,
                theme.accent_soft,
            ))
        });
    let counted = (folder.unread > 0).then(|| words::unread_rooms(folder.unread));
    let line = design::row(id.clone(), ladder, theme)
        .motion(design::ripples(theme.accent, design::reorders()))
        .pl(indent(0));
    let name = title(folder.name.clone(), theme, ladder);
    line.role(Role::Button)
        .aria_label(words::folder(&folder.name))
        .aria_expanded(folder.open)
        .when_some(counted, |line, counted| line.aria_description(counted))
        .focusable()
        .on_click(toggle)
        .child(chevron)
        .child(name)
        .child(tail)
        .into_any_element()
}

fn dm_row(
    chat: &Chat,
    entry: &DmEntry,
    came: &Came,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let peer = &entry.peer;
    let name = chat.names().member(peer);
    let spoken = chat.names().spoken(peer);
    let agent = crate::names::agent(chat.names(), peer);
    let id = format!("chat-rooms-dm-{}", crate::names::peer_key(peer));
    let unread = chat.unread(entry.info);
    let tail = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(design::space::SM)
        .when(agent, |tail| {
            tail.child(design::badge(
                format!("{id}-agent"),
                words::AGENT,
                ladder,
                theme.agent,
                theme.agent_soft,
            ))
        })
        .when(unread, |tail| tail.child(dot(&id, theme)));
    let room = &entry.info.channel.id;
    let face = design::face(chat.faces().by(peer), ladder.avatar, theme);
    let face = design::goes_on(super::face_key(room), face);
    let heard = crate::heard::row(chat, entry.info, spoken, false);
    row(&id, heard, room.clone(), came, cx, theme, ladder)
        .when(agent, |row| row.aria_description(words::AGENT))
        .child(design::lead(face))
        .child(goes_on(room, title(name, theme, ladder)))
        .child(tail)
        .into_any_element()
}

fn goes_on(room: &str, name: Div) -> Div {
    design::beside(design::goes_on(super::name_key(room), name))
}

fn row(
    id: &str,
    name: String,
    room: String,
    came: &Came,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let turn = came.get(&room).copied();
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.choose(room.clone(), cx)
    });
    design::row(id.to_owned(), ladder, theme)
        .motion(design::appears_in_turn(
            turn,
            design::ripples(theme.accent, design::reorders()),
        ))
        .role(Role::Button)
        .aria_label(name)
        .focusable()
        .on_click(open)
}

fn inbox_row(cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let open = cx.listener(|chat, _: &ClickEvent, _window, cx| chat.open_inbox(cx));
    design::row("chat-rooms-inbox".to_owned(), ladder, theme)
        .role(Role::Button)
        .aria_label(words::INBOX)
        .focusable()
        .on_click(open)
        .child(design::lead(
            design::icon("inbox", ladder.icon_row).text_color(theme.muted),
        ))
        .child(title(words::INBOX.to_owned(), theme, ladder))
        .into_any_element()
}

fn title(name: String, theme: &Theme, ladder: &Ladder) -> Div {
    design::one_line(design::beside(div()), ladder)
        .text_type(ladder.body)
        .text_color(theme.foreground)
        .child(name)
}

fn dot(row: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(format!("{row}-unread"))
        .size(DOT)
        .flex_none()
        .rounded_full()
        .bg(theme.accent)
}

fn no_rooms(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> Stateful<Div> {
    let create = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.begin_create();
        cx.notify();
    });
    let network = match chat.network() {
        "" => "this network",
        network => network,
    };
    let detail = format!(
        "Nobody has created a channel on {network}. Open one, or start a direct message below."
    );
    let create = design::button(
        "chat-rooms-empty-new-channel",
        words::NEW_CHANNEL,
        ladder,
        theme,
        create,
    )
    .kind(design::Kind::Outline)
    .small();
    design::empty_state(
        "chat-rooms-empty",
        "message-square",
        "No rooms yet",
        detail,
        ladder,
        theme,
    )
    .child(div().mt(design::space::SM).child(create))
}
