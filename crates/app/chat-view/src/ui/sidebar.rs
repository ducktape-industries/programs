//! Chat's home, the body of a window that holds no room: the message search over the
//! channels and direct rooms, or over the search's results.
use view::motion::Motion;
use view::prelude::*;
use view::{Div, Stateful};

use super::With;
use crate::laid::{Drawn, Row, slides_as};
use crate::room_list::FolderLine;
use crate::words;
use crate::{ChannelCreate, ChannelInfo, Chat};
use view::design::Ladder;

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
        .children(super::room::session_unread(chat, theme))
        .children(super::room::notice(chat, cx, theme, ladder))
        .children(link_copied(chat, cx, theme))
        .child(match chat.search.query.is_empty() {
            true => rooms(chat, cx, theme, ladder).into_any_element(),
            false => super::room::search_results(chat, cx, theme, ladder).into_any_element(),
        })
}

/// What a room's menu answers with once it copied the room's link: the menu is closed by then. A
/// refusal is the view's notice.
fn link_copied(chat: &Chat, cx: &App, theme: &Theme) -> Option<Div> {
    let answered = chat.answers.of(&words::LINK_COPIED, cx)?;
    let line = div()
        .id("chat-sidebar-link-copied")
        .px(design::space::MD)
        .py(design::space::SM)
        .bg(theme.sidebar)
        .text_size(design::text::SECONDARY)
        .child(words::LINK_COPIED);
    design::done_line(words::LINK_COPIED, answered, line, theme)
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
    .placeholder(say!(search_messages_ellipsis))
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
                    say!(clear_search),
                    ladder,
                    theme,
                    clear,
                )
                .text_color(theme.sidebar_foreground),
            )
        })
}

/// A program's own rooms (`forge:…` review threads) are its to show. One Tab stop: ↑ ↓ walk the
/// channels, their folders and the direct messages, Enter opens the active room or folder, → and ←
/// open and close the active folder, the Menu key or Shift+F10 opens the active room's menu.
fn rooms(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    chat.note_list_drawn();
    let laid = chat.laid.drawn(cx).unwrap_or_default();
    let at = chat.rooms_at(&laid);
    let of = laid.rows.len();
    let (walked, pressed, keyed) = (laid.clone(), laid.clone(), laid.clone());
    let keys = cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
        if window.key_from_inside() {
            return;
        }
        let Some(active) = keyed.rows.get(at) else {
            return;
        };
        let asked = active
            .room()
            .filter(|_| design::asks_for_menu(&event.keystroke));
        if let Some(room) = asked {
            return chat.open_room_menu(room.to_owned(), None, window, cx);
        }
        let open = match event.keystroke.key.as_str() {
            "right" => true,
            "left" => false,
            _ => return,
        };
        let folder = active
            .folder()
            .filter(|_| !event.keystroke.modifiers.modified());
        if let Some(folder) = folder {
            chat.fold(folder, open, cx);
            cx.notify();
        }
    });
    let rooms = design::composite("chat-sidebar-rooms-list", Role::ListBox, say!(rooms))
        .active(at, of)
        .on_move(cx.processor(move |chat, row: usize, _, cx| {
            chat.walk_to(&walked, row);
            cx.notify();
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            if let Some(row) = pressed.rows.get(press.index) {
                chat.press_spot(&row.spot(), cx);
                cx.notify();
            }
        }));
    let look = Look {
        items: rooms.items(),
        theme: *theme,
        ladder: *ladder,
    };
    let line = cx.processor(move |chat: &mut Chat, index: usize, _, cx| {
        let line = div().flex().flex_col().px(design::space::SM);
        let line = match laid.line(index) {
            Drawn::Head => line
                .pt(design::space::SM)
                .gap(design::space::XXS)
                .children(rooms_head(chat, cx, &look)),
            Drawn::Row(row, held) => {
                let at = At {
                    index: row,
                    active: row == at,
                    came: held.room().and_then(|room| chat.laid.came(room)),
                };
                line.pt(design::space::XXS)
                    .child(list_row(chat, held, at, cx, &look))
            }
            Drawn::DirectsHead => line
                .pt(design::space::XXS)
                .children(directs_head(chat, cx, &look)),
            Drawn::Foot => line.h(design::space::SM),
        };
        line.into_any_element()
    });
    let lines = list("chat-sidebar-rooms", chat.laid.lines.clone(), line);
    rooms
        .build()
        .on_key_down(keys)
        .flex_1()
        .min_h(px(0.))
        .flex()
        .flex_col()
        .child(lines.flex_1().min_h(px(0.)))
}

/// What each row of the list is made with.
#[derive(Clone)]
struct Look {
    items: design::Items,
    theme: Theme,
    ladder: Ladder,
}

fn rooms_head(chat: &Chat, cx: &mut Context<Chat>, look: &Look) -> Vec<AnyElement> {
    let (theme, ladder) = (&look.theme, &look.ladder);
    let made = div()
        .flex()
        .gap(design::space::XXS)
        .child(browse_channels(cx, theme))
        .children((!chat.reads_only()).then(|| new_channel(chat, cx, theme)));
    let head = section_title("chat-sidebar-channels-header", &words::CHANNELS, theme).child(made);
    let lead = design::sidebar_lead(design::icon("inbox", ladder.icon_row), true, theme);
    let inbox = inbox_row(chat, "chat-sidebar-inbox", lead, cx, theme, ladder);
    let mut lines = vec![inbox, head.into_any_element()];
    match chat.channels.failed() {
        Some(refusal) => {
            let retry = cx.listener(|chat, _: &ClickEvent, _window, cx| {
                cx.notify();
                chat.load_channels(cx);
            });
            let why = design::sentence(refusal);
            let refused = design::refused("chat-rooms", why, ladder, theme, retry);
            lines.push(refused.into_any_element());
        }
        None if chat.laid.is_laid() => {}
        None => lines.push(super::placeholders::sidebar_rooms(theme).into_any_element()),
    }
    lines
}

// which rooms are the reader's waits on who reads
fn directs_head(chat: &Chat, cx: &mut Context<Chat>, look: &Look) -> Option<Stateful<Div>> {
    let theme = &look.theme;
    let head = || section_title("chat-sidebar-dm-header", &words::DIRECT_MESSAGES, theme);
    let head = (chat.session_heard & !chat.reads_only()).then(head)?;
    let moves = chat.laid.directs_head_moves();
    Some(head.motion(moves).child(new_dm(cx, theme)))
}

pub(super) fn start_browse(chat: &mut Chat, window: &mut Window, cx: &mut Context<Chat>) {
    chat.begin_browse(cx);
    window.focus(super::browse::FIELD);
}

pub(super) fn start_channel(chat: &mut Chat, window: &mut Window, cx: &mut Context<Chat>) {
    chat.create = Some(ChannelCreate::default());
    window.focus(super::dialogs::CREATE_NAME_FIELD);
    cx.notify();
}

pub(super) fn start_direct(chat: &mut Chat, window: &mut Window, cx: &mut Context<Chat>) {
    chat.begin_dm();
    window.focus(super::dialogs::DM_PICK_FIELD);
    cx.notify();
}

/// The New channel button (a plus), or Close (a cross) while the create dialog is open.
fn new_channel(chat: &Chat, cx: &mut Context<Chat>, theme: &Theme) -> impl IntoElement {
    let toggle = cx.listener(
        |chat, _: &ClickEvent, window, cx| match chat.create.take() {
            Some(_) => cx.notify(),
            None => start_channel(chat, window, cx),
        },
    );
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
    let open = cx.listener(|chat, _: &ClickEvent, window, cx| start_browse(chat, window, cx));
    header_button(
        "chat-sidebar-browse",
        header_icon("compass"),
        words::BROWSE_CHANNELS,
        open,
        theme,
    )
}

fn new_dm(cx: &mut Context<Chat>, theme: &Theme) -> impl IntoElement {
    let open = cx.listener(|chat, _: &ClickEvent, window, cx| start_direct(chat, window, cx));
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
    name: Words,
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

fn section_title(id: impl Into<ElementId>, label: &str, theme: &Theme) -> Stateful<Div> {
    div()
        .id(id)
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

/// Where a row stands in the list the arrows walk, and its place among the rows that just came.
#[derive(Clone, Copy, PartialEq)]
struct At {
    index: usize,
    active: bool,
    came: Option<usize>,
}

impl At {
    fn motion(self, row: &str, theme: &Theme) -> Motion {
        let rests = design::ripples(theme.accent, slides_as(row, design::slides()));
        design::appears_in_turn(self.came, rests)
    }
}

/// What a room's row shows beside its name.
#[derive(Clone, PartialEq)]
struct Shown {
    unread: Option<String>,
    has_its_menu_open: bool,
    waits: bool,
    has_huddle: bool,
}

fn shown(chat: &Chat, info: &ChannelInfo) -> Shown {
    let room = &info.channel.id;
    Shown {
        unread: chat.unread_count(info),
        has_its_menu_open: super::room_menu::is_open(chat, room),
        waits: super::room_menu::waits(chat, room),
        has_huddle: chat.huddles.live.contains(room),
    }
}

// A row of the list, drawn again only when what it shows moved.
fn list_row(
    chat: &Chat,
    row: &Row,
    at: At,
    cx: &mut Context<Chat>,
    look: &Look,
) -> impl IntoElement + use<> {
    let (look, kept) = (look.clone(), look.items.kept(at.index));
    match row {
        Row::Room { info, depth, gap } => {
            let (info, depth, gap) = (info.clone(), *depth, *gap);
            let id = format!("chat-sidebar-channel-{}", info.channel.id);
            let deps = (info.clone(), depth, gap, at, kept, shown(chat, &info));
            cx.memo(id, deps, move |chat, _, cx| {
                channel_button(chat, &info, (depth, gap), at, cx, &look)
            })
        }
        Row::Folder { folder, gap } => {
            let (folder, gap) = (folder.clone(), *gap);
            let id = format!("chat-sidebar-folder-{}", folder.id);
            let deps = (folder.clone(), gap, at, kept);
            cx.memo(id, deps, move |_, _, _| folder_row(&folder, gap, at, &look))
        }
        Row::Direct { info, peer } => {
            let (info, with) = (info.clone(), With::of(chat, peer));
            let id = format!("chat-sidebar-dm-{}", with.key);
            let deps = (info.clone(), with.clone(), at, kept, shown(chat, &info));
            cx.memo(id, deps, move |chat, _, cx| {
                dm_button(chat, &info, with.clone(), at, cx, &look)
            })
        }
    }
}

fn folder_row(folder: &FolderLine, gap: bool, at: At, look: &Look) -> AnyElement {
    let (theme, ladder) = (&look.theme, &look.ladder);
    let id = format!("chat-sidebar-folder-{}", folder.id);
    let glyph = design::sidebar_fold(format!("{id}-fold"), folder.open, ladder, theme);
    let row = design::sidebar_folder(id.clone(), at.active, 0, ladder, theme);
    let row = design::sidebar_gap(row, gap)
        .motion(at.motion(&format!("folder/{}", folder.id), theme))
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
    look.items
        .item(at.index, row, Role::ListBoxOption)
        .into_any_element()
}

pub(super) fn inbox_row(
    chat: &Chat,
    id: &'static str,
    lead: impl IntoElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let selected = chat.inbox_open;
    let click = cx.listener(|chat, _: &ClickEvent, _, cx| chat.open_inbox(cx));
    design::sidebar_row(id, selected, ladder, theme)
        .role(Role::Button)
        .aria_label(words::INBOX)
        .focusable()
        .on_click(click)
        .consumes_click()
        .child(lead)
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

fn channel_button(
    chat: &Chat,
    info: &ChannelInfo,
    (depth, gap): (usize, bool),
    at: At,
    cx: &mut Context<Chat>,
    look: &Look,
) -> AnyElement {
    let (theme, ladder) = (&look.theme, &look.ladder);
    let unread = chat.unread(info);
    let shown = info.channel.name.as_str();
    let (name, about) = shown.split_once(" · ").unwrap_or((shown, ""));
    let named = div()
        .flex()
        .flex_col()
        .child(design::sidebar_title(
            name.to_owned(),
            unread,
            ladder,
            theme,
        ))
        .when(!about.is_empty(), |named| {
            named.child(design::sidebar_caption(about.to_owned(), ladder, theme))
        });
    let row_id = format!("chat-sidebar-channel-{}", info.channel.id);
    let row = design::sidebar_row(row_id, at.active, ladder, theme);
    let mut row = design::sidebar_gap(row, gap)
        .motion(at.motion(&format!("room/{}", info.channel.id), theme))
        .aria_label(crate::heard::row(chat, info, shown.to_owned()))
        .aria_selected(false)
        .consumes_click()
        .pl(design::sidebar_indent(depth))
        .child(design::sidebar_lead(
            design::icon("hash", ladder.icon_row),
            unread,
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
    look.items
        .item(at.index, row, Role::ListBoxOption)
        .into_any_element()
}

// A direct message's row: the room `info` with whom it is.
fn dm_button(
    chat: &Chat,
    info: &ChannelInfo,
    with: With,
    at: At,
    cx: &mut Context<Chat>,
    look: &Look,
) -> AnyElement {
    let (theme, ladder) = (&look.theme, &look.ladder);
    let key = &with.key;
    let unread = chat.unread(info);
    let room = &info.channel.id;
    let row_id = format!("chat-sidebar-dm-{key}");
    let mut row = design::sidebar_row(row_id, at.active, ladder, theme)
        .motion(at.motion(&format!("room/{room}"), theme))
        .aria_label(crate::heard::row(chat, info, with.spoken))
        .when(with.is_agent, |row| row.aria_description(words::AGENT))
        .aria_selected(false)
        .child(
            design::face(with.face, design::size::AVATAR_LG, theme)
                .id(format!("chat-sidebar-dm-{key}-avatar")),
        )
        .child(design::sidebar_title(with.name, unread, ladder, theme).flex_1());
    if with.is_agent {
        row = row.child(super::badge(
            format!("chat-sidebar-dm-{key}-agent"),
            words::AGENT,
            ladder,
            theme.highlight,
            theme.highlight_soft,
        ));
    }
    if unread {
        let mark = format!("chat-sidebar-dm-{key}-unread");
        row = row.child(design::sidebar_mark(mark, chat.unread_count(info), theme));
    }
    let row = super::room_menu::row(row, room, chat, cx);
    look.items
        .item(at.index, row, Role::ListBoxOption)
        .into_any_element()
}
