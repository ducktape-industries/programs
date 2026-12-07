//! One room's document as files hold it, and the sockets joined to it: what each message, read
//! and write outcome asks of the view next.
use std::collections::{BTreeMap, VecDeque};

use files::BlobId;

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
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Written {
    /// Predicted applied, or unanswered: a block may carry it up to `until`.
    Pending { until: u64 },
    /// Predicted refused.
    Refused,
    /// Never pooled: nothing of it lands.
    Failed,
}

/// A read of the room's file that gave no document.
#[derive(Debug, PartialEq)]
pub enum Unread {
    /// The path holds no canvas document.
    NoDocument(String),
    /// The read was not answered.
    Failed(String),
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
    /// Whether the view draws the room still, with no socket: a held room is read and kept.
    Held(bool),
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
    Export(Document),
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

/// Where a write's frame is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flight {
    /// Not answered yet.
    Sent,
    /// May still land, up to `until`.
    Pending { until: u64 },
    /// Past `until`, not landed.
    Lapsed,
    /// Refused.
    Refused,
    /// Never pooled.
    Failed,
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

/// One room.
#[derive(Debug, Default)]
pub struct Room {
    known: Option<Found>,
    sockets: BTreeMap<u32, Joining>,
    queued: VecDeque<Push>,
    writing: Option<Writing>,
    reading: Reading,
    writes: u64,
    unread: bool,
    held: bool,
}

impl Room {
    pub fn is_quiet(&self) -> bool {
        let saving = self.writing.is_some() || !self.queued.is_empty();
        self.sockets.is_empty() && !saving && !self.held
    }

    pub fn step(&mut self, input: Input) -> Vec<Command> {
        let mut commands = Vec::new();
        match input {
            Input::Opened(socket) => {
                self.sockets.insert(socket, Joining::Opened);
            }
            Input::Viewed(socket) => {
                self.sockets.insert(socket, Joining::Viewing);
                match &self.known {
                    Some(known) => commands.push(Command::Show(socket, known.document.clone())),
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
            Input::Held(held) => {
                self.held = held;
                if held && self.known.is_none() {
                    self.read(&mut commands);
                }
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
        (self.known.as_ref()).map_or_else(Vec::new, |known| known.document.frames())
    }

    pub fn is_on_file(&self) -> bool {
        (self.known.as_ref()).is_some_and(|known| known.object.is_some())
    }

    pub fn document(&self) -> Option<&Document> {
        self.known.as_ref().map(|known| &known.document)
    }

    fn found(&mut self, found: Found, commands: &mut Vec<Command>) {
        let moved = match &self.known {
            Some(known) => {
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
                known.object != found.object
            }
            None => true,
        };
        if let Some(writing) = self.writing.as_mut() {
            writing.overtaken |= moved;
        }
        for socket in self.waiting() {
            let joined = Outbound::joined(&found.document);
            commands.push(Command::Send(socket, joined));
            self.sockets.insert(socket, Joining::Joined);
        }
        let shown = (self.known.as_ref()).is_none_or(|known| known.document != found.document);
        if shown {
            for socket in self.viewing() {
                commands.push(Command::Show(socket, found.document.clone()));
            }
        }
        self.known = Some(found);
        self.settle(commands);
    }

    fn unreadable(&mut self, unread: Unread, commands: &mut Vec<Command>) {
        let why = match unread {
            Unread::Failed(_) => {
                self.unread = true;
                return;
            }
            Unread::NoDocument(why) => why,
        };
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
        let flight = writing.flight;
        let overtaken = writing.overtaken;
        if held {
            return self.answer(Verdict::Commit, commands);
        }
        match (flight, overtaken) {
            (Flight::Sent | Flight::Failed, _) | (Flight::Pending { .. }, false) => {}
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
        let landed = matches!(result, Verdict::Commit);
        let server_clock = (self.known.as_ref()).map_or(0, |known| known.document.clock);
        let ok = Outbound::PushOk {
            server_clock,
            client_clock: writing.push.client_clock,
            result,
        };
        commands.push(Command::Send(writing.push.socket, ok));
        if let (true, Some(known)) = (landed, &self.known) {
            commands.push(Command::Export(known.document.clone()));
        }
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
            Written::Failed => Flight::Failed,
        };
        self.read(commands);
    }

    fn headed(&mut self, height: u64, commands: &mut Vec<Command>) {
        if std::mem::take(&mut self.unread) {
            self.read(commands);
        }
        let Some(writing) = self.writing.as_mut() else {
            return;
        };
        let lapsed = match writing.flight {
            Flight::Pending { until } => height > until,
            Flight::Failed => true,
            Flight::Sent | Flight::Lapsed | Flight::Refused => false,
        };
        if lapsed {
            writing.flight = Flight::Lapsed;
            self.read(commands);
        }
    }
}

#[cfg(test)]
mod tests;
