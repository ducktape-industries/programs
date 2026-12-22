//! One room's document as files hold it, and the sockets joined to it: what each message, read
//! and write outcome asks of the view next.
use std::collections::{BTreeMap, VecDeque};

use files_contract::BlobId;

use crate::document::{Document, DocumentDiff, Frame};
use crate::protocol::{Inbound, Outbound, Verdict};

/// What files hold at the room's path: the snapshot read at, the file's object, its document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub base: Option<BlobId>,
    pub object: Option<BlobId>,
    pub document: Document,
}

/// How the node answered a write's frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    /// Predicted applied, or unanswered: a block may carry it up to `until`.
    Pending { until: u64 },
    /// Predicted refused.
    Refused,
    /// Never pooled, and why: nothing of it lands.
    Unsent(String),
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
    /// The node's answer to a write.
    Written { write: u64, written: Written },
    /// Files changed somewhere.
    FilesChanged,
    /// The chain reached a height.
    Head { height: u64 },
    /// The session changed, its node is reached again, or the person asked: what was not sent or
    /// not read is tried again.
    Again,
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
    /// Write the document as the room's file, over the snapshot `base`.
    Write {
        write: u64,
        document: Document,
        base: Option<BlobId>,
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
}

/// What keeps a room from its file, in the host's words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept<'r> {
    /// The page's changes are not saved.
    Unsaved(&'r str),
    /// The file is not read.
    Unread(&'r str),
}

/// Where a write's frame is.
#[derive(Clone, Debug, PartialEq)]
enum Flight {
    /// Not answered yet.
    Sent,
    /// May still land, up to `until`.
    Pending { until: u64 },
    /// Past `until`, not landed.
    Lapsed,
    /// Refused.
    Refused,
    /// Never pooled, and why.
    Unsent(String),
}

/// The push being written, and whether files moved since it was.
#[derive(Debug)]
struct Writing {
    write: u64,
    push: Push,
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
    sockets: BTreeMap<u32, Joining>,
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
        match (flight, &self.unread) {
            (Some(Flight::Unsent(why)), _) => Some(Kept::Unsaved(why)),
            (_, Some(why)) => Some(Kept::Unread(why)),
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
            Input::FilesChanged => self.read(&mut commands),
            Input::Head { height } => self.headed(height, &mut commands),
            Input::Again => self.again(&mut commands),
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
                }
                None => {
                    self.sockets.insert(socket, Joining::Waiting);
                    self.read(commands);
                }
            },
            Inbound::Push { client_clock, diff } => {
                self.queued.push_back(Push {
                    socket,
                    client_clock,
                    diff,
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

    pub fn frames(&self) -> Vec<Frame> {
        (self.document()).map_or_else(Vec::new, Document::frames)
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

    fn found(&mut self, found: Found, commands: &mut Vec<Command>) {
        let holding = match found.object {
            Some(_) => Holding::Canvas,
            None => Holding::NoCanvas(Unshown::NoFile),
        };
        if let Some(known) = self.known.as_mut()
            && known.object == found.object
        {
            known.base = found.base;
            self.hold(holding, false, commands);
            return self.settle(commands);
        }
        if let Some(known) = &self.known {
            let diff = known.document.diff_to(&found.document);
            if !diff.is_empty() {
                for socket in self.joined() {
                    let patch = Outbound::Patch {
                        server_clock: found.document.clock,
                        diff: diff.clone(),
                    };
                    commands.push(Command::Send(socket, patch));
                }
            }
        }
        if let Some(writing) = self.writing.as_mut() {
            writing.overtaken = true;
        }
        for socket in self.waiting() {
            let joined = Outbound::joined(&found.document);
            commands.push(Command::Send(socket, joined));
            self.sockets.insert(socket, Joining::Joined);
        }
        let redrawn = (self.known.as_ref()).is_none_or(|known| known.document != found.document);
        self.known = Some(found);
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
        self.hold(Holding::NoCanvas(Unshown::NoDocument), false, commands);
        for socket in self.waiting() {
            commands.push(Command::Send(socket, Outbound::error("unavailable", &why)));
            commands.push(Command::Close(socket));
            self.sockets.remove(&socket);
        }
        let saving = self.writing.is_some();
        if saving {
            self.answer(Verdict::Discard, commands);
        }
    }

    fn settle(&mut self, commands: &mut Vec<Command>) {
        let Some(writing) = &self.writing else {
            return self.write_next(commands);
        };
        let Some(known) = &self.known else {
            return;
        };
        let held = known.document.holds(&writing.push.diff);
        let flight = writing.flight.clone();
        let overtaken = writing.overtaken;
        if held {
            return self.answer(Verdict::Commit, commands);
        }
        match (flight, overtaken) {
            (Flight::Sent | Flight::Unsent(_), _) | (Flight::Pending { .. }, false) => {}
            (Flight::Refused, false) => self.answer(Verdict::Discard, commands),
            (Flight::Pending { .. } | Flight::Refused, true) | (Flight::Lapsed, _) => {
                self.rewrite(commands)
            }
        }
    }

    fn answer(&mut self, result: Verdict, commands: &mut Vec<Command>) {
        let Some(writing) = self.writing.take() else {
            return;
        };
        let server_clock = (self.known.as_ref()).map_or(0, |known| known.document.clock);
        let ok = Outbound::PushOk {
            server_clock,
            client_clock: writing.push.client_clock,
            result,
        };
        commands.push(Command::Send(writing.push.socket, ok));
        self.write_next(commands);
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
        let Some(known) = &self.known else {
            return;
        };
        while let Some(push) = self.queued.pop_front() {
            let held = known.document.holds(&push.diff);
            let clock = known.document.clock.checked_add(1);
            let Some(clock) = clock.filter(|_| !held) else {
                let result = match held {
                    true => Verdict::Commit,
                    false => Verdict::Discard,
                };
                let ok = Outbound::PushOk {
                    server_clock: known.document.clock,
                    client_clock: push.client_clock,
                    result,
                };
                commands.push(Command::Send(push.socket, ok));
                continue;
            };
            let mut document = known.document.applied(&push.diff);
            document.clock = clock;
            self.writes += 1;
            commands.push(Command::Write {
                write: self.writes,
                document,
                base: known.base.as_ref().cloned(),
            });
            self.writing = Some(Writing {
                write: self.writes,
                push,
                flight: Flight::Sent,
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
            Written::Pending { until } => Flight::Pending { until },
            Written::Refused => Flight::Refused,
            Written::Unsent(why) => {
                writing.flight = Flight::Unsent(why);
                return;
            }
        };
        self.read(commands);
    }

    fn headed(&mut self, height: u64, commands: &mut Vec<Command>) {
        let Some(writing) = self.writing.as_mut() else {
            return;
        };
        let lapsed = matches!(writing.flight, Flight::Pending { until } if height > until);
        if lapsed {
            writing.flight = Flight::Lapsed;
            self.read(commands);
        }
    }

    fn again(&mut self, commands: &mut Vec<Command>) {
        let unsent = (self.writing.as_mut())
            .filter(|writing| matches!(writing.flight, Flight::Unsent(_)))
            .map(|writing| writing.flight = Flight::Lapsed);
        let owed = unsent.or(self.unread.as_ref().map(drop));
        if owed.is_some() {
            if self.never_read() {
                self.hold(Holding::Unasked, false, commands);
            }
            self.read(commands);
        }
    }
}

#[cfg(test)]
mod tests;
