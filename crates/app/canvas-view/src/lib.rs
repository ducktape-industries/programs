//! Canvas: Grida's editor as a web page, whose room sockets this view serves as Grida's room
//! server, each room's document kept whole as one file in files; and a viewer of the same rooms.
mod document;
mod protocol;
mod room;
mod viewer;

use std::collections::BTreeMap;

use files::{BlobId, Change, Content};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::methods::FrameGiven;
use view::prelude::*;
use view::{Div, Web};

use crate::document::{Document, Frame};
use crate::protocol::Outbound;
use crate::room::{Command, Found, Input, Room, Unread, Written};
use crate::viewer::{Told, VIEWS};

pub use canvas_files::{EXTENSION, FOLDER, room_at};

pub const ROOM: &str = "main";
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

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    room: String,
    #[serde(skip)]
    frame: Option<String>,
    #[serde(skip)]
    viewing: bool,
    #[serde(skip)]
    in_place: bool,
    #[serde(skip)]
    page: WebHandle,
    #[serde(skip)]
    viewer: WebHandle,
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
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);
    const OPENS: &'static [&'static str] = &[EXTENSION];

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.routed(&route, cx),
            Err(refusal) => cx.log_refused("the canvases opened here", &refusal),
        })
        .detach();
        cx.follow::<FrameGiven>((), |view, framed, cx| match framed {
            Ok(framed) => view.placed(framed, cx),
            Err(refusal) => cx.log_refused("the frame it is drawn in", &refusal),
        })
        .detach();
        cx.follow::<Changes<files::Files>>((), |view, change, cx| match change {
            Ok(_) => view.every_room(|| Input::FilesChanged, cx),
            Err(refusal) => cx.log_refused("the files' changes", &refusal),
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
    }
}

impl Render for Canvas {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewer = web(
            format!("grida-viewer-{}", self.room()),
            viewer::page(self.room()),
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
            format!("grida-{}", self.room()),
            format!("https://grida.co/canvas?room={}", self.room()),
        )
        .track(&self.page)
        .serves(
            [ROOMS],
            cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| {
                view.socket(Piece::Editor, socket, cx)
            }),
        )
        .size_full();
        editor.into_any_element()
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

impl Canvas {
    fn room(&self) -> &str {
        match self.room.is_empty() {
            true => ROOM,
            false => &self.room,
        }
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        let (path, frame) = file_and_frame(route.trim());
        match room_at(path) {
            Some(room) => {
                if room != self.room() || !self.viewing {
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
    }

    fn placed(&mut self, framed: view::methods::Framed, cx: &mut Context<Self>) {
        self.in_place = framed.hears;
        cx.notify();
    }

    fn in_place(&self, viewer: Web, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.global::<Theme>();
        let document = (self.rooms.get(self.room())).and_then(Room::document);
        let wanted = self.frame.as_deref();
        let gone = match (document, wanted) {
            (Some(document), Some(id)) => !(document.frames().iter()).any(|frame| frame.id == id),
            _ => false,
        };
        if gone {
            let path = path_of(self.room());
            let file = path.rsplit('/').next().unwrap_or_default();
            let said = format!("This frame is no longer in {file}");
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
        let frames = self.frames();
        let at =
            (self.frame.as_ref()).and_then(|id| frames.iter().position(|frame| frame.id == *id));
        let said = match at {
            Some(at) => format!("{} of {} · {}", at + 1, frames.len(), frames[at].name),
            None => path_of(self.room())
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_owned(),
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
            .child(bar)
    }

    fn frames(&self) -> Vec<Frame> {
        (self.rooms.get(self.room())).map_or_else(Vec::new, Room::frames)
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
        let told = Told::focus(frame).text();
        let room = self.room().to_owned();
        let viewers: Vec<u32> = (self.peers.values())
            .filter(|peer| peer.piece == Piece::Viewer && peer.room == room)
            .map(|peer| peer.socket)
            .collect();
        for socket in viewers {
            self.viewer.send(socket, &told);
        }
        cx.notify();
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
        let reached = |room: &String| !room.starts_with('_') || room == self.room();
        let Some(room) = named.filter(reached) else {
            self.handle(piece).close(socket);
            cx.notify();
            return;
        };
        self.handle(piece).accept(socket);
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
            return;
        }
        match protocol::parse(text) {
            Ok(message) => self.step(&room, Input::Message(at, message), cx),
            Err(_) => {
                let said = Outbound::error("invalid_message", "The message did not parse.");
                self.send(at, &said, cx);
                cx.notify();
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
        let commands = self.rooms.entry(room.to_owned()).or_default().step(input);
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
                    }
                }
                Command::Show(at, document) => self.show(at, &document),
                Command::Read => self.read(room, cx),
                Command::Write {
                    write,
                    document,
                    base,
                } => self.write(room, write, document, base, cx),
            }
        }
        cx.notify();
    }

    fn send(&mut self, at: u32, message: &Outbound, cx: &mut Context<Self>) {
        let Some(peer) = self.peers.get(&at) else {
            return;
        };
        match message.text() {
            Ok(text) => self.handle(peer.piece).send(peer.socket, text),
            Err(_) => cx.host().log(format!(
                "Canvas: socket {}: a message did not encode",
                peer.socket
            )),
        }
    }

    fn show(&mut self, at: u32, document: &Document) {
        let Some(socket) = self.peers.get(&at).map(|peer| peer.socket) else {
            return;
        };
        self.viewer.send(socket, Told::show(document).text());
        let frames = document.frames();
        let focused =
            (self.frame.as_ref()).and_then(|id| frames.iter().find(|frame| frame.id == *id));
        self.viewer.send(socket, Told::focus(focused).text());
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
            let written = written.unwrap_or(Written::Failed);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes.insert(room.to_owned(), task);
    }
}

async fn read_file(
    host: &Host,
    path: &str,
) -> Result<Option<(Option<BlobId>, BlobId, Vec<u8>)>, Error> {
    let stat = files::ask::Stat {
        path: path.to_owned(),
        at: None,
    };
    let (base, entry) = host.query(stat).await?;
    let (object, size) = match entry.map(|entry| entry.node) {
        Some(files::Node::File { file, size, .. }) => (file, size),
        _ => return Ok(None),
    };
    let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or_default());
    let mut eof = false;
    while !eof {
        let read = files::ask::Read {
            path: path.to_owned(),
            at: base.as_ref().cloned(),
            offset: bytes.len() as u64,
            len: size.saturating_sub(bytes.len() as u64),
        };
        let contents = host.query(read).await?;
        eof = contents.eof || contents.bytes.is_empty();
        bytes.extend(contents.bytes);
    }
    Ok(Some((base, object, bytes)))
}

async fn read_room(host: Host, path: String) -> Result<Result<Found, String>, Error> {
    let stat = files::ask::Stat {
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
        Some(files::Node::File { .. }) => {}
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
    let blobs = (bytes.chunks(files::CHUNK_SIZE as usize))
        .map(|chunk| NewBlob {
            kind: files::CHUNK.into(),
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
    let commit = files::Op::Commit {
        base,
        message,
        changes,
    };
    Ok(match host.ask::<Submit<files::Files>>(commit).await? {
        Submitted::Applied { until, .. } | Submitted::InDoubt { until, .. } => {
            Written::Pending { until }
        }
        Submitted::Refused { .. } => Written::Refused,
    })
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
        return Ok(Written::Failed);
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
