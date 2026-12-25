//! One room's document as files hold it, and the sockets joined to it: what each message, read
//! and write outcome asks of the view next.
use std::collections::{BTreeMap, VecDeque};

use files_contract::BlobId;

use crate::document::{Document, DocumentDiff, Drawn, Frame};
use crate::protocol::{Inbound, Outbound, Verdict};

/// What files hold at the room's path: the file's object and its document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub object: Option<BlobId>,
    pub document: Document,
}

/// How a write ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    /// Files took it.
    Landed,
    /// Files refused it, and why.
    Refused(String),
    /// The file had moved before it: nothing was written.
    Overtaken,
    /// No block took it, and none can now.
    Lost,
    /// Never sent, and why: nothing of it lands.
    Unsent(String),
    /// Nobody can say whether files took it.
    Unknown,
}

/// A read of the room's file that gave no document.
#[derive(Debug, PartialEq)]
pub enum Unread {
    /// The path holds no canvas document.
    NoDocument(String),
    /// The read was not answered.
    Failed(String),
}

/// Why a viewer is shown no canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum Unshown {
    /// The path holds nothing.
    NoFile,
    /// What the path holds is no canvas document.
    NoDocument,
    /// The read was not answered, with the refusal's words.
    Unread(String),
}

/// What the room's path holds, as the last read found it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Holding {
    /// No read was answered yet.
    #[default]
    Unasked,
    /// The canvas the room knows.
    Canvas,
    /// None to show.
    NoCanvas(Unshown),
}

/// What reaches a room.
#[derive(Debug)]
pub enum Input {
    /// A socket to the room opened.
    Opened(u32),
    /// A viewer's socket opened: it is shown the whole document at each change.
    Viewed(u32),
    /// A socket closed.
    Closed(u32),
    /// A socket's message.
    Message(u32, Inbound),
    /// The room's file as read, or why it could not be.
    Read(Result<Found, Unread>),
    /// How a write ended.
    Written { write: u64, written: Written },
    /// The session changed, its node is reached again, or the person asked: what was not sent or
    /// not read is tried again.
    Again,
    /// The person asked for the drawing to be saved where its file no longer is.
    PutBack,
}

/// What the room asks of the view.
#[derive(Debug, PartialEq)]
pub enum Command {
    /// A message to a socket.
    Send(u32, Outbound),
    /// A socket to close.
    Close(u32),
    /// The whole document for a viewer's socket.
    Show(u32, Document),
    /// Why a viewer's socket is shown none.
    Refuse(u32, Unshown),
    /// Read the room's file.
    Read,
    /// Write the document as the room's file, over the file `over`.
    Write {
        write: u64,
        document: Document,
        over: Option<BlobId>,
    },
}

/// Where a socket is in joining.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Joining {
    /// Opened, no connect yet.
    Opened,
    /// Connected before the file was read: answered once it is.
    Waiting,
    /// Answered.
    Joined,
    /// A viewer, shown the document whole.
    Viewing,
}

/// A page's diff to save.
#[derive(Debug)]
struct Push {
    socket: u32,
    client_clock: u64,
    diff: DocumentDiff,
    seen: Vec<Drawn>,
}

/// What a page may draw its next push on, the newest last. While a push of its is out: what that
/// push made, and all it was sent since. Else the last two it was sent: it draws each as it comes,
/// and what others save comes a block apart. Only one of its pushes is out at a time.
#[derive(Debug)]
struct Seen {
    drawn: Vec<Drawn>,
    is_pushing: bool,
}

impl Seen {
    fn of(drawn: Drawn) -> Seen {
        Seen {
            drawn: vec![drawn],
            is_pushing: false,
        }
    }

    fn sent(&mut self, drawn: Drawn) {
        if !self.is_pushing {
            self.drawn.drain(..self.drawn.len().saturating_sub(1));
        }
        self.drawn.push(drawn);
    }

    fn pushed(&mut self, diff: &DocumentDiff) -> Vec<Drawn> {
        let made = self.drawn.last().map(|drawn| drawn.after(diff));
        self.is_pushing = true;
        std::mem::replace(&mut self.drawn, made.into_iter().collect())
    }

    fn answered(&mut self, drawn: Drawn) {
        self.drawn.push(drawn);
        self.is_pushing = false;
    }
}

/// What keeps a room from its file, in the host's words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept<'r> {
    /// The page's changes are not saved.
    Unsaved(&'r str),
    /// The page's changes were sent, and nobody can say whether they are saved.
    Unsure,
    /// The file is not read.
    Unread(&'r str),
    /// The page draws a canvas its path no longer holds, and has changes of its own or none.
    Adrift { by: &'r Unshown, unsaved: bool },
}

/// Where a write is.
#[derive(Clone, Debug, PartialEq)]
enum Flight {
    /// On its way.
    Out,
    /// Files took it.
    Landed,
    /// It never lands.
    Lost,
    /// Refused, and why.
    Refused(String),
    /// Not saved until it is asked again, and why.
    Unsent(String),
    /// Not saved while the path holds no canvas.
    Adrift,
    /// Nobody can say whether files took it.
    Unknown,
}

/// The push being written, and whether files moved since it was.
#[derive(Debug)]
struct Writing {
    write: u64,
    push: Push,
    laid: DocumentDiff,
    flight: Flight,
    overtaken: bool,
}

/// Whether a read is out, and whether another is owed after it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Reading {
    /// None out.
    #[default]
    Idle,
    /// One out.
    Out,
    /// One out, and another owed once it lands.
    Owed,
}

/// One room: what its path holds, and the last document read there, which saves rest on.
#[derive(Debug, Default)]
pub struct Room {
    holding: Holding,
    known: Option<Found>,
    frames: Vec<Frame>,
    sockets: BTreeMap<u32, Joining>,
    seen: BTreeMap<u32, Seen>,
    queued: VecDeque<Push>,
    writing: Option<Writing>,
    reading: Reading,
    writes: u64,
    unread: Option<String>,
}

impl Room {
    pub fn is_quiet(&self) -> bool {
        let saving = self.writing.is_some() || !self.queued.is_empty();
        self.sockets.is_empty() && !saving
    }

    pub fn kept(&self) -> Option<Kept<'_>> {
        let flight = self.writing.as_ref().map(|writing| &writing.flight);
        match (flight, &self.unread, &self.holding) {
            (Some(Flight::Adrift), _, Holding::NoCanvas(by)) => {
                Some(Kept::Adrift { by, unsaved: true })
            }
            (Some(Flight::Unsent(why)), ..) => Some(Kept::Unsaved(why)),
            (Some(Flight::Unknown), ..) => Some(Kept::Unsure),
            (_, Some(why), _) => Some(Kept::Unread(why)),
            (_, None, _) => (self.adrift()).map(|by| Kept::Adrift { by, unsaved: false }),
        }
    }

    fn adrift(&self) -> Option<&Unshown> {
        let had_a_file = (self.known.as_ref()).is_some_and(|known| known.object.is_some());
        match &self.holding {
            Holding::NoCanvas(by @ (Unshown::NoFile | Unshown::NoDocument)) if had_a_file => {
                Some(by)
            }
            _ => None,
        }
    }

    pub fn never_read(&self) -> bool {
        matches!(
            self.holding,
            Holding::Unasked | Holding::NoCanvas(Unshown::Unread(_))
        )
    }

    pub fn step(&mut self, input: Input) -> Vec<Command> {
        let mut commands = Vec::new();
        match input {
            Input::Opened(socket) => {
                self.sockets.insert(socket, Joining::Opened);
            }
            Input::Viewed(socket) => {
                self.sockets.insert(socket, Joining::Viewing);
                match self.shown_to(socket) {
                    Some(shown) => commands.push(shown),
                    None => self.read(&mut commands),
                }
            }
            Input::Closed(socket) => {
                self.sockets.remove(&socket);
                self.seen.remove(&socket);
            }
            Input::Message(socket, message) => self.heard(socket, message, &mut commands),
            Input::Read(read) => {
                let owed = self.reading == Reading::Owed;
                self.reading = Reading::Idle;
                self.unread = None;
                match read {
                    Ok(found) => self.found(found, &mut commands),
                    Err(unread) => self.unreadable(unread, &mut commands),
                }
                if owed {
                    self.read(&mut commands);
                }
            }
            Input::Written { write, written } => self.written(write, written, &mut commands),
            Input::Again => self.again(&mut commands),
            Input::PutBack => {
                if let Some(known) = &mut self.known {
                    known.object = None;
                }
                self.again(&mut commands);
            }
        }
        commands
    }

    fn heard(&mut self, socket: u32, message: Inbound, commands: &mut Vec<Command>) {
        match message {
            Inbound::Connect { .. } => match &self.known {
                Some(known) => {
                    let joined = Outbound::joined(&known.document);
                    commands.push(Command::Send(socket, joined));
                    self.sockets.insert(socket, Joining::Joined);
                    self.seen.insert(socket, Seen::of(known.document.drawn()));
                }
                None => {
                    self.sockets.insert(socket, Joining::Waiting);
                    self.read(commands);
                }
            },
            Inbound::Push { client_clock, diff } => {
                let seen = self.seen.get_mut(&socket);
                let seen = seen.map_or_else(Vec::new, |seen| seen.pushed(&diff));
                self.queued.push_back(Push {
                    socket,
                    client_clock,
                    diff,
                    seen,
                });
                self.write_next(commands);
            }
            Inbound::Ping => commands.push(Command::Send(socket, Outbound::Pong)),
            Inbound::PresenceUpdate | Inbound::Other => {}
        }
    }

    fn read(&mut self, commands: &mut Vec<Command>) {
        self.reading = match self.reading {
            Reading::Idle => {
                commands.push(Command::Read);
                Reading::Out
            }
            Reading::Out | Reading::Owed => Reading::Owed,
        };
    }

    fn joined(&self) -> Vec<u32> {
        self.sockets
            .iter()
            .filter(|(_, joining)| **joining == Joining::Joined)
            .map(|(socket, _)| *socket)
            .collect()
    }

    fn waiting(&self) -> Vec<u32> {
        self.joining(Joining::Waiting)
    }

    fn viewing(&self) -> Vec<u32> {
        self.joining(Joining::Viewing)
    }

    fn joining(&self, at: Joining) -> Vec<u32> {
        self.sockets
            .iter()
            .filter(|(_, joining)| **joining == at)
            .map(|(socket, _)| *socket)
            .collect()
    }

    fn know(&mut self, found: Found) {
        self.frames = found.document.frames();
        self.known = Some(found);
    }

    pub fn known(&self) -> Option<&Found> {
        self.known.as_ref()
    }

    pub fn frames(&self) -> &[Frame] {
        (self.document()).map_or(&[], |_| self.frames.as_slice())
    }

    pub fn document(&self) -> Option<&Document> {
        let known = self.known.as_ref()?;
        (self.holding == Holding::Canvas).then_some(&known.document)
    }

    pub fn holds(&self) -> (Holding, Option<BlobId>) {
        let object = self.known.as_ref().and_then(|known| known.object);
        (self.holding.clone(), object)
    }

    fn shown_to(&self, socket: u32) -> Option<Command> {
        match &self.holding {
            Holding::Unasked => None,
            Holding::Canvas => {
                let document = self.document()?.clone();
                Some(Command::Show(socket, document))
            }
            Holding::NoCanvas(unshown) => Some(Command::Refuse(socket, unshown.clone())),
        }
    }

    fn hold(&mut self, holding: Holding, redrawn: bool, commands: &mut Vec<Command>) {
        let told = redrawn || self.holding != holding;
        self.holding = holding;
        if told {
            for socket in self.viewing() {
                commands.extend(self.shown_to(socket));
            }
        }
    }

    fn lost(&mut self, by: Unshown, commands: &mut Vec<Command>) {
        self.hold(Holding::NoCanvas(by), false, commands);
        let Some(writing) = self.writing.as_mut() else {
            return;
        };
        match writing.flight {
            Flight::Out => {}
            Flight::Landed => {
                let laid = writing.laid.clone();
                self.take_in(&laid, commands);
                self.answer(commands);
            }
            _ => writing.flight = Flight::Adrift,
        }
    }

    fn take_in(&mut self, landed: &DocumentDiff, commands: &mut Vec<Command>) {
        if let Some(mut known) = self.known.take() {
            let mut document = known.document.applied(landed);
            document.clock = known.document.clock.saturating_add(1);
            self.tell(&known.document, &document, commands);
            known.document = document;
            self.know(known);
        }
    }

    fn tell(&mut self, before: &Document, now: &Document, commands: &mut Vec<Command>) {
        let diff = before.diff_to(now);
        if diff.is_empty() {
            return;
        }
        let drawn = now.drawn();
        for socket in self.joined() {
            let patch = Outbound::Patch {
                server_clock: now.clock,
                diff: diff.clone(),
            };
            commands.push(Command::Send(socket, patch));
            if let Some(seen) = self.seen.get_mut(&socket) {
                seen.sent(drawn.clone());
            }
        }
    }

    fn found(&mut self, found: Found, commands: &mut Vec<Command>) {
        let holding = match found.object {
            Some(_) => Holding::Canvas,
            None => Holding::NoCanvas(Unshown::NoFile),
        };
        let object = self.known.as_ref().map(|known| known.object);
        let held = object == Some(found.object);
        let had_a_file = object.flatten().is_some();
        if had_a_file & found.object.is_none() {
            return self.lost(Unshown::NoFile, commands);
        }
        let writing = self.writing.as_mut();
        if let Some(writing) = writing.filter(|writing| writing.flight == Flight::Adrift) {
            writing.flight = Flight::Lost;
        }
        if held {
            self.hold(holding, false, commands);
            return self.settle(commands);
        }
        let known = self.known.take();
        if let Some(known) = &known {
            self.tell(&known.document, &found.document, commands);
        }
        if let Some(writing) = self.writing.as_mut() {
            writing.overtaken = true;
        }
        for socket in self.waiting() {
            let joined = Outbound::joined(&found.document);
            commands.push(Command::Send(socket, joined));
            self.sockets.insert(socket, Joining::Joined);
            self.seen.insert(socket, Seen::of(found.document.drawn()));
        }
        let redrawn = known.is_none_or(|known| known.document != found.document);
        self.know(found);
        self.hold(holding, redrawn, commands);
        self.settle(commands);
    }

    fn unreadable(&mut self, unread: Unread, commands: &mut Vec<Command>) {
        let why = match unread {
            Unread::Failed(why) => {
                if self.never_read() {
                    let unread = Holding::NoCanvas(Unshown::Unread(why.clone()));
                    self.hold(unread, false, commands);
                }
                self.unread = Some(why);
                return;
            }
            Unread::NoDocument(why) => why,
        };
        self.lost(Unshown::NoDocument, commands);
        for socket in self.waiting() {
            commands.push(Command::Send(socket, Outbound::error("unavailable", &why)));
            commands.push(Command::Close(socket));
            self.sockets.remove(&socket);
        }
    }

    fn settle(&mut self, commands: &mut Vec<Command>) {
        let Some(writing) = &self.writing else {
            return self.write_next(commands);
        };
        let Some(known) = &self.known else {
            return;
        };
        let held = known.document.holds(&writing.laid);
        let flight = writing.flight.clone();
        let overtaken = writing.overtaken;
        let is_written_over_since = (flight == Flight::Landed) & overtaken;
        if held | is_written_over_since {
            return self.answer(commands);
        }
        match (flight, overtaken) {
            (Flight::Refused(why), false) => self.wait_with(Flight::Unsent(why)),
            (Flight::Unknown | Flight::Refused(_), true) | (Flight::Lost, _) => {
                self.rewrite(commands)
            }
            (Flight::Out | Flight::Landed | Flight::Unknown, _)
            | (Flight::Unsent(_) | Flight::Adrift, _) => {}
        }
    }

    fn wait_with(&mut self, flight: Flight) {
        if let Some(writing) = self.writing.as_mut() {
            writing.flight = flight;
        }
    }

    fn answer(&mut self, commands: &mut Vec<Command>) {
        if let Some(writing) = self.writing.take() {
            self.acknowledge(writing.push, commands);
        }
        self.write_next(commands);
    }

    fn acknowledge(&mut self, push: Push, commands: &mut Vec<Command>) {
        let Some(known) = &self.known else {
            return;
        };
        let result = match known.document.holds(&push.diff) {
            true => Verdict::Commit,
            false => Verdict::Rebase,
        };
        let ok = Outbound::PushOk {
            server_clock: known.document.clock,
            client_clock: push.client_clock,
            result,
        };
        commands.push(Command::Send(push.socket, ok));
        if let Some(seen) = self.seen.get_mut(&push.socket) {
            seen.answered(known.document.drawn());
        }
    }

    fn rewrite(&mut self, commands: &mut Vec<Command>) {
        if let Some(writing) = self.writing.take() {
            self.queued.push_front(writing.push);
        }
        self.write_next(commands);
    }

    fn write_next(&mut self, commands: &mut Vec<Command>) {
        if self.writing.is_some() {
            return;
        }
        while let Some(known) = &self.known {
            let Some(push) = self.queued.pop_front() else {
                return;
            };
            let laid = known.document.laid(&push.diff, &push.seen);
            if known.document.holds(&laid) {
                self.acknowledge(push, commands);
                continue;
            }
            let mut document = known.document.applied(&laid);
            document.clock = known.document.clock.saturating_add(1);
            self.writes += 1;
            commands.push(Command::Write {
                write: self.writes,
                document,
                over: known.object,
            });
            self.writing = Some(Writing {
                write: self.writes,
                push,
                laid,
                flight: Flight::Out,
                overtaken: false,
            });
            return;
        }
    }

    fn written(&mut self, write: u64, written: Written, commands: &mut Vec<Command>) {
        let Some(writing) = self.writing.as_mut() else {
            return;
        };
        let ours = writing.write == write;
        if !ours {
            return;
        }
        writing.flight = match written {
            Written::Landed => Flight::Landed,
            Written::Refused(why) => Flight::Refused(why),
            Written::Overtaken => Flight::Lost,
            Written::Lost => Flight::Lost,
            Written::Unknown => Flight::Unknown,
            Written::Unsent(why) => {
                writing.flight = Flight::Unsent(why);
                return;
            }
        };
        self.read(commands);
    }

    fn again(&mut self, commands: &mut Vec<Command>) {
        let unsent = (self.writing.as_mut())
            .filter(|writing| {
                let flight = &writing.flight;
                matches!(flight, Flight::Unsent(_) | Flight::Unknown | Flight::Adrift)
            })
            .map(|writing| writing.flight = Flight::Lost);
        let owed = unsent.is_some() | self.unread.is_some() | self.adrift().is_some();
        if owed {
            if self.never_read() {
                self.hold(Holding::Unasked, false, commands);
            }
            self.read(commands);
        }
    }
}

#[cfg(test)]
mod tests;
