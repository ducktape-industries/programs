//! Canvas: Grida's editor as a web page, whose room sockets this view serves as Grida's room
//! server, each room's document kept whole as one file in files.
mod document;
mod protocol;
mod room;

use std::collections::BTreeMap;

use files::{BlobId, Change, Content};
use futures::StreamExt;
use serde::{Deserialize, Serialize};
use view::prelude::*;

use crate::document::Document;
use crate::protocol::Outbound;
use crate::room::{Command, Found, Input, Room, Unread, Written};

pub const ROOM: &str = "main";
pub const ROOMS: &str = "wss://live.grida.co/room/";
pub const FOLDER: &str = "/shared/grida/";
pub const EXTENSION: &str = "grida";

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(default)]
    room: String,
    #[serde(skip)]
    page: WebHandle,
    #[serde(skip)]
    rooms: BTreeMap<String, Room>,
    #[serde(skip)]
    sockets: BTreeMap<u32, String>,
    #[serde(skip)]
    reads: BTreeMap<String, Task<()>>,
    #[serde(skip)]
    writes: BTreeMap<String, Task<()>>,
}

impl View for Canvas {
    const NAME: &'static str = "Canvas";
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
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        web(
            "grida",
            format!("https://grida.co/canvas?room={}", self.room()),
        )
        .track(&self.page)
        .serves(
            [ROOMS],
            cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| view.socket(socket, cx)),
        )
        .size_full()
    }
}

pub fn room_of(url: &str) -> Option<String> {
    let tail = url.strip_prefix(ROOMS)?;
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

pub fn room_at(path: &str) -> Option<String> {
    let suffix = format!(".{EXTENSION}");
    let stem = (path.strip_prefix(FOLDER)).and_then(|name| name.strip_suffix(suffix.as_str()));
    let plain = |stem: &str| {
        let named = !stem.is_empty() && !stem.starts_with('_');
        named && (stem.chars()).all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    };
    match stem {
        Some(stem) if plain(stem) => Some(stem.to_owned()),
        _ => (path.starts_with('/') && path.ends_with(suffix.as_str())).then(|| {
            let hex: String = path.bytes().map(|byte| format!("{byte:02x}")).collect();
            format!("_{hex}")
        }),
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
        match room_at(route.trim()) {
            Some(room) => {
                self.room = room;
                cx.notify();
            }
            None => cx.host().log(format!("{route} is no canvas file")),
        }
    }

    fn socket(&mut self, socket: &PageSocket, cx: &mut Context<Self>) {
        match &socket.event {
            SocketEvent::Opened { url } => self.opened(socket.socket, url, cx),
            SocketEvent::Text(text) => self.heard(socket.socket, text, cx),
            SocketEvent::Closed => self.closed(socket.socket, cx),
        }
    }

    fn opened(&mut self, socket: u32, url: &str, cx: &mut Context<Self>) {
        let reached = |room: &String| !room.starts_with('_') || room == self.room();
        let Some(room) = room_of(url).filter(reached) else {
            self.page.close(socket);
            cx.notify();
            return;
        };
        self.page.accept(socket);
        self.sockets.insert(socket, room.clone());
        self.step(&room, Input::Opened(socket), cx);
    }

    fn heard(&mut self, socket: u32, text: &str, cx: &mut Context<Self>) {
        let Some(room) = self.sockets.get(&socket).cloned() else {
            self.page.close(socket);
            cx.notify();
            return;
        };
        match protocol::parse(text) {
            Ok(message) => self.step(&room, Input::Message(socket, message), cx),
            Err(_) => {
                let said = Outbound::error("invalid_message", "The message did not parse.");
                self.send(socket, &said, cx);
                cx.notify();
            }
        }
    }

    fn closed(&mut self, socket: u32, cx: &mut Context<Self>) {
        if let Some(room) = self.sockets.remove(&socket) {
            self.step(&room, Input::Closed(socket), cx);
        }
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
                Command::Send(socket, message) => self.send(socket, &message, cx),
                Command::Close(socket) => {
                    self.page.close(socket);
                    self.sockets.remove(&socket);
                }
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

    fn send(&mut self, socket: u32, message: &Outbound, cx: &mut Context<Self>) {
        match message.text() {
            Ok(text) => self.page.send(socket, text),
            Err(_) => cx
                .host()
                .log(format!("Canvas: socket {socket}: a message did not encode")),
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
            let written = written.unwrap_or(Written::Failed);
            view.step(&named, Input::Written { write, written }, cx);
        });
        self.writes.insert(room.to_owned(), task);
    }
}

async fn read_room(host: Host, path: String) -> Result<Result<Found, String>, Error> {
    let stat = files::ask::Stat {
        path: path.clone(),
        at: None,
    };
    let (base, entry) = host.query(stat).await?;
    let (object, size) = match entry.map(|entry| entry.node) {
        None => {
            let document = Document::default();
            let object = None;
            return Ok(Ok(Found {
                base,
                object,
                document,
            }));
        }
        Some(files::Node::File { file, size, .. }) => (file, size),
        Some(_) => return Ok(Err(format!("{path} is no file"))),
    };
    let mut bytes = Vec::new();
    let mut eof = false;
    while !eof {
        let read = files::ask::Read {
            path: path.clone(),
            at: base.as_ref().cloned(),
            offset: bytes.len() as u64,
            len: size.saturating_sub(bytes.len() as u64),
        };
        let contents = host.query(read).await?;
        eof = contents.eof || contents.bytes.is_empty();
        bytes.extend(contents.bytes);
    }
    let Ok(document) = serde_json::from_slice(&bytes) else {
        return Ok(Err(format!("{path} holds no canvas document")));
    };
    Ok(Ok(Found {
        base,
        object: Some(object),
        document,
    }))
}

async fn write_room(
    host: Host,
    path: String,
    document: Document,
    base: Option<BlobId>,
) -> Result<Written, Error> {
    let bytes = serde_json::to_vec(&document)
        .map_err(|_| view::host::malformed(format!("{path}: the document did not encode")))?;
    let size = bytes.len() as u64;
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
            None => return Ok(Written::Failed),
        }
    };
    let content = Content::Chunks {
        size,
        chunks: chunks.into_iter().map(BlobId::Sha256).collect(),
    };
    let put = Change::Put {
        path: path.clone(),
        exec: false,
        meta: BTreeMap::new(),
        content,
    };
    let commit = files::Op::Commit {
        base,
        message: format!("Canvas: {path}"),
        changes: vec![put],
    };
    Ok(match host.ask::<Submit<files::Files>>(commit).await? {
        Submitted::Applied { until, .. } | Submitted::InDoubt { until, .. } => {
            Written::Pending { until }
        }
        Submitted::Refused { .. } => Written::Refused,
    })
}

export_view!(Canvas);

#[cfg(test)]
mod tests;
