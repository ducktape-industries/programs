//! The rooms under the open room's name (`rooms_board.rs`): the name that drops them, the rooms with
//! new messages beside it in the header, and the board over the conversation.
use std::rc::Rc;

use view::design::Ladder;
use view::motion::Motion;
use view::prelude::*;
use view::{Anchor, AnchoredPositionMode, Div, Stateful};

use super::{With, sidebar};
use crate::rooms_board::{Board, LIST, Shelf, Shelved, Shelves, across};
use crate::{Chat, links, words};

/// What the open room's own name and the buttons across from it leave no room beside.
const HEADER_WITHOUT_ROOMS: f32 = 380.;
/// The same over a room's topics, where those buttons are icons.
const TOPICS_WITHOUT_ROOMS: f32 = 210.;
const ROOM_IN_THE_HEADER: f32 = 130.;
const COLUMN_AT_LEAST: f32 = 190.;
const COLUMN_AT_MOST: Pixels = px(280.);
/// How much of the conversation the board covers at most, however many rooms it holds.
const COVERED_AT_MOST: f32 = 0.5;

/// The open room's name, which drops the board and folds it.
pub(super) fn name(
    chat: &Chat,
    shown: String,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let turn = cx.listener(|chat, _: &ClickEvent, window, cx| chat.turn_rooms_board(window, cx));
    let named = words::drops_your_rooms(&shown);
    design::button("chat-room-name", shown, ladder, theme, turn)
        .named(named)
        .drops(chat.rooms_board.is_open)
}

/// Hears where the header stands, for the board to drop from its foot.
pub(super) fn place(cx: &mut Context<Chat>) -> impl IntoElement + use<> {
    let placed = cx.listener(|chat, header: &Bounds<Pixels>, _, cx| {
        chat.header_placed(*header, cx);
    });
    sensor("chat-room-header-place", div().size_full())
        .absolute()
        .inset_0()
        .on_bounds(placed)
}

/// The other rooms with new messages, as many as the header has room for and how many more there are.
pub(super) fn unread(
    chat: &Chat,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Option<Div> {
    let (board, open) = (chat.laid.board()?, chat.room_id());
    let rooms: Vec<&Shelved> = (board.unread.iter())
        .filter(|room| room.id() != open)
        .collect();
    if rooms.is_empty() {
        return None;
    }
    let (docked, layout) = (super::docked(chat, cx), chat.layout);
    let lists_topics = chat.lists_topics(cx);
    let fit = cx.measure(move |view| {
        let beside = docked.map_or(0., |side| side.width(view.width));
        let left = match lists_topics {
            true => layout.topics_pane(beside).width(view.width) - TOPICS_WITHOUT_ROOMS,
            false => f32::from(view.width) - beside - HEADER_WITHOUT_ROOMS,
        };
        ((left / ROOM_IN_THE_HEADER) as usize).max(1)
    });
    let more = rooms.len().saturating_sub(fit);
    let shown: Vec<_> = (rooms.into_iter().take(fit))
        .map(|room| unread_room(chat, room, cx, theme, ladder))
        .collect();
    let more = (more > 0).then(|| {
        let turn =
            cx.listener(|chat, _: &ClickEvent, window, cx| chat.turn_rooms_board(window, cx));
        header_button("chat-room-unread-more", theme, ladder, turn)
            .flex_none()
            .aria_label(words::more_unread_rooms(more))
            .text_color(theme.muted)
            .child(format!("+{more}"))
    });
    let rooms = div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .flex()
        .items_center()
        .children(shown)
        .children(more);
    Some(rooms)
}

fn unread_room(
    chat: &Chat,
    room: &Shelved,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let id = room.id().to_owned();
    let with = room.peer.as_ref().map(|peer| With::of(chat, peer));
    let (name, spoken, face) = match with {
        Some(with) => (with.name, with.spoken, Some(with.face)),
        None => {
            let name = format!("#{}", room.info.channel.name);
            (name.clone(), name, None)
        }
    };
    let address = links::channel_link(&chat.session.chain_id, &id, None);
    let button = format!("chat-room-unread-{id}");
    let go = cx.listener(move |chat, _: &ClickEvent, _, cx| {
        chat.choose(id.clone(), cx);
        cx.notify();
    });
    let name = design::one_line(div(), ladder)
        .font_weight(theme.strong)
        .child(name);
    header_button(button, theme, ladder, go)
        .motion(design::fades_in())
        .when_some(address, |room, address| room.resource(address))
        .min_w_0()
        .aria_label(crate::heard::row(chat, &room.info, spoken))
        .children(face.map(|face| design::face(face, design::size::AVATAR_SM, theme).flex_none()))
        .child(name)
        .children(chat.unread_count(&room.info).map(|count| {
            div()
                .flex_none()
                .text_size(design::text::CAPTION)
                .text_color(theme.muted)
                .child(count)
        }))
}

fn header_button(
    id: impl Into<ElementId>,
    theme: &Theme,
    ladder: &Ladder,
    press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let hovered = theme.surface;
    div()
        .id(id)
        .min_h(ladder.hit)
        .px(design::space::SM)
        .flex()
        .items_center()
        .gap(design::space::XS)
        .text_type(ladder.label)
        .hover(move |button| button.bg(hovered))
        .role(Role::Button)
        .focusable()
        .on_click(press)
}

pub(super) fn over(
    chat: &Chat,
    screen: AnyElement,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> AnyElement {
    let header = chat.rooms_board.under.filter(|_| chat.rooms_board.is_open);
    let board = header.map(|header| {
        anchored()
            .position(header.bottom_left())
            .position_mode(AnchoredPositionMode::Window)
            .snap_to_window()
            .anchor(Anchor::TopLeft)
            .child(board(chat, header, cx, theme, ladder))
    });
    let fold = cx.listener(|chat, _: &(), _, cx| chat.fold_rooms_board(cx));
    modal_overlay("chat-rooms-board-over", words::YOUR_ROOMS, screen, board)
        .on_dismiss(fold)
        .into_any_element()
}

fn board(
    chat: &Chat,
    header: Bounds<Pixels>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let refusal = chat.channels.refused().or(chat.channels.failed());
    let refused = refusal.map(|refusal| {
        let retry = cx.listener(|chat, _: &ClickEvent, _, cx| chat.read_channels(cx));
        let why = design::sentence(refusal);
        design::refused("chat-rooms-board", why, ladder, theme, retry)
    });
    let laid = chat.laid.board();
    let shown = laid
        .as_ref()
        .and_then(|board| match chat.rooms_board.shows_every_room {
            true => Some(board.every.clone()),
            false => board.first.clone(),
        });
    let wide = match (chat.lists_topics(cx), super::docked(chat, cx)) {
        (false, _) => header.size.width,
        (true, docked) => cx.measure(move |view| {
            let beside = docked.map_or(0., |side| side.width(view.width));
            view.width - px(beside)
        }),
    };
    let comes = shown.is_none() & refused.is_none();
    let comes = comes.then(|| super::placeholders::sidebar_rooms(theme).into_any_element());
    let shelves = shown.unwrap_or_else(|| Rc::new(Shelves(Vec::new())));
    let most = (f32::from(wide) / COLUMN_AT_LEAST) as usize;
    let rooms = columns(chat, shelves, most.max(1), comes, cx, theme, ladder);
    let body = div()
        .id("chat-rooms-board-body")
        .flex_initial()
        .min_h(px(0.))
        .overflow_y_scroll()
        .px(design::space::SM)
        .py(design::space::MD)
        .children(refused)
        .child(rooms);
    let motion = Motion {
        exit: design::shuts().exit,
        ..design::arrives_from(-4.)
    };
    let card = div()
        .id("chat-rooms-board")
        .motion(motion)
        .w(wide)
        .flex()
        .flex_col()
        .border_y_1()
        .border_color(theme.border)
        .bg(theme.sidebar)
        .text_color(theme.sidebar_foreground)
        .shadow_lg()
        .occlude()
        .child(body)
        .child(foot(chat, laid.as_deref(), cx, theme, ladder));
    let top = header.origin.y + header.size.height;
    fitted(card, move |view, card| {
        card.max_h((view.height - top) * COVERED_AT_MOST)
    })
}

/// One Tab stop, as the home's list is: ↑ ↓ walk every room down one column and on into the next, ← →
/// go to the column beside. It stands before any room does, for the keys the board opened with to be
/// on it: `comes` is what stands under the inbox until then.
fn columns(
    chat: &Chat,
    shelves: Rc<Shelves>,
    most: usize,
    mut comes: Option<AnyElement>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> impl IntoElement + use<> {
    let (at, of) = (chat.rooms_board_at(&shelves), shelves.rooms().count());
    let columns = shelves.columns(most);
    let (walked, pressed) = (shelves.clone(), shelves.clone());
    let list = design::composite(LIST, Role::ListBox, words::YOUR_ROOMS)
        .active(at, of)
        .on_move(cx.processor(move |chat, to: usize, _, cx| {
            if let Some(room) = walked.rooms().nth(to) {
                chat.walk_rooms_board(room, cx);
            }
        }))
        .on_press(cx.listener(move |chat, press: &design::Press, _, cx| {
            if let Some(room) = pressed.rooms().nth(press.index) {
                chat.choose(room.id().to_owned(), cx);
                cx.notify();
            }
        }));
    let items = list.items();
    let lead = design::icon("inbox", ladder.icon_row).text_color(theme.sidebar_muted);
    let inbox = sidebar::inbox_row(chat, "chat-rooms-board-inbox", lead, cx, theme, ladder);
    let mut inbox = Some(inbox);
    let mut placed = 0;
    let mut stood = Vec::with_capacity(columns.len());
    for column in &columns {
        let mut parts: Vec<AnyElement> = inbox.take().into_iter().chain(comes.take()).collect();
        for stretch in column {
            let shelf = &shelves.0[stretch.shelf];
            let rooms = shelf.rooms[stretch.rooms.clone()].iter();
            let rows: Vec<_> = (rooms.zip(placed..))
                .map(|(room, index)| {
                    let row = room_row(chat, room, index == at, theme, ladder);
                    items.item(index, row, Role::ListBoxOption)
                })
                .collect();
            placed += rows.len();
            let is_its_start = stretch.rooms.start == 0;
            let part = div()
                .id(format!(
                    "chat-rooms-board-shelf-{}-{}",
                    stretch.shelf, stretch.rooms.start
                ))
                .role(Role::Group)
                .aria_label(shelf.name.said())
                .flex()
                .flex_col()
                .children(is_its_start.then(|| shelf_name(shelf, ladder, theme)))
                .children(rows);
            parts.push(part.into_any_element());
        }
        let column = div()
            .flex_1()
            .min_w_0()
            .max_w(COLUMN_AT_MOST)
            .flex()
            .flex_col()
            .gap(design::space::SM)
            .children(parts);
        stood.push(column);
    }
    let keys = cx.listener(move |chat, event: &KeyDownEvent, window, cx| {
        if window.key_from_inside() {
            return;
        }
        let keystroke = &event.keystroke;
        let by = match (keystroke.key.as_str(), keystroke.modifiers.modified()) {
            ("left", false) => -1,
            ("right", false) => 1,
            _ => return,
        };
        if let Some(room) = shelves.rooms().nth(across(&columns, at, by)) {
            chat.walk_rooms_board(room, cx);
        }
    });
    list.build()
        .on_key_down(keys)
        .flex()
        .items_start()
        .gap(design::space::SM)
        .children(stood)
}

fn shelf_name(shelf: &Shelf, ladder: &Ladder, theme: &Theme) -> Div {
    let name = design::sidebar_caption(shelf.name.said(), ladder, theme);
    div()
        .min_h(ladder.row)
        .px(design::space::SM)
        .flex()
        .items_center()
        .child(name.min_w_0())
}

fn room_row(
    chat: &Chat,
    room: &Shelved,
    is_active: bool,
    theme: &Theme,
    ladder: &Ladder,
) -> Stateful<Div> {
    let (id, info) = (room.id(), &room.info);
    let row_id = format!("chat-rooms-board-room-{id}");
    let mark = format!("{row_id}-unread");
    let with = room.peer.as_ref().map(|peer| With::of(chat, peer));
    let (name, spoken) = match &with {
        Some(with) => (with.name.clone(), with.spoken.clone()),
        None => (info.channel.name.clone(), info.channel.name.clone()),
    };
    let is_agent = with.as_ref().is_some_and(|with| with.is_agent);
    let face = with.map(|with| design::face(with.face, design::size::AVATAR_SM, theme).flex_none());
    let is_locked = room.peer.is_none() & info.channel.members_only();
    let lock =
        is_locked.then(|| design::icon("lock", ladder.icon_row).text_color(theme.sidebar_muted));
    let count = chat.unread_count(info);
    let is_unread = count.is_some();
    let is_open = id == chat.room_id();
    let title = design::sidebar_title(name, is_unread, ladder, theme)
        .when(is_open, |title| title.text_color(theme.sidebar_foreground));
    let huddle = (chat.huddles.live.contains(id))
        .then(|| design::icon("headphones", ladder.icon_row).text_color(theme.success));
    let address = links::channel_link(&chat.session.chain_id, id, None);
    design::sidebar_row(row_id, is_active, ladder, theme)
        .when_some(address, |row, address| row.resource(address))
        .aria_label(crate::heard::row(chat, info, spoken))
        .when(is_agent, |row| row.aria_description(words::AGENT))
        .aria_selected(is_open)
        .children(face)
        .child(title.flex_1())
        .children(lock)
        .children(is_unread.then(|| design::sidebar_mark(mark, count, theme)))
        .children(huddle)
}

fn foot(
    chat: &Chat,
    board: Option<&Board>,
    cx: &mut Context<Chat>,
    theme: &Theme,
    ladder: &Ladder,
) -> Div {
    let browse = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.fold_rooms_board(cx);
        sidebar::start_browse(chat, window, cx);
    });
    let channel = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.fold_rooms_board(cx);
        sidebar::start_channel(chat, window, cx);
    });
    let direct = cx.listener(|chat, _: &ClickEvent, window, cx| {
        chat.fold_rooms_board(cx);
        sidebar::start_direct(chat, window, cx);
    });
    let every = cx.listener(|chat, _: &ClickEvent, window, cx| chat.turn_every_room(window, cx));
    let shows_every_room = chat.rooms_board.shows_every_room;
    let glyph = |glyph: &str| design::icon(glyph, ladder.icon_row).text_color(theme.sidebar_muted);
    let button = |id: &'static str| {
        let hovered = theme.sidebar_raised;
        div()
            .id(id)
            .min_h(ladder.hit)
            .px(design::space::SM)
            .flex()
            .items_center()
            .gap(design::space::SM)
            .text_type(ladder.label)
            .hover(move |button| button.bg(hovered))
            .role(Role::Button)
            .focusable()
    };
    let every = board.and_then(Board::holds_more).map(|rooms| {
        let (said, turns) = match shows_every_room {
            true => (words::FEWER_ROOMS.to_owned(), "chevron-up"),
            false => (words::all_rooms(rooms), "chevron-down"),
        };
        button("chat-rooms-board-every")
            .on_click(every)
            .child(said)
            .child(glyph(turns))
    });
    div()
        .flex_none()
        .flex()
        .flex_wrap()
        .gap(design::space::XS)
        .px(design::space::SM)
        .py(design::space::XS)
        .border_t_1()
        .border_color(theme.sidebar_border)
        .children(every)
        .child(div().flex_1())
        .child(
            button("chat-rooms-board-browse")
                .on_click(browse)
                .child(glyph("compass"))
                .child(words::BROWSE_CHANNELS),
        )
        .when(!chat.reads_only(), |foot| {
            foot.child(
                button("chat-rooms-board-new-channel")
                    .on_click(channel)
                    .child(glyph("plus"))
                    .child(words::NEW_CHANNEL),
            )
            .child(
                button("chat-rooms-board-new-dm")
                    .on_click(direct)
                    .child(glyph("plus"))
                    .child(words::NEW_MESSAGE),
            )
        })
}
