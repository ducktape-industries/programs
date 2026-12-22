//! Canvas: the .grida canvases in files, newest created first; Grida's editor as a web page, whose
//! room sockets this view serves as Grida's room server, each room's document kept whole as one
//! file in files; and a viewer of the same rooms.
mod document;
mod protocol;
mod room;
mod viewer;

use std::collections::BTreeMap;

use files_contract::{BlobId, Change, Content, EntryInfo, PageRequest};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::prelude::*;
use view::{Div, Stateful, Web};

use crate::document::{Document, Frame};
use crate::protocol::Outbound;
use crate::room::{Command, Found, Input, Kept, Room, Unread, Unshown, Written};
use crate::viewer::{Asked, Told, VIEWS};

pub use canvas_files::{EXTENSION, FOLDER, room_at};

pub const ROOMS: &str = "wss://live.grida.co/room/";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    Editor,
    Viewer,
}

#[derive(Clone, Debug)]
struct Peer {
    piece: Piece,
    socket: u32,
    room: String,
}

#[derive(Default)]
enum Shelf {
    #[default]
    Unread,
    Listed {
        canvases: Vec<EntryInfo>,
        next: Option<Vec<u8>>,
        pages: usize,
    },
    Refused(String),
}

type Read = Result<(Vec<EntryInfo>, Option<Vec<u8>>), Error>;

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    room: String,
    #[serde(skip)]
    visits: view::Visits,
    #[serde(skip)]
    frame: Option<String>,
    #[serde(skip)]
    viewing: bool,
    #[serde(skip)]
    in_place: bool,
    #[serde(skip)]
    shelf: Shelf,
    #[serde(skip)]
    asking: Option<Task<()>>,
    #[serde(skip)]
    page: WebHandle,
    #[serde(skip)]
    viewer: WebHandle,
    #[serde(skip)]
    look: Theme,
    #[serde(skip)]
    rooms: BTreeMap<String, Room>,
    #[serde(skip)]
    peers: BTreeMap<u32, Peer>,
    #[serde(skip)]
    last_peer: u32,
    #[serde(skip)]
    reads: BTreeMap<String, Task<()>>,
    #[serde(skip)]
    writes: BTreeMap<String, Task<()>>,
}

impl View for Canvas {
    const NAME: &'static str = "Canvas";
    const ICON: &'static str = "icons/pen-tool.svg";
    const ORDER: Option<u32> = Some(7);
    const DESCRIPTION: &'static str =
        "A shared Grida canvas, each room's document kept as a file in files.";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Web,
        Capability::Program,
        Capability::Op,
        Capability::Blob,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);
    const OPENS: &'static [&'static str] = &[EXTENSION];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => {
                view.visits.routed();
                view.routed(&route, cx)
            }
            Err(refusal) => cx.log_refused("the canvases opened here", &refusal),
        })
        .detach();
        view::Visits::follow(
            cx,
            |view| &mut view.visits,
            |view, place, cx| view.return_to(&place, cx),
        );
        cx.follow_framing(|view, framing, cx| match framing {
            Ok(framing) => view.placed(framing, cx),
            Err(refusal) => cx.log_refused("the frame it is drawn in", &refusal),
        })
        .detach();
        let stat = files_contract::ask::Stat {
            path: String::new(),
            at: None,
        };
        let shelf = files_contract::ask::FindByExtension {
            extension: EXTENSION.into(),
            page: files_contract::PageRequest::every(),
        };
        cx.follow_reads::<files_contract::Contract>(&[&stat, &shelf], |view, change, cx| {
            match change {
                Ok(_) => view.files_changed(cx),
                Err(refusal) => cx.log_refused("the files' changes", &refusal),
            }
        })
        .detach();
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) if session.connected => view.every_room(|| Input::Again, cx),
            Ok(_) => {}
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.every_room(
                || Input::Head {
                    height: head.height,
                },
                cx,
            ),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
        if self.room.is_empty() {
            self.refresh(cx);
        }
    }
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.room.is_empty() {
            return self.shelf(window, cx);
        }
        self.look(cx.global::<Theme>());
        let viewer = web(
            format!("grida-viewer-{}", self.room),
            viewer::page(&self.room, &file_of(&self.room), window.touch(), &self.look),
        )
        .track(&self.viewer)
        .serves(
            [VIEWS],
            cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| {
                view.socket(Piece::Viewer, socket, cx)
            }),
        )
        .size_full();
        if self.in_place {
            return self.in_place(viewer, cx);
        }
        let viewing = self.viewing || window.touch();
        if viewing {
            return self.viewing(viewer, window, cx).into_any_element();
        }
        let editor = web(
            format!("grida-{}", self.room),
            format!("https://grida.co/canvas?room={}", self.room),
        )
        .track(&self.page)
        .serves(
            [ROOMS],
            cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| {
                view.socket(Piece::Editor, socket, cx)
            }),
        )
        .size_full();
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(editor))
            .children(self.kept(window, cx))
            .into_any_element()
    }
}

fn said(kept: Kept) -> String {
    match kept {
        Kept::Unsaved(why) => format!("Your changes aren't saved. {why}"),
        Kept::Unread(why) => format!("This canvas couldn't be read. {why}"),
    }
}

pub fn room_of(url: &str) -> Option<String> {
    url.strip_prefix(ROOMS).and_then(room_named)
}

pub fn viewed_room_of(url: &str) -> Option<String> {
    url.strip_prefix(VIEWS).and_then(room_named)
}

pub fn file_and_frame(route: &str) -> (&str, Option<String>) {
    let file_end = format!(".{EXTENSION}/");
    match route.find(&file_end) {
        Some(at) => {
            let (path, part) = route.split_at(at + file_end.len() - 1);
            let frame = part.trim_start_matches('/');
            (
                path,
                Some(frame.to_owned()).filter(|frame| !frame.is_empty()),
            )
        }
        None => (route, None),
    }
}

fn room_named(tail: &str) -> Option<String> {
    let room = tail.split(['?', '#']).next()?.trim_end_matches('/');
    let named = !room.is_empty();
    let plain = (room.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    let elsewhere = room.strip_prefix('_').map(|hex| unhex(hex).is_some());
    let names_a_file = named && plain && elsewhere.unwrap_or(true);
    names_a_file.then(|| room.to_owned())
}

pub fn path_of(room: &str) -> String {
    match room.strip_prefix('_').and_then(unhex) {
        Some(path) => path,
        None => format!("{FOLDER}{room}.{EXTENSION}"),
    }
}

fn file_of(room: &str) -> String {
    let path = path_of(room);
    path.rsplit('/').next().unwrap_or_default().to_owned()
}

fn unhex(hex: &str) -> Option<String> {
    let lower = hex
        .bytes()
        .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'));
    if !lower || !hex.len().is_multiple_of(2) {
        return None;
    }
    let pairs = (0..hex.len()).step_by(2);
    let bytes: Option<Vec<u8>> = pairs
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).ok())
        .collect();
    let path = String::from_utf8(bytes?).ok()?;
    (room_at(&path)? == format!("_{hex}")).then_some(path)
}

fn canvas_row(
    entry: &EntryInfo,
    ladder: &design::Ladder,
    theme: &Theme,
    cx: &mut Context<Canvas>,
) -> Stateful<Div> {
    let (folder, name) = entry.path.rsplit_once('/').unwrap_or_default();
    let folder = match folder {
        "" => "/",
        folder => folder,
    };
    let weight = match &entry.node {
        files_contract::Node::File { size, .. } => Some(design::byte_size(*size)),
        _ => None,
    };
    let path = entry.path.clone();
    let press = cx.listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| view.routed(&path, cx));
    let hovered = theme.surface;
    let glyph = design::icon("pen-tool", ladder.icon_row).text_color(theme.muted);
    let words = design::row_words(design::row_title(name.to_owned(), ladder, theme))
        .child(design::row_caption(folder.to_owned(), ladder, theme));
    design::row(canvas_id(&entry.path), ladder, theme)
        .min_h(ladder.row_tall)
        .cursor_pointer()
        .hover(move |style| style.bg(hovered))
        .role(Role::Button)
        .focusable()
        .on_click(press)
        .child(design::lead(glyph))
        .child(words)
        .children(weight.map(|weight| design::row_caption(weight, ladder, theme).flex_none()))
        .child(design::chevron(ladder, theme))
}

fn canvas_id(path: &str) -> ElementId {
    ElementId::Name(format!("canvas/at:{path}").into())
}

impl Canvas {
    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        let (path, frame) = file_and_frame(route.trim());
        match room_at(path) {
            Some(room) => {
                let elsewhere = room != self.room || !self.viewing;
                if elsewhere {
                    self.forget_pieces(cx);
                }
                self.room = room;
                self.frame = frame;
                self.viewing = true;
                self.focus(cx);
                cx.notify();
            }
            None => cx.host().log(format!("{route} is no canvas file")),
        }
        self.name_place(cx);
    }

    fn shelve(&mut self, cx: &mut Context<Self>) {
        self.forget_pieces(cx);
        self.room.clear();
        self.frame = None;
        self.viewing = false;
        self.refresh(cx);
        self.visits.replaces();
        self.name_place(cx);
        cx.notify();
    }

    fn return_to(&mut self, place: &[u8], cx: &mut Context<Self>) {
        self.visits.returned();
        match std::str::from_utf8(place) {
            Ok(route) if !route.is_empty() => self.routed(route, cx),
            _ => self.shelve(cx),
        }
    }

    fn name_place(&mut self, cx: &mut Context<Self>) {
        let place = match (self.room.is_empty(), &self.frame) {
            (true, _) => String::new(),
            (false, Some(frame)) => format!("{}/{frame}", path_of(&self.room)),
            (false, None) => path_of(&self.room),
        };
        let depth = usize::from(!self.room.is_empty());
        self.visits.settle(depth, place.into_bytes(), cx);
    }

    fn files_changed(&mut self, cx: &mut Context<Self>) {
        self.every_room(|| Input::FilesChanged, cx);
        if self.room.is_empty() {
            self.refresh(cx);
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let pages = match &self.shelf {
            Shelf::Listed { pages, .. } => *pages,
            _ => 1,
        };
        let host = cx.host();
        let task = cx.land(
            read_pages(host, None, pages),
            move |view: &mut Canvas, read, cx| view.read_in(pages, false, read, cx),
        );
        self.asking = Some(task);
    }

    fn more(&mut self, cx: &mut Context<Self>) {
        let Shelf::Listed {
            next: Some(after),
            pages,
            ..
        } = &self.shelf
        else {
            return;
        };
        let (after, pages) = (after.clone(), pages + 1);
        let host = cx.host();
        let task = cx.land(
            read_pages(host, Some(after), 1),
            move |view: &mut Canvas, read, cx| view.read_in(pages, true, read, cx),
        );
        self.asking = Some(task);
    }

    fn read_in(&mut self, pages: usize, appended: bool, read: Read, cx: &mut Context<Self>) {
        self.shelf = match (read, std::mem::take(&mut self.shelf)) {
            (Err(refusal), _) => Shelf::Refused(design::sentence(&refusal)),
            (Ok((read, next)), Shelf::Listed { mut canvases, .. }) if appended => {
                canvases.extend(read);
                Shelf::Listed {
                    canvases,
                    next,
                    pages,
                }
            }
            (Ok((canvases, next)), _) => Shelf::Listed {
                canvases,
                next,
                pages,
            },
        };
        cx.notify();
    }

    fn shelf(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let head = div()
            .flex_none()
            .px(design::space::BLOCK)
            .py(design::space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(design::heading("canvas/heading", "Canvases", 1, &theme));
        let body = match &self.shelf {
            Shelf::Unread => {
                design::waiting("canvas-reading", "Reading the canvases in files", &theme)
                    .px(design::space::BLOCK)
                    .py(design::space::MD)
                    .into_any_element()
            }
            Shelf::Refused(sentence) => {
                let retry =
                    cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.refresh(cx));
                design::refused("canvas/canvases", sentence.clone(), &ladder, &theme, retry)
                    .into_any_element()
            }
            Shelf::Listed { canvases, .. } if canvases.is_empty() => design::empty_state(
                "canvas/none",
                "pen-tool",
                "No canvases yet",
                format!("A .{EXTENSION} file made in files shows here, newest first."),
                &ladder,
                &theme,
            )
            .into_any_element(),
            Shelf::Listed { canvases, next, .. } => {
                let rows: Vec<Stateful<Div>> = (canvases.iter())
                    .map(|entry| canvas_row(entry, &ladder, &theme, cx))
                    .collect();
                let more = next.is_some().then(|| {
                    let press =
                        cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.more(cx));
                    let button =
                        design::button("canvas/more", "More canvases", &ladder, &theme, press);
                    div()
                        .px(design::space::BLOCK)
                        .py(design::space::MD)
                        .child(button.small())
                });
                div()
                    .flex()
                    .flex_col()
                    .children(rows)
                    .children(more)
                    .into_any_element()
            }
        };
        let rows = div()
            .id("canvas/rows")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(body);
        div()
            .id("canvas/canvases")
            .size_full()
            .flex()
            .flex_col()
            .child(head)
            .child(rows)
            .into_any_element()
    }

    fn placed(&mut self, framing: view::methods::Framing, cx: &mut Context<Self>) {
        self.in_place = framing.hears;
        cx.notify();
    }

    fn in_place(&self, viewer: Web, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let document = (self.rooms.get(&self.room)).and_then(Room::document);
        let wanted = self.frame.as_deref();
        let gone = match (document, wanted) {
            (Some(document), Some(id)) => !(document.frames().iter()).any(|frame| frame.id == id),
            _ => false,
        };
        if gone {
            let said = format!("This frame is no longer in {}", file_of(&self.room));
            return div()
                .id("canvas/gone")
                .w_full()
                .p(design::space::MD)
                .child(design::quiet(said, &theme))
                .into_any_element();
        }
        let ratio = (document.zip(wanted)).and_then(|(document, id)| document.frame_ratio(id));
        let shown = div().absolute().inset_0().child(viewer);
        let mut placed = div().id("canvas/in-place").relative().w_full().child(shown);
        match ratio {
            Some(ratio) => placed.style().aspect_ratio = Some(ratio),
            None => placed = placed.h_full(),
        }
        placed.into_any_element()
    }

    fn forget_pieces(&mut self, cx: &mut Context<Self>) {
        let peers: Vec<(Piece, u32)> = (self.peers.values())
            .map(|peer| (peer.piece, peer.socket))
            .collect();
        for (piece, socket) in peers {
            self.closed(piece, socket, cx);
        }
    }

    fn viewing(&self, viewer: Web, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let page_says_it = (self.rooms.get(&self.room)).is_some_and(Room::never_read);
        let kept = match page_says_it {
            true => None,
            false => self.kept(window, cx),
        };
        let frames = self.frames();
        let at =
            (self.frame.as_ref()).and_then(|id| frames.iter().position(|frame| frame.id == *id));
        let said = match at {
            Some(at) => format!("{} of {} · {}", at + 1, frames.len(), frames[at].name),
            None => file_of(&self.room),
        };
        let step = |id: &'static str, glyph: &'static str, name: &'static str, by: isize| {
            let press = cx
                .listener(move |view: &mut Canvas, _: &ClickEvent, _, cx| view.step_frame(by, cx));
            design::icon_button(
                id,
                design::icon(glyph, ladder.icon),
                name,
                &ladder,
                &theme,
                press,
            )
        };
        let shelve = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| view.shelve(cx));
        let whole = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            view.frame = None;
            view.focus(cx);
            cx.notify();
        });
        let edit = (!window.touch()).then(|| {
            let press = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
                view.forget_pieces(cx);
                view.viewing = false;
                cx.notify();
            });
            let glyph = design::icon("pencil", ladder.icon);
            design::icon_button("canvas/edit", glyph, "Edit", &ladder, &theme, press)
        });
        let bar = div()
            .flex()
            .items_center()
            .gap(design::space::XS)
            .px(design::space::MD)
            .py(design::space::SM)
            .border_t_1()
            .border_color(theme.border)
            .child(design::icon_button(
                "canvas/list",
                design::icon("layout-list", ladder.icon),
                "Canvases",
                &ladder,
                &theme,
                shelve,
            ))
            .child(step(
                "canvas/previous",
                "chevron-left",
                "Previous frame",
                -1,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(design::quiet(said, &theme)),
            )
            .child(design::icon_button(
                "canvas/whole",
                design::icon("maximize", ladder.icon),
                "The whole canvas",
                &ladder,
                &theme,
                whole,
            ))
            .child(step("canvas/next", "chevron-right", "Next frame", 1))
            .children(edit);
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(div().flex_1().min_h_0().child(viewer))
            .children(kept)
            .child(bar)
    }

    fn kept(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let said = said(self.rooms.get(&self.room)?.kept()?);
        let theme = *cx.global::<Theme>();
        let ladder = design::ladder(window.touch());
        let again = cx.listener(|view: &mut Canvas, _: &ClickEvent, _, cx| {
            let room = view.room.clone();
            view.step(&room, Input::Again, cx);
        });
        let refused = design::refused("canvas/kept", said, &ladder, &theme, again);
        Some(
            refused
                .flex_none()
                .px(design::space::MD)
                .py(design::space::SM),
        )
    }

    fn frames(&self) -> Vec<Frame> {
        (self.rooms.get(&self.room)).map_or_else(Vec::new, Room::frames)
    }

    fn step_frame(&mut self, by: isize, cx: &mut Context<Self>) {
        let frames = self.frames();
        if frames.is_empty() {
            return;
        }
        let at =
            (self.frame.as_ref()).and_then(|id| frames.iter().position(|frame| frame.id == *id));
        let count = frames.len() as isize;
        let next = match at {
            Some(at) => (at as isize + by).rem_euclid(count),
            None => match by < 0 {
                true => count - 1,
                false => 0,
            },
        };
        self.frame = Some(frames[next as usize].id.clone());
        self.focus(cx);
        cx.notify();
    }

    fn focus(&mut self, cx: &mut Context<Self>) {
        let frames = self.frames();
        let frame =
            (self.frame.as_ref()).and_then(|id| frames.iter().find(|frame| frame.id == *id));
        self.tell_viewers(&Told::focus(frame));
        cx.notify();
    }

    fn look(&mut self, theme: &Theme) {
        if self.look != *theme {
            self.look = *theme;
            self.tell_viewers(&Told::look(theme));
        }
    }

    fn tell_viewers(&self, told: &Told) {
        let told = told.text();
        for peer in self.peers.values() {
            if peer.piece == Piece::Viewer && peer.room == self.room {
                self.viewer.send(peer.socket, &told);
            }
        }
    }

    fn socket(&mut self, piece: Piece, socket: &PageSocket, cx: &mut Context<Self>) {
        match &socket.event {
            SocketEvent::Opened { url } => self.opened(piece, socket.socket, url, cx),
            SocketEvent::Text(text) => self.heard(piece, socket.socket, text, cx),
            SocketEvent::Closed => self.closed(piece, socket.socket, cx),
        }
    }

    fn handle(&self, piece: Piece) -> &WebHandle {
        match piece {
            Piece::Editor => &self.page,
            Piece::Viewer => &self.viewer,
        }
    }

    fn peer_of(&self, piece: Piece, socket: u32) -> Option<(u32, String)> {
        (self.peers.iter())
            .find(|(_, peer)| peer.piece == piece && peer.socket == socket)
            .map(|(at, peer)| (*at, peer.room.clone()))
    }

    fn opened(&mut self, piece: Piece, socket: u32, url: &str, cx: &mut Context<Self>) {
        let named = match piece {
            Piece::Editor => room_of(url),
            Piece::Viewer => viewed_room_of(url),
        };
        let reached = |room: &String| !room.starts_with('_') || *room == self.room;
        let Some(room) = named.filter(reached) else {
            self.handle(piece).close(socket);
            cx.notify();
            return;
        };
        self.handle(piece).accept(socket);
        if piece == Piece::Viewer {
            self.viewer.send(socket, Told::look(&self.look).text());
        }
        cx.notify();
        self.last_peer += 1;
        let at = self.last_peer;
        let peer = Peer {
            piece,
            socket,
            room: room.clone(),
        };
        self.peers.insert(at, peer);
        let input = match piece {
            Piece::Editor => Input::Opened(at),
            Piece::Viewer => Input::Viewed(at),
        };
        self.step(&room, input, cx);
    }

    fn heard(&mut self, piece: Piece, socket: u32, text: &str, cx: &mut Context<Self>) {
        let Some((at, room)) = self.peer_of(piece, socket) else {
            self.handle(piece).close(socket);
            cx.notify();
            return;
        };
        if piece == Piece::Viewer {
            if let Ok(Asked::Again) = serde_json::from_str(text) {
                self.step(&room, Input::Again, cx);
            }
            return;
        }
        match protocol::parse(text) {
            Ok(message) => self.step(&room, Input::Message(at, message), cx),
            Err(_) => {
                let said = Outbound::error("invalid_message", "The message did not parse.");
                self.send(at, &said, cx);
            }
        }
    }

    fn closed(&mut self, piece: Piece, socket: u32, cx: &mut Context<Self>) {
        let Some((at, room)) = self.peer_of(piece, socket) else {
            return;
        };
        self.peers.remove(&at);
        self.step(&room, Input::Closed(at), cx);
    }

    fn every_room(&mut self, input: impl Fn() -> Input, cx: &mut Context<Self>) {
        let rooms: Vec<String> = self.rooms.keys().cloned().collect();
        for room in rooms {
            self.step(&room, input(), cx);
        }
    }

    fn step(&mut self, room: &str, input: Input, cx: &mut Context<Self>) {
        let stepped = self.rooms.entry(room.to_owned()).or_default();
        let shown = |room: &Room| (room.holds(), room.kept().map(said));
        let before = shown(stepped);
        let commands = stepped.step(input);
        if shown(stepped) != before {
            cx.notify();
        }
        self.run(room, commands, cx);
        let quiet = self.rooms.get(room).is_some_and(Room::is_quiet);
        if quiet {
            self.rooms.remove(room);
            self.reads.remove(room);
            self.writes.remove(room);
        }
    }

    fn run(&mut self, room: &str, commands: Vec<Command>, cx: &mut Context<Self>) {
        for command in commands {
            match command {
                Command::Send(at, message) => self.send(at, &message, cx),
                Command::Close(at) => {
                    if let Some(peer) = self.peers.remove(&at) {
                        self.handle(peer.piece).close(peer.socket);
                        cx.notify();
                    }
                }
                Command::Show(at, document) => self.show(at, &document, cx),
                Command::Refuse(at, unshown) => self.refuse(room, at, unshown, cx),
                Command::Read => self.read(room, cx),
                Command::Write {
                    write,
                    document,
                    base,
                } => self.write(room, write, document, base, cx),
            }
        }
    }

    fn send(&mut self, at: u32, message: &Outbound, cx: &mut Context<Self>) {
        let Some(peer) = self.peers.get(&at) else {
            return;
        };
        match message.text() {
            Ok(text) => {
                self.handle(peer.piece).send(peer.socket, text);
                cx.notify();
            }
            Err(_) => cx.host().log(format!(
                "Canvas: socket {}: a message did not encode",
                peer.socket
            )),
        }
    }

    fn show(&mut self, at: u32, document: &Document, cx: &mut Context<Self>) {
        let Some(socket) = self.peers.get(&at).map(|peer| peer.socket) else {
            return;
        };
        self.viewer.send(socket, Told::show(document).text());
        let frames = document.frames();
        let focused =
            (self.frame.as_ref()).and_then(|id| frames.iter().find(|frame| frame.id == *id));
        self.viewer.send(socket, Told::focus(focused).text());
        cx.notify();
    }

    fn refuse(&mut self, room: &str, at: u32, unshown: Unshown, cx: &mut Context<Self>) {
        if let Some(peer) = self.peers.get(&at) {
            let told = Told::refused(&file_of(room), unshown).text();
            self.viewer.send(peer.socket, told);
            cx.notify();
        }
    }

    fn read(&mut self, room: &str, cx: &mut Context<Self>) {
        let named = room.to_owned();
        let host = cx.host();
        let task = cx.land(
            read_room(host, path_of(room)),
            move |view: &mut Canvas, found, cx| {
                let read = match found {
                    Ok(Ok(found)) => Ok(found),
                    Ok(Err(why)) => Err(Unread::NoDocument(why)),
                    Err(refusal) => Err(Unread::Failed(design::sentence(&refusal))),
                };
                view.step(&named, Input::Read(read), cx);
            },
        );
        self.reads.insert(room.to_owned(), task);
    }

    fn write(
        &mut self,
        room: &str,
        write: u64,
        document: Document,
        base: Option<BlobId>,
        cx: &mut Context<Self>,
    ) {
        let named = room.to_owned();
        let host = cx.host();
        let writing = write_room(host, path_of(room), document, base);
        let task = cx.land(writing, move |view: &mut Canvas, written, cx| {
            let unsent = |refusal| Written::Unsent(design::sentence(&refusal));
            let written = written.unwrap_or_else(unsent);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes.insert(room.to_owned(), task);
    }
}

async fn read_pages(host: Host, mut after: Option<Vec<u8>>, pages: usize) -> Read {
    let mut canvases = Vec::new();
    for _ in 0..pages {
        let asked = files_contract::ask::FindByExtension {
            extension: EXTENSION.to_owned(),
            page: PageRequest { after, limit: None },
        };
        let (_, page) = host.query(asked).await?;
        canvases.extend(page.items);
        after = page.next;
        if after.is_none() {
            break;
        }
    }
    Ok((canvases, after))
}

async fn read_file(
    host: &Host,
    path: &str,
) -> Result<Option<(Option<BlobId>, BlobId, Vec<u8>)>, Error> {
    let stat = files_contract::ask::Stat {
        path: path.to_owned(),
        at: None,
    };
    let (base, entry) = host.query(stat).await?;
    let object = match entry.map(|entry| entry.node) {
        Some(files_contract::Node::File { file, .. }) => file,
        _ => return Ok(None),
    };
    let file: files_contract::FileObj =
        abi::decode(&view::pictures::read_blob(host, &object).await?)
            .map_err(|refusal| view::host::malformed(refusal.sentence))?;
    let pieces = (file.pieces(0, file.size))
        .map_err(|index| view::host::malformed(format!("{path} lacks chunk {index}")))?;
    let pieces = (pieces.into_iter()).map(|piece| (piece.chunk, piece.within, piece.take));
    let bytes = view::pictures::read_pieces(host, pieces).await?;
    Ok(Some((base, object, bytes)))
}

async fn read_room(host: Host, path: String) -> Result<Result<Found, String>, Error> {
    let stat = files_contract::ask::Stat {
        path: path.clone(),
        at: None,
    };
    let (base, entry) = host.query(stat).await?;
    match entry.map(|entry| entry.node) {
        None => {
            return Ok(Ok(Found {
                base,
                object: None,
                document: Document::default(),
            }));
        }
        Some(files_contract::Node::File { .. }) => {}
        Some(_) => return Ok(Err(format!("{path} is no file"))),
    }
    let Some((base, object, bytes)) = read_file(&host, &path).await? else {
        return Ok(Err(format!("{path} is no file")));
    };
    let Ok(document) = serde_json::from_slice(&bytes) else {
        return Ok(Err(format!("{path} holds no canvas document")));
    };
    Ok(Ok(Found {
        base,
        object: Some(object),
        document,
    }))
}

async fn chunked(host: &Host, bytes: &[u8]) -> Result<Option<Content>, Error> {
    let blobs = (bytes.chunks(files_contract::CHUNK_SIZE as usize))
        .map(|chunk| NewBlob {
            kind: files_contract::CHUNK.into(),
            body: BlobBody::Bytes(chunk.to_vec()),
        })
        .collect();
    let mut putting = host.subscribe::<OpPut>(PutBlobs { blobs });
    let chunks = loop {
        match putting.next().await {
            Some(Ok(Putting::Held(chunks))) => break chunks,
            Some(Ok(Putting::Sent(_))) => {}
            Some(Err(refusal)) => return Err(refusal),
            None => return Ok(None),
        }
    };
    Ok(Some(Content::Chunks {
        size: bytes.len() as u64,
        chunks: chunks.into_iter().map(BlobId::Sha256).collect(),
    }))
}

fn put(path: String, content: Content) -> Change {
    Change::Put {
        path,
        exec: false,
        meta: BTreeMap::new(),
        content,
    }
}

async fn commit(
    host: &Host,
    base: Option<BlobId>,
    message: String,
    changes: Vec<Change>,
) -> Result<Written, Error> {
    let commit = files_contract::Op::Commit {
        base,
        message,
        changes,
    };
    Ok(
        match host.ask::<Submit<files_contract::Contract>>(commit).await? {
            Submitted::Applied { until, .. } | Submitted::InDoubt { until, .. } => {
                Written::Pending { until }
            }
            Submitted::Refused { .. } => Written::Refused,
        },
    )
}

async fn write_room(
    host: Host,
    path: String,
    document: Document,
    base: Option<BlobId>,
) -> Result<Written, Error> {
    let bytes = serde_json::to_vec(&document)
        .map_err(|_| view::host::malformed(format!("{path}: the document did not encode")))?;
    let Some(content) = chunked(&host, &bytes).await? else {
        return Ok(Written::Unsent("The node took none of it.".to_owned()));
    };
    commit(
        &host,
        base,
        format!("Canvas: {path}"),
        vec![put(path, content)],
    )
    .await
}

export_view!(Canvas);

#[cfg(test)]
mod tests;
