//! The rooms, the chat's first page (Expo `app/(tabs)/chat/index.tsx`, boards 10-12): the title
//! row, every channel its room's rules list for the reader, under the workspace folders filing them,
//! then their direct rooms newest first.
use view::prelude::*;
use view::{Div, Rems, Stateful};

use super::parts::{self, quiet};
use crate::ChannelInfo;
use crate::Chat;
use crate::laid::{Drawn, Row, Rows, slides_as};
use crate::room_list::FolderLine;
use crate::ui::With;
use crate::words;

use view::design::Ladder;

const DOT: Pixels = px(8.);
const ROOMS: &str = "chat-rooms";

/// The page, and the title's room that scrolls away with its rows.
fn titled(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> (design::Page, Option<Stateful<Div>>) {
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
        says!("Search", "검색"),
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
    page.shrinks(ROOMS)
}

pub(super) fn screen(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let (page, room) = titled(chat, cx, theme, ladder);
    let page = page.children(parts::session_unread(chat, theme, ladder));
    if !chat.session.connected && chat.session_heard {
        return page
            .children(room)
            .child(quiet(
                "chat-rooms-offline",
                says!("Not connected to a node.", "노드에 연결되지 않았습니다."),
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
        None => page.child(rooms(chat, cx, theme, ladder)),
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
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    chat.note_list_drawn();
    let laid = chat.laid.drawn(cx).unwrap_or_default();
    let (theme, ladder) = (*theme, *ladder);
    let line = cx.processor(move |chat: &mut Chat, index: usize, _, cx| {
        let line = div().flex().flex_col();
        let line = match laid.line(index) {
            Drawn::Head => line.children(head(chat, &laid, cx, &theme, &ladder)),
            Drawn::Row(_, row) => line.child(list_row(chat, row, cx, &theme, &ladder)),
            Drawn::DirectsHead => line.children(directs_head(chat, &laid, cx, &theme, &ladder)),
            Drawn::Foot => line,
        };
        line.into_any_element()
    });
    let lines = list(ROOMS, chat.laid.lines.clone(), line);
    div()
        .id("chat-rooms-group")
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .role(Role::Group)
        .aria_label(words::ROOMS)
        .child(lines.flex_1().min_h(px(0.)))
}

fn count(rows: usize) -> Option<String> {
    (rows > 0).then(|| rows.to_string())
}

fn head(
    chat: &Chat,
    laid: &Rows,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Vec<AnyElement> {
    let (_, room) = titled(chat, cx, theme, ladder);
    let mut lines: Vec<AnyElement> = (room.into_iter())
        .map(IntoElement::into_any_element)
        .collect();
    let channels = design::section_head("chat-rooms-channels-head", words::CHANNELS, ladder, theme);
    // which rooms are the reader's waits on who reads
    if !chat.session_heard {
        lines.push(channels.into_any_element());
        lines.push(crate::ui::placeholders::phone_rooms(theme, ladder).into_any_element());
        return lines;
    }
    lines.push(inbox_row(cx, theme, ladder));
    let channels = channels
        .children(count(laid.channels))
        .child(browse_channels(cx, theme, ladder));
    lines.push(channels.into_any_element());
    if !chat.laid.is_laid() {
        lines.push(crate::ui::placeholders::phone_rooms(theme, ladder).into_any_element());
        return lines;
    }
    // the empty state says the network holds no channel: keyed on every room, the ones left out
    // of the list too
    let mut every = chat.channels.ready().into_iter().flatten();
    if every.all(|info| chat_contract::is_direct(&info.channel.id)) {
        lines.push(no_rooms(chat, cx, theme, ladder).into_any_element());
    }
    lines
}

fn directs_head(
    chat: &Chat,
    laid: &Rows,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Stateful<Div>> {
    let head =
        || design::section_head("chat-rooms-dms-head", words::DIRECT_MESSAGES, ladder, theme);
    let head = chat.session_heard.then(head)?;
    Some(
        head.motion(chat.laid.directs_head_moves())
            .children(count(laid.directs()))
            .child(new_message(cx, theme, ladder)),
    )
}

// A row of the list, drawn again only when what it shows moved.
fn list_row(
    chat: &Chat,
    row: &Row,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let (theme, ladder) = (*theme, *ladder);
    let shown = |info: &ChannelInfo| {
        let room = &info.channel.id;
        let has_huddle = chat.huddles.live.contains(room);
        (chat.unread_count(info), has_huddle, chat.laid.came(room))
    };
    match row {
        Row::Room { info, depth, .. } => {
            let (info, depth) = (info.clone(), *depth);
            let id = format!("chat-rooms-channel-{}", info.channel.id);
            let deps = (info.clone(), depth, shown(&info));
            cx.memo(id, deps, move |chat, _, cx| {
                channel_row(chat, &info, depth, cx, &theme, &ladder)
            })
        }
        Row::Folder { folder, .. } => {
            let folder = folder.clone();
            let id = format!("chat-rooms-folder-{}", folder.id);
            cx.memo(id, folder.clone(), move |_, _, cx| {
                folder_row(&folder, cx, &theme, &ladder)
            })
        }
        Row::Direct { info, peer } => {
            let (info, with) = (info.clone(), With::of(chat, peer));
            let id = format!("chat-rooms-dm-{}", with.key);
            let deps = (info.clone(), with.clone(), shown(&info));
            cx.memo(id, deps, move |chat, _, cx| {
                dm_row(chat, &info, with.clone(), cx, &theme, &ladder)
            })
        }
    }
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
    let heard = crate::heard::row(chat, info, name.clone());
    row(chat, &id, heard, &channel.id, cx, theme, ladder)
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
        .motion(design::ripples(
            theme.accent,
            slides_as(&format!("folder/{}", folder.id), design::reorders()),
        ))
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
    info: &ChannelInfo,
    with: With,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = format!("chat-rooms-dm-{}", with.key);
    let agent = with.is_agent;
    let unread = chat.unread(info);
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
    let room = &info.channel.id;
    let face = design::face(with.face, ladder.avatar, theme);
    let face = design::face_goes_on(super::face_key(room), face);
    let heard = crate::heard::row(chat, info, with.spoken);
    row(chat, &id, heard, room, cx, theme, ladder)
        .when(agent, |row| row.aria_description(words::AGENT))
        .child(design::lead(face))
        .child(goes_on(room, title(with.name, theme, ladder)))
        .child(tail)
        .into_any_element()
}

fn goes_on(room: &str, name: Div) -> Div {
    design::beside(design::goes_on(super::name_key(room), name))
}

fn row(
    chat: &Chat,
    id: &str,
    name: String,
    room: &str,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let turn = chat.laid.came(room);
    let rests = slides_as(&format!("room/{room}"), design::reorders());
    let room = room.to_owned();
    let open = cx.listener(move |chat, _: &ClickEvent, _window, cx| {
        cx.notify();
        chat.choose(room.clone(), cx)
    });
    design::row(id.to_owned(), ladder, theme)
        .motion(design::appears_in_turn(
            turn,
            design::ripples(theme.accent, rests),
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
        "" => says!("this network", "이 네트워크"),
        network => network,
    };
    let detail = says!(
        format!(
            "Nobody has created a channel on {network}. Open one, or start a direct message below."
        ),
        format!(
            "{network}에 아직 채널이 없습니다. 채널을 만들거나 아래에서 다이렉트 메시지를 보내 보세요."
        )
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
        says!("No rooms yet", "아직 방이 없습니다"),
        detail,
        ladder,
        theme,
    )
    .child(div().mt(design::space::SM).child(create))
}
