//! Chat's home, the body of a window that holds no room: the message search over the
//! channels and direct rooms, or over the search's results.
use std::collections::HashMap;

use view::motion::Motion;
use view::prelude::*;
use view::{Div, Stateful};

use crate::ChannelInfo;
use chat_contract::Principal;

use crate::room_list::{FolderLine, Line, Spot};
use crate::words;
use crate::{ChannelCreate, Chat};
use view::design::Ladder;
use view::faces::Wearer;

pub fn render(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    div()
        .id("chat-sidebar")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .h_full()
        .bg(theme.sidebar)
        .text_color(theme.sidebar_foreground)
        .child(
            div()
                .id("chat-sidebar-search-row")
                .flex()
                .items_center()
                .gap(design::space::XXS)
                .p(design::space::SM)
                .child(search(chat, cx, theme, ladder))
                .child(crate::settings::gear(
                    "chat-sidebar-settings",
                    ladder,
                    theme,
                    cx,
                )),
        )
        .child(match chat.search.query.is_empty() {
            true => rooms(chat, cx, theme, ladder).into_any_element(),
            false => super::room::search_results(chat, cx, theme, ladder).into_any_element(),
        })
}

/// The message search field, and its clear button once it holds a search.
fn search(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let submit = cx.listener(|chat, _: &(), _window, cx| {
        cx.notify();
        chat.search_submit(cx)
    });
    let input = design::field_box(
        Input::new(
            "chat-sidebar-search",
            &chat.search.draft,
            words::SEARCH_MESSAGES,
        ),
        ladder,
        theme,
    )
    .flex_1()
    .placeholder("Search messages…")
    .on_submit(submit);
    let searching = !chat.search.query.is_empty() || !chat.search.draft.is_blank();
    let clear = cx.listener(|chat, _: &ClickEvent, _window, cx| {
        chat.search_clear();
        cx.notify();
    });
    div()
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .flex_1()
        .child(input)
        .when(searching, |el| {
            // the rail's ink at rest, as the field beside it
            el.child(
                design::icon_button(
                    "chat-sidebar-clear-search",
                    design::icon("x", ladder.icon),
                    "Clear search",
                    ladder,
                    theme,
                    clear,
                )
                .text_color(theme.sidebar_foreground),
            )
        })
}

/// A program's own rooms (`forge:…` review threads) are its to show.
fn rooms(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> impl IntoElement {
    let mut list = div()
        .id("chat-sidebar-rooms")
        .flex_1()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(design::space::XXS)
        .p(design::space::SM)
        .child(inbox_row(chat, cx, theme, ladder))
        .child(section_header(
            "chat-sidebar-channels-header",
            words::CHANNELS,
            div()
                .flex()
                .gap(design::space::XXS)
                .child(browse_channels(cx, theme))
                .child(new_channel(chat, cx, theme)),
            theme,
        ));
    // which rooms are the reader's waits on who reads
    if !chat.session_heard {
        return list.child(super::placeholders::sidebar_rooms(theme));
    }
    let no_channels = chat
        .channels
        .ready()
        .is_none_or(|channels| channels.is_empty());
    let unread = matches!(*chat.channels, Loadable::Idle | Loadable::Loading(_));
    let to_come = unread && no_channels;
    if to_come {
        list = list.child(super::placeholders::sidebar_rooms(theme));
    }
    if let Some(refusal) = chat.channels.failed() {
        list = list.child(quiet(
            "chat-sidebar-failed",
            design::sentence(refusal),
            theme,
        ));
    }
    let (theme, ladder) = (*theme, *ladder);
    let drawn = drawn(chat, cx);
    list.child(
        cx.memo("chat-sidebar-rooms-list", drawn, move |chat, _, cx| {
            rooms_list(chat, cx, &theme, &ladder)
        }),
    )
}

// What the room list draws of each row: the list is lowered again only when it moves, so a
// render for anything else costs it nothing however many rooms it holds.
#[derive(PartialEq)]
struct Drawn {
    lines: Vec<DrawnLine>,
    dms: Vec<DrawnDm>,
    at: usize,
}

#[derive(PartialEq)]
struct DrawnRoom {
    id: String,
    name: String,
    members_only: bool,
    unread: bool,
    count: Option<String>,
    waits: bool,
    selected: bool,
    huddle: bool,
    came: Option<usize>,
}

#[derive(PartialEq)]
enum DrawnLine {
    Room {
        room: DrawnRoom,
        depth: usize,
        active: bool,
    },
    Folder {
        id: u64,
        name: String,
        open: bool,
        unread: usize,
        active: bool,
    },
}

#[derive(PartialEq)]
struct DrawnDm {
    room: DrawnRoom,
    peer: Principal,
    name: String,
    agent: bool,
    face: Wearer,
    active: bool,
}

fn drawn_room(
    chat: &Chat,
    info: &ChannelInfo,
    open: Option<&str>,
    came: &HashMap<String, usize>,
) -> DrawnRoom {
    let id = &info.channel.id;
    DrawnRoom {
        id: id.clone(),
        name: info.channel.name.clone(),
        members_only: info.channel.members_only(),
        unread: chat.unread(info),
        count: chat.unread_count(info),
        waits: super::room_menu::waits(chat, id),
        selected: open == Some(id.as_str()),
        huddle: chat.huddles.live.contains(id),
        came: came.get(id).copied(),
    }
}

fn drawn(chat: &Chat, cx: &mut Context<Chat>) -> Drawn {
    let open = chat.room.as_ref().map(|room| room.id.as_str());
    let room_list = chat.room_list();
    let plain = chat.lines(&room_list.channels);
    let came = chat.rooms_came(&plain, &room_list.dms, cx);
    let dms = room_list.dms.iter();
    let dms = dms.map(|dm| Spot::Room(dm.info.channel.id.clone()));
    let spots: Vec<Spot> = plain.iter().map(Line::spot).chain(dms).collect();
    let at = chat.rooms_at(&spots);
    let lines = plain.iter().enumerate().map(|(index, line)| {
        let active = index == at;
        match line {
            Line::Room { info, depth } => DrawnLine::Room {
                room: drawn_room(chat, info, open, &came),
                depth: *depth,
                active,
            },
            Line::Folder(folder) => DrawnLine::Folder {
                id: folder.id,
                name: folder.name.clone(),
                open: folder.open,
                unread: folder.unread,
                active,
            },
        }
    });
    let lines = lines.collect();
    let names = chat.names();
    let mut dms = Vec::new();
    for (index, dm) in room_list.dms.iter().enumerate() {
        let peer = dm.peer.clone();
        let face = chat.faces().by(&peer);
        dms.push(DrawnDm {
            room: drawn_room(chat, dm.info, open, &came),
            name: names.member(&peer),
            agent: crate::names::agent(names, &peer),
            peer,
            face,
            active: plain.len() + index == at,
        });
    }
    Drawn { lines, dms, at }
}

fn rooms_list(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let open = chat.room.as_ref().map(|room| room.id.as_str());
    let room_list = chat.room_list();
    let plain = chat.lines(&room_list.channels);
    let came = chat.rooms_came(&plain, &room_list.dms, cx);
    // one Tab stop under the header: ↑ ↓ walk the channels, their folders
    // and the direct messages, Enter opens the active room or folder, → and
    // ← open and close the active folder
    let dms = room_list.dms.iter();
    let dms = dms.map(|dm| Spot::Room(dm.info.channel.id.clone()));
    let spots: Vec<Spot> = plain.iter().map(Line::spot).chain(dms).collect();
    let at = chat.rooms_at(&spots);
    let picked = spots.clone();
    // the Menu key or Shift+F10 opens the active room's menu, under its row
    let asked = spots.get(at).cloned();
    let keys = cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
        let Some(spot) = &asked else {
            return;
        };
        if let Some(room) = spot.room()
            && design::asks_for_menu(&event.keystroke)
        {
            return chat.open_room_menu(room.to_owned(), None, window, cx);
        }
        let open = match event.keystroke.key.as_str() {
            "right" => true,
            "left" => false,
            _ => return,
        };
        if event.keystroke.modifiers.modified() {
            return;
        }
        match spot {
            Spot::Folder(folder) => chat.fold(*folder, open, cx),
            Spot::Room(_) => return,
        }
        cx.notify();
    });
    let rooms = design::composite("chat-sidebar-rooms-list", Role::ListBox, "Rooms")
        .active(at, spots.len())
        .on_move(cx.processor(move |chat, index: usize, _, cx| {
            chat.rooms_cursor = Some(spots[index].clone());
            cx.notify();
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            cx.notify();
            chat.press_spot(&picked[press.index], cx)
        }));
    let items = rooms.items();
    let mut box_ = rooms
        .build()
        .on_key_down(keys)
        .flex()
        .flex_col()
        .gap(design::space::XXS);
    let gaps = design::sidebar_gaps(plain.iter().map(|line| match line {
        Line::Room { depth, .. } => (*depth, false),
        Line::Folder(_) => (0, true),
    }));
    let mut index = 0;
    for (line, gap) in plain.iter().zip(gaps) {
        let at = At {
            index,
            active: index == at,
            came: line.spot().room().and_then(|room| came.get(room).copied()),
        };
        let row = line_row(chat, line, open, at, &items, gap, cx, theme, ladder);
        box_ = box_.child(row);
        index += 1;
    }
    box_ = box_.child(section_header(
        "chat-sidebar-dm-header",
        words::DIRECT_MESSAGES,
        new_dm(cx, theme),
        theme,
    ));
    let names = chat.names().clone();
    for crate::room_list::DmEntry { info, peer } in room_list.dms {
        let selected = open == Some(info.channel.id.as_str());
        let room = &info.channel.id;
        let at = At {
            index,
            active: index == at,
            came: came.get(room).copied(),
        };
        let read = (
            chat.unread(info),
            chat.unread_count(info),
            super::room_menu::waits(chat, room),
            chat.huddles.live.contains(room),
        );
        let face = chat.faces().by(&peer);
        let key = crate::names::peer_key(&peer);
        let deps = (
            info.clone(),
            peer.clone(),
            selected,
            at,
            read,
            names.clone(),
            face.clone(),
            items.kept(at.index),
        );
        let (info, theme, ladder) = (info.clone(), *theme, *ladder);
        let made = items.clone();
        let row = cx.memo(
            format!("chat-sidebar-dm-{key}"),
            deps,
            move |chat, _, cx| {
                dm_button(
                    chat,
                    &info,
                    (&peer, face),
                    selected,
                    at,
                    &made,
                    cx,
                    &theme,
                    &ladder,
                )
                .into_any_element()
            },
        );
        box_ = box_.child(row);
        index += 1;
    }
    box_
}

/// The New channel button (a plus), or Close (a cross) while the create dialog is open.
fn new_channel(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme) -> impl IntoElement {
    let toggle = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.create = match chat.create.take() {
            Some(_) => None,
            None => {
                window.focus(super::dialogs::CREATE_NAME_FIELD);
                Some(ChannelCreate::default())
            }
        };
        cx.notify();
    });
    let open = chat.create.is_some();
    let name = match open {
        true => words::CLOSE,
        false => words::NEW_CHANNEL,
    };
    let (plus, close) = (header_icon("plus"), header_icon("x"));
    let glyph = design::swapped_icon(plus, close, open, HEADER_ICON);
    header_button("chat-sidebar-new-channel", glyph, name, toggle, theme)
}

fn browse_channels(cx: &mut Context<Chat>, theme: &Theme) -> impl IntoElement {
    let open = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.begin_browse(cx);
        window.focus(super::browse::FIELD);
        cx.notify();
    });
    header_button(
        "chat-sidebar-browse",
        header_icon("compass"),
        words::BROWSE_CHANNELS,
        open,
        theme,
    )
}

fn new_dm(cx: &mut Context<Chat>, theme: &Theme) -> impl IntoElement {
    let open = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.begin_dm();
        window.focus(super::dialogs::DM_PICK_FIELD);
        cx.notify();
    });
    header_button(
        "chat-sidebar-new-dm",
        header_icon("plus"),
        words::NEW_MESSAGE,
        open,
        theme,
    )
}

const HEADER_ICON: view::Rems = design::POINTER.icon_row;

fn header_icon(glyph: &str) -> view::Svg {
    design::icon(glyph, HEADER_ICON)
}

fn header_button(
    id: &'static str,
    glyph: impl IntoElement,
    name: &'static str,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    theme: &Theme,
) -> impl IntoElement {
    div()
        .id(id)
        // the smallest box a pointer presses, each way (the door's AX-017)
        .min_w(px(24.))
        .min_h(px(24.))
        .flex()
        .items_center()
        .justify_center()
        .text_color(theme.sidebar_muted)
        .cursor_pointer()
        .hover(|s| {
            s.bg(theme.sidebar_raised)
                .text_color(theme.sidebar_foreground)
        })
        .role(view::Role::Button)
        .aria_label(name)
        .focusable()
        .on_click(press)
        .child(glyph)
}

fn section_header(
    id: impl Into<ElementId>,
    label: &str,
    control: impl IntoElement,
    theme: &Theme,
) -> impl IntoElement {
    section_title(id, label, theme).child(control)
}

fn section_title(id: impl Into<ElementId>, label: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
        .motion(design::slides())
        .flex()
        .items_center()
        .gap(design::space::XXS)
        .px(design::space::SM)
        .pt(design::space::SM)
        .pb(design::space::XXS)
        .text_size(design::text::BODY)
        .font_weight(theme.strong)
        .text_color(theme.sidebar_foreground)
        .child(div().flex_1().child(label.to_owned()))
}

fn quiet(id: impl Into<ElementId>, text: impl Into<String>, theme: &Theme) -> impl IntoElement {
    div()
        .id(id)
        .px(design::space::XXS)
        .py(design::space::XXS)
        .text_size(design::text::CAPTION)
        .text_color(theme.sidebar_muted)
        .child(text.into())
}

/// Where a row stands in the list the arrows walk, and its place among the rows that just came.
#[derive(Clone, Copy, PartialEq)]
struct At {
    index: usize,
    active: bool,
    came: Option<usize>,
}

impl At {
    fn motion(self, theme: &Theme) -> Motion {
        let rests = design::ripples(theme.accent, design::slides());
        design::appears_in_turn(self.came, rests)
    }
}

// A line of the channel list: a channel's row, or a folder's.
#[allow(clippy::too_many_arguments)]
fn line_row(
    chat: &Chat,
    line: &Line,
    open: Option<&str>,
    at: At,
    items: &design::Items,
    gap: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    match line {
        Line::Room { info, depth } => {
            let selected = open == Some(info.channel.id.as_str());
            channel_row(
                chat, info, *depth, selected, at, items, gap, cx, theme, ladder,
            )
        }
        Line::Folder(folder) => folder_row(folder, at, items, gap, theme, ladder),
    }
}

fn folder_row(
    folder: &FolderLine,
    at: At,
    items: &design::Items,
    gap: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let id = format!("chat-sidebar-folder-{}", folder.id);
    let glyph = design::sidebar_fold(format!("{id}-fold"), folder.open, ladder, theme);
    let row = design::sidebar_folder(id.clone(), at.active, 0, ladder, theme);
    let row = design::sidebar_gap(row, gap)
        .motion(at.motion(theme))
        .cursor_pointer()
        .aria_selected(false)
        .aria_label(words::folder(&folder.name))
        .aria_expanded(folder.open)
        .consumes_click();
    let lit = folder.unread > 0;
    let mut row = row.child(design::sidebar_folder_name(
        folder.name.to_owned(),
        lit,
        ladder,
        theme,
    ));
    if let Some(described) = words::folder_described(folder.unread) {
        row = row.aria_description(described);
    }
    if folder.unread > 0 {
        let count = Some(folder.unread.to_string());
        row = row.child(design::sidebar_mark(format!("{id}-count"), count, theme));
    }
    let row = row.child(glyph);
    items
        .item(at.index, row, Role::ListBoxOption)
        .into_any_element()
}

// A channel's row, `depth` folders in, drawn again only when what it shows moved.
#[allow(clippy::too_many_arguments)]
fn channel_row(
    chat: &Chat,
    info: &ChannelInfo,
    depth: usize,
    selected: bool,
    at: At,
    items: &design::Items,
    gap: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let room = &info.channel.id;
    let read = (
        chat.unread(info),
        chat.unread_count(info),
        super::room_menu::waits(chat, room),
        chat.huddles.live.contains(room),
    );
    let kept = items.kept(at.index);
    let deps = (info.clone(), depth, selected, at, gap, read, kept);
    let (info, theme, ladder) = (info.clone(), *theme, *ladder);
    let items = items.clone();
    let id = format!("chat-sidebar-channel-{}", info.channel.id);
    cx.memo(id, deps, move |chat, _, cx| {
        channel_button(
            chat, &info, depth, selected, at, &items, gap, cx, &theme, &ladder,
        )
    })
    .into_any_element()
}

fn inbox_row(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme, ladder: &Ladder) -> AnyElement {
    let selected = chat.inbox_open;
    let click = cx.listener(|chat, _: &ClickEvent, _, cx| chat.open_inbox(cx));
    design::sidebar_row("chat-sidebar-inbox", selected, ladder, theme)
        .cursor_pointer()
        .role(Role::Button)
        .aria_label(words::INBOX)
        .focusable()
        .on_click(click)
        .consumes_click()
        .child(design::sidebar_lead(
            design::icon("inbox", ladder.icon_row),
            true,
            theme,
        ))
        .child(
            div()
                .flex_1()
                .truncate()
                .text_color(theme.sidebar_foreground)
                .when(selected, |name| name.font_weight(theme.strong))
                .child(words::INBOX),
        )
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn channel_button(
    chat: &Chat,
    info: &ChannelInfo,
    depth: usize,
    selected: bool,
    at: At,
    items: &design::Items,
    gap: bool,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let unread = chat.unread(info) && !selected;
    let strong = unread || selected;
    let shown = info.channel.name.as_str();
    let (name, about) = shown.split_once(" · ").unwrap_or((shown, ""));
    let named = div()
        .flex()
        .flex_col()
        .child(design::sidebar_title(
            name.to_owned(),
            strong,
            ladder,
            theme,
        ))
        .when(!about.is_empty(), |named| {
            named.child(design::sidebar_caption(about.to_owned(), ladder, theme))
        });
    let raised = selected || at.active;
    let row_id = format!("chat-sidebar-channel-{}", info.channel.id);
    let row = design::sidebar_row(row_id, raised, ladder, theme);
    let mut row = design::sidebar_gap(row, gap)
        .motion(at.motion(theme))
        .cursor_pointer()
        .aria_label(crate::heard::row(chat, info, shown.to_owned(), selected))
        .aria_selected(selected)
        .consumes_click()
        .pl(design::sidebar_indent(depth))
        .child(design::sidebar_lead(
            design::icon("hash", ladder.icon_row),
            strong,
            theme,
        ))
        .child(div().flex_1().truncate().child(named));
    if info.channel.members_only() {
        row = row
            .child(design::icon("lock", design::POINTER.icon_row).text_color(theme.sidebar_muted));
    }
    if unread {
        let mark = format!("chat-sidebar-channel-{}-unread", info.channel.id);
        row = row.child(design::sidebar_mark(mark, chat.unread_count(info), theme));
    }
    if chat.huddles.live.contains(&info.channel.id) {
        row = row.child(
            div()
                .id(format!("chat-sidebar-channel-{}-huddle", info.channel.id))
                .flex()
                .child(
                    design::icon("headphones", design::POINTER.icon_row).text_color(theme.success),
                ),
        );
    }
    let row = super::room_menu::row(row, &info.channel.id, chat, cx);
    items
        .item(at.index, row, Role::ListBoxOption)
        .into_any_element()
}

// A direct message's row: the room `info` with `peer`.
#[allow(clippy::too_many_arguments)]
fn dm_button(
    chat: &Chat,
    info: &ChannelInfo,
    (peer, face): (&Principal, Wearer),
    selected: bool,
    at: At,
    items: &design::Items,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement {
    let name = chat.names().member(peer);
    let spoken = chat.names().spoken(peer);
    let agent = crate::names::agent(chat.names(), peer);
    let key = crate::names::peer_key(peer);
    let unread = chat.unread(info) && !selected;
    let room = info.channel.id.clone();
    let raised = selected || at.active;
    let row_id = format!("chat-sidebar-dm-{key}");
    let mut row = design::sidebar_row(row_id, raised, ladder, theme)
        .motion(at.motion(theme))
        .cursor_pointer()
        .aria_label(crate::heard::row(chat, info, spoken, selected))
        .when(agent, |row| row.aria_description(words::AGENT))
        .aria_selected(selected)
        .child(
            design::face(face, design::size::AVATAR_LG, theme)
                .id(format!("chat-sidebar-dm-{key}-avatar")),
        )
        .child(design::sidebar_title(name, unread || selected, ladder, theme).flex_1());
    if agent {
        row = row.child(super::badge(
            format!("chat-sidebar-dm-{key}-agent"),
            words::AGENT,
            ladder,
            theme.agent,
            theme.agent_soft,
        ));
    }
    if unread {
        let mark = format!("chat-sidebar-dm-{key}-unread");
        row = row.child(design::sidebar_mark(mark, chat.unread_count(info), theme));
    }
    let row = super::room_menu::row(row, &room, chat, cx);
    items.item(at.index, row, Role::ListBoxOption)
}
