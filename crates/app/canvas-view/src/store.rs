//! A canvas's file as it is here: its document as files hold it, what was edited here and is not
//! saved yet laid over that, and what each edit, read and write outcome asks of the view next.
use files_trait::BlobId;

use crate::document::{Document, DocumentDiff, Drawn, Frame};

/// What files hold at the canvas's path: the file's object and its document.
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

/// A read of the canvas's file that gave no document.
#[derive(Debug, PartialEq)]
pub enum Unread {
    /// The path holds no canvas document.
    NoDocument,
    /// The read was not answered, and why.
    Failed(String),
}

/// Why no canvas is shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Unshown {
    /// The path holds nothing.
    NoFile,
    /// What the path holds is no canvas document.
    NoDocument,
    /// The read was not answered, with the refusal's words.
    Unread(String),
}

/// What the path holds, as the last read found it.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Holding {
    /// No read was answered yet.
    #[default]
    Unasked,
    Canvas,
    /// None to show.
    NoCanvas(Unshown),
}

/// What reaches a store.
#[derive(Debug)]
pub enum Input {
    /// Somebody looks at the canvas.
    Looked,
    /// What was edited here, and what of the document it was edited on.
    Edited(DocumentDiff, Drawn),
    /// The file as read, or why it could not be.
    Read(Result<Found, Unread>),
    /// How a write ended.
    Written { write: u64, written: Written },
    /// The session changed, its node is reached again, or the person asked: what was not sent or
    /// not read is tried again.
    Again,
    /// The person asked for the canvas to be saved where its file no longer is.
    PutBack,
}

/// What a store asks of the view.
#[derive(Debug, PartialEq)]
pub enum Command {
    /// Read the file.
    Read,
    /// Write the document as the file, over the file `over`.
    Write {
        write: u64,
        document: Document,
        over: Option<BlobId>,
    },
}

/// What was edited at once, and what of the document it was edited on.
#[derive(Debug)]
struct Edit {
    diff: DocumentDiff,
    seen: Drawn,
}

/// What keeps a canvas from its file, in the host's words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kept<'s> {
    /// What was edited here is not saved.
    Unsaved(&'s str),
    /// What was edited here was sent, and nobody can say whether it is saved.
    Unsure,
    /// The file is not read.
    Unread(&'s str),
    /// The path no longer holds the canvas, and something edited here is not saved or nothing.
    Adrift { by: &'s Unshown, unsaved: bool },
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

/// The edits being written, and whether the file moved since.
#[derive(Debug)]
struct Writing {
    write: u64,
    edits: Vec<Edit>,
    /// What they make of the file's document, all of them.
    laid: DocumentDiff,
    flight: Flight,
    is_overtaken: bool,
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

/// One canvas: what its path holds, the last document read there, which saves rest on, and the
/// edits that wait to be saved.
#[derive(Debug, Default)]
pub struct Store {
    holding: Holding,
    known: Option<Found>,
    unsaved: Vec<Edit>,
    writing: Option<Writing>,
    /// The document read with every edit made here laid over it.
    shown: Option<Document>,
    frames: Vec<Frame>,
    /// How often what is shown became another.
    turn: u64,
    reading: Reading,
    writes: u64,
    unread: Option<String>,
}

impl Store {
    /// Whether nothing edited here still waits to be saved.
    pub fn is_saved(&self) -> bool {
        self.writing.is_none() && self.unsaved.is_empty()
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

    pub fn is_never_read(&self) -> bool {
        matches!(
            self.holding,
            Holding::Unasked | Holding::NoCanvas(Unshown::Unread(_))
        )
    }

    pub fn holding(&self) -> &Holding {
        &self.holding
    }

    pub fn turn(&self) -> u64 {
        self.turn
    }

    pub fn known(&self) -> Option<&Found> {
        self.known.as_ref()
    }

    /// The canvas as it is with what was edited here, where its path holds one.
    pub fn document(&self) -> Option<&Document> {
        let shown = self.shown.as_ref()?;
        (self.holding == Holding::Canvas).then_some(shown)
    }

    pub fn frames(&self) -> &[Frame] {
        (self.document()).map_or(&[], |_| self.frames.as_slice())
    }

    pub fn step(&mut self, input: Input) -> Vec<Command> {
        let mut commands = Vec::new();
        match input {
            Input::Looked => {
                let is_asked = self.reading != Reading::Idle || self.holding != Holding::Unasked;
                if !is_asked {
                    self.read(&mut commands);
                }
            }
            Input::Edited(diff, seen) => {
                self.unsaved.push(Edit { diff, seen });
                self.lay();
                self.write_next(&mut commands);
            }
            Input::Read(read) => {
                let is_owed = self.reading == Reading::Owed;
                self.reading = Reading::Idle;
                self.unread = None;
                match read {
                    Ok(found) => self.found(found, &mut commands),
                    Err(unread) => self.unreadable(unread, &mut commands),
                }
                if is_owed {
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

    fn read(&mut self, commands: &mut Vec<Command>) {
        self.reading = match self.reading {
            Reading::Idle => {
                commands.push(Command::Read);
                Reading::Out
            }
            Reading::Out | Reading::Owed => Reading::Owed,
        };
    }

    /// Lays the edits that are not saved over what is known, in turn.
    fn lay(&mut self) {
        let Some(known) = &self.known else {
            return;
        };
        let written = self.writing.iter().flat_map(|writing| &writing.edits);
        let mut shown = known.document.clone();
        for edit in written.chain(&self.unsaved) {
            let laid = shown.laid(&edit.diff, &edit.seen);
            shown = shown.applied(&laid);
        }
        let is_the_same = self.shown.as_ref().is_some_and(|was| was.shows(&shown));
        if !is_the_same {
            self.frames = shown.frames();
            self.turn += 1;
        }
        self.shown = Some(shown);
    }

    fn lost(&mut self, by: Unshown, commands: &mut Vec<Command>) {
        self.holding = Holding::NoCanvas(by);
        let Some(writing) = self.writing.as_mut() else {
            return;
        };
        match writing.flight {
            Flight::Out => {}
            Flight::Landed => {
                if let Some(known) = &mut self.known {
                    let clock = known.document.clock.saturating_add(1);
                    known.document = known.document.applied(&writing.laid);
                    known.document.clock = clock;
                }
                self.done(commands);
            }
            _ => writing.flight = Flight::Adrift,
        }
    }

    fn found(&mut self, found: Found, commands: &mut Vec<Command>) {
        let object = self.known.as_ref().map(|known| known.object);
        let had_a_file = object.flatten().is_some();
        if had_a_file && found.object.is_none() {
            return self.lost(Unshown::NoFile, commands);
        }
        self.holding = match found.object {
            Some(_) => Holding::Canvas,
            None => Holding::NoCanvas(Unshown::NoFile),
        };
        let is_known = object == Some(found.object);
        if let Some(writing) = self.writing.as_mut() {
            if writing.flight == Flight::Adrift {
                writing.flight = Flight::Lost;
            }
            writing.is_overtaken |= !is_known;
        }
        if !is_known {
            self.known = Some(found);
            self.lay();
        }
        self.settle(commands);
    }

    fn unreadable(&mut self, unread: Unread, commands: &mut Vec<Command>) {
        match unread {
            Unread::Failed(why) => {
                if self.is_never_read() {
                    self.holding = Holding::NoCanvas(Unshown::Unread(why.clone()));
                }
                self.unread = Some(why);
            }
            Unread::NoDocument => self.lost(Unshown::NoDocument, commands),
        }
    }

    fn settle(&mut self, commands: &mut Vec<Command>) {
        let Some(writing) = &self.writing else {
            return self.write_next(commands);
        };
        let Some(known) = &self.known else {
            return;
        };
        let is_held = known.document.holds(&writing.laid);
        let is_written_over_since = writing.flight == Flight::Landed && writing.is_overtaken;
        if is_held || is_written_over_since {
            return self.done(commands);
        }
        match (writing.flight.clone(), writing.is_overtaken) {
            (Flight::Refused(why), false) => {
                if let Some(writing) = self.writing.as_mut() {
                    writing.flight = Flight::Unsent(why);
                }
            }
            (Flight::Unknown | Flight::Refused(_), true) | (Flight::Lost, _) => {
                self.rewrite(commands)
            }
            (Flight::Out | Flight::Landed | Flight::Unknown, _)
            | (Flight::Unsent(_) | Flight::Adrift, _) => {}
        }
    }

    /// What was being written is over: it is in the file, or was and others wrote over it.
    fn done(&mut self, commands: &mut Vec<Command>) {
        self.writing = None;
        self.lay();
        self.write_next(commands);
    }

    fn rewrite(&mut self, commands: &mut Vec<Command>) {
        if let Some(mut writing) = self.writing.take() {
            writing.edits.append(&mut self.unsaved);
            self.unsaved = writing.edits;
        }
        self.write_next(commands);
    }

    fn write_next(&mut self, commands: &mut Vec<Command>) {
        if self.writing.is_some() || self.unsaved.is_empty() {
            return;
        }
        let (Some(known), Some(shown)) = (&self.known, &self.shown) else {
            return;
        };
        let edits = std::mem::take(&mut self.unsaved);
        let laid = known.document.diff_to(shown);
        if laid.is_empty() {
            return;
        }
        let mut document = shown.clone();
        document.clock = known.document.clock.saturating_add(1);
        self.writes += 1;
        commands.push(Command::Write {
            write: self.writes,
            document,
            over: known.object,
        });
        self.writing = Some(Writing {
            write: self.writes,
            edits,
            laid,
            flight: Flight::Out,
            is_overtaken: false,
        });
    }

    fn written(&mut self, write: u64, written: Written, commands: &mut Vec<Command>) {
        let ours = self.writing.as_mut();
        let Some(writing) = ours.filter(|writing| writing.write == write) else {
            return;
        };
        writing.flight = match written {
            Written::Landed => Flight::Landed,
            Written::Refused(why) => Flight::Refused(why),
            Written::Overtaken | Written::Lost => Flight::Lost,
            Written::Unknown => Flight::Unknown,
            Written::Unsent(why) => {
                writing.flight = Flight::Unsent(why);
                return;
            }
        };
        self.read(commands);
    }

    fn again(&mut self, commands: &mut Vec<Command>) {
        let writing = self.writing.as_mut();
        let unsent = writing.filter(|writing| {
            let flight = &writing.flight;
            matches!(flight, Flight::Unsent(_) | Flight::Unknown | Flight::Adrift)
        });
        let is_unsent = unsent.is_some();
        if let Some(writing) = unsent {
            writing.flight = Flight::Lost;
        }
        if is_unsent || self.unread.is_some() || self.adrift().is_some() {
            if self.is_never_read() {
                self.holding = Holding::Unasked;
            }
            self.read(commands);
        }
    }
}

#[cfg(test)]
mod tests;
