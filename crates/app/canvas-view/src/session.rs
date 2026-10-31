//! One page socket served as a Grida room: each input (a client message, a read, a submit's
//! answer, a block that changed the program) moves the session and returns the commands to run.
use std::collections::VecDeque;

use ::canvas::Entry;

use crate::protocol::{Diff, Inbound, Outbound, Verdict};

#[derive(Debug, PartialEq)]
pub enum Input {
    Message(Inbound),
    Clock(u64),
    Entries(Vec<Entry>),
    /// The node took the push's frame: `frame` names it in the block that carries it, and `until`
    /// is the last height a block may.
    Pushed {
        frame: [u8; 32],
        until: u64,
    },
    /// Nothing was pooled: the push never left.
    Refused,
    ReadFailed,
    /// A block that wrote the program.
    Changed {
        height: u64,
    },
    /// A finalized block, whatever it wrote: how a quiet room still learns the chain moved.
    Head {
        height: u64,
    },
    /// Where the pushed frame stands, as `chain.tx` finds it: in no block yet, or in one with
    /// its outcome.
    Located(Option<Landing>),
    LocateFailed,
}

/// A located frame's outcome: the program stored the diff under `clock`, or refused it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Landing {
    Applied { clock: u64 },
    Rejected,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Send(Outbound),
    AskClock,
    AskSince(u64),
    Submit(String),
    Locate([u8; 32]),
    Close,
    Dropped(u64),
}

#[derive(Clone, Debug, PartialEq)]
struct Push {
    client_clock: u64,
    diff: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Pending {
    push: Push,
    frame: [u8; 32],
    until: u64,
}

#[derive(Debug, PartialEq)]
enum Stage {
    Opened,
    Joining {
        last: u64,
    },
    Idle,
    Reading,
    Pushing(Push),
    /// The frame is pooled, not yet found in a block: the next block looks for it.
    Awaiting(Pending),
    /// A lookup of the frame is out, asked once the chain had reached `asked_at`: only an absence
    /// read past `until` lapses the push, never one a newer head arrived after.
    Locating {
        pending: Pending,
        asked_at: u64,
    },
    /// The frame landed at `clock`: the log up to it is read, and the push acknowledged there.
    Landed {
        pending: Pending,
        clock: u64,
    },
    Checking {
        pending: Pending,
        clock: u64,
    },
}

enum Join {
    Fresh,
    Whole { clock: u64 },
    Reset { clock: u64 },
    From { last: u64, clock: u64 },
}

impl Join {
    fn of(last: u64, clock: u64) -> Join {
        let empty_room = clock == 0;
        let knows_nothing_here = last == 0;
        let ahead_of_the_room = last > clock;
        match (empty_room, knows_nothing_here, ahead_of_the_room) {
            (true, _, _) => Join::Fresh,
            (false, true, _) => Join::Whole { clock },
            (false, false, true) => Join::Reset { clock },
            (false, false, false) => Join::From { last, clock },
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct Session {
    room: String,
    known: u64,
    height: u64,
    stage: Stage,
    waiting: VecDeque<Push>,
    behind: bool,
}

impl Session {
    pub fn new(room: String) -> Session {
        Session {
            room,
            known: 0,
            height: 0,
            stage: Stage::Opened,
            waiting: VecDeque::new(),
            behind: false,
        }
    }

    pub fn room(&self) -> &str {
        &self.room
    }

    pub fn step(&mut self, input: Input) -> Vec<Command> {
        match input {
            Input::Message(message) => self.heard(message),
            Input::Clock(clock) => self.clocked(clock),
            Input::Entries(entries) => self.read(entries),
            Input::Pushed { frame, until } => self.pushed(frame, until),
            Input::Refused => self.refused(),
            Input::ReadFailed => self.unread(),
            Input::Changed { height } => self.changed(height),
            Input::Head { height } => self.headed(height),
            Input::Located(landing) => self.located(landing),
            Input::LocateFailed => self.unlocated(),
        }
    }

    fn heard(&mut self, message: Inbound) -> Vec<Command> {
        match message {
            Inbound::Connect { last_clock } => self.connect(last_clock),
            Inbound::Push { client_clock, diff } => self.queue(client_clock, diff),
            Inbound::Ping => vec![Command::Send(Outbound::Pong)],
            Inbound::PresenceUpdate | Inbound::Other => Vec::new(),
        }
    }

    fn connect(&mut self, last: u64) -> Vec<Command> {
        let Stage::Opened = self.stage else {
            let said = Outbound::error("already_connected", "This socket already connected.");
            return vec![Command::Send(said)];
        };
        self.stage = Stage::Joining { last };
        vec![Command::AskClock]
    }

    fn queue(&mut self, client_clock: u64, diff: Diff) -> Vec<Command> {
        self.waiting.push_back(Push {
            client_clock,
            diff: diff.text().to_owned(),
        });
        self.next()
    }

    fn clocked(&mut self, clock: u64) -> Vec<Command> {
        let Stage::Joining { last } = self.stage else {
            return Vec::new();
        };
        let (said, known, behind) = match Join::of(last, clock) {
            Join::Fresh => (Outbound::connected(0), 0, false),
            Join::Whole { clock } => (Outbound::connected(clock), 0, true),
            Join::Reset { clock } => (Outbound::emptied(clock), 0, true),
            Join::From { last, clock } => (Outbound::connected(last), last, last < clock),
        };
        self.known = known;
        self.behind = self.behind || behind;
        self.stage = Stage::Idle;
        let mut commands = vec![Command::Send(said)];
        commands.extend(self.next());
        commands
    }

    fn next(&mut self) -> Vec<Command> {
        let Stage::Idle = self.stage else {
            return Vec::new();
        };
        if let Some(push) = self.waiting.pop_front() {
            let diff = push.diff.clone();
            self.stage = Stage::Pushing(push);
            return vec![Command::Submit(diff)];
        }
        if !self.behind {
            return Vec::new();
        }
        self.behind = false;
        self.stage = Stage::Reading;
        vec![Command::AskSince(self.known)]
    }

    // A push is settled by its own frame, never by the text in the log: another writer may push
    // the very same diff, and a preconfirmed answer is a prediction. Until a block carries the
    // frame (or its last height passes) nothing more is read for this socket, so its own diff is
    // never sent back to it as a patch.
    fn pushed(&mut self, frame: [u8; 32], until: u64) -> Vec<Command> {
        let Stage::Pushing(push) = &self.stage else {
            return Vec::new();
        };
        self.stage = Stage::Awaiting(Pending {
            push: push.clone(),
            frame,
            until,
        });
        Vec::new()
    }

    fn refused(&mut self) -> Vec<Command> {
        let Stage::Pushing(push) = &self.stage else {
            return Vec::new();
        };
        let client_clock = push.client_clock;
        self.stage = Stage::Idle;
        let mut commands = vec![self.verdict(client_clock, self.known, Verdict::Discard)];
        commands.extend(self.next());
        commands
    }

    fn moved(&mut self, height: u64) -> Vec<Command> {
        self.height = self.height.max(height);
        match &self.stage {
            Stage::Awaiting(pending) => {
                let pending = pending.clone();
                let frame = pending.frame;
                self.stage = Stage::Locating {
                    pending,
                    asked_at: self.height,
                };
                vec![Command::Locate(frame)]
            }
            Stage::Landed { pending, clock } => {
                let (pending, clock) = (pending.clone(), *clock);
                self.stage = Stage::Checking { pending, clock };
                vec![Command::AskSince(self.known)]
            }
            _ => Vec::new(),
        }
    }

    fn headed(&mut self, height: u64) -> Vec<Command> {
        self.moved(height)
    }

    fn changed(&mut self, height: u64) -> Vec<Command> {
        let commands = self.moved(height);
        if !commands.is_empty() {
            self.behind = true;
            return commands;
        }
        self.behind = true;
        self.next()
    }

    fn located(&mut self, landing: Option<Landing>) -> Vec<Command> {
        let Stage::Locating { pending, asked_at } = &self.stage else {
            return Vec::new();
        };
        let (pending, asked_at) = (pending.clone(), *asked_at);
        let lapsed = asked_at > pending.until;
        match (landing, lapsed) {
            (Some(Landing::Applied { clock }), _) => {
                self.stage = Stage::Checking { pending, clock };
                vec![Command::AskSince(self.known)]
            }
            (Some(Landing::Rejected), _) | (None, true) => self.discard(pending),
            // An absence read before a newer head says nothing of the blocks since: ask again.
            (None, false) if self.height > asked_at => {
                let frame = pending.frame;
                self.stage = Stage::Locating {
                    pending,
                    asked_at: self.height,
                };
                vec![Command::Locate(frame)]
            }
            (None, false) => {
                self.stage = Stage::Awaiting(pending);
                Vec::new()
            }
        }
    }

    fn unlocated(&mut self) -> Vec<Command> {
        if let Stage::Locating { pending, .. } = &self.stage {
            self.stage = Stage::Awaiting(pending.clone());
        }
        Vec::new()
    }

    fn discard(&mut self, pending: Pending) -> Vec<Command> {
        let client_clock = pending.push.client_clock;
        self.stage = Stage::Idle;
        self.behind = true;
        let mut commands = vec![self.verdict(client_clock, self.known, Verdict::Discard)];
        commands.extend(self.next());
        commands
    }

    fn read(&mut self, entries: Vec<Entry>) -> Vec<Command> {
        match &self.stage {
            Stage::Reading => self.caught_up(entries),
            Stage::Checking { pending, clock } => {
                let (pending, clock) = (pending.clone(), *clock);
                self.checked(entries, pending, clock)
            }
            Stage::Opened
            | Stage::Joining { .. }
            | Stage::Idle
            | Stage::Pushing(_)
            | Stage::Awaiting(_)
            | Stage::Locating { .. }
            | Stage::Landed { .. } => Vec::new(),
        }
    }

    fn fresh(&self, entries: Vec<Entry>) -> Vec<Entry> {
        let known = self.known;
        entries
            .into_iter()
            .filter(|entry| entry.clock > known)
            .collect()
    }

    fn caught_up(&mut self, entries: Vec<Entry>) -> Vec<Command> {
        let mut commands: Vec<Command> = self
            .fresh(entries)
            .into_iter()
            .map(|entry| self.patch(entry))
            .collect();
        self.stage = Stage::Idle;
        commands.extend(self.next());
        commands
    }

    // The log up to the push's own clock goes out in order: every other writer's diff as a
    // patch, and at that clock the acknowledgement instead of a patch. A read that doesn't reach
    // the clock yet (a node behind the block that located the frame) is read again next block.
    fn checked(&mut self, entries: Vec<Entry>, pending: Pending, clock: u64) -> Vec<Command> {
        let mut commands = Vec::new();
        let mut acked = false;
        let fresh = self.fresh(entries);
        let beyond = fresh.iter().any(|entry| entry.clock > clock);
        for entry in fresh {
            if entry.clock > clock {
                break;
            }
            if entry.clock == clock {
                self.known = clock;
                acked = true;
                commands.push(self.verdict(pending.push.client_clock, clock, Verdict::Commit));
                break;
            }
            commands.push(self.patch(entry));
        }
        if !acked {
            self.stage = Stage::Landed { pending, clock };
            return commands;
        }
        self.stage = Stage::Idle;
        self.behind = self.behind || beyond;
        commands.extend(self.next());
        commands
    }

    fn patch(&mut self, entry: Entry) -> Command {
        self.known = entry.clock;
        let clock = entry.clock;
        let Some(diff) = Diff::parse(entry.diff) else {
            return Command::Dropped(clock);
        };
        Command::Send(Outbound::Patch {
            server_clock: clock,
            diff,
        })
    }

    fn verdict(&self, client_clock: u64, server_clock: u64, result: Verdict) -> Command {
        Command::Send(Outbound::PushOk {
            server_clock,
            client_clock,
            result,
        })
    }

    fn unread(&mut self) -> Vec<Command> {
        match &self.stage {
            Stage::Joining { .. } => self.join_failed(),
            Stage::Reading => {
                self.stage = Stage::Idle;
                self.behind = true;
                Vec::new()
            }
            Stage::Checking { pending, clock } => {
                let (pending, clock) = (pending.clone(), *clock);
                self.stage = Stage::Landed { pending, clock };
                Vec::new()
            }
            Stage::Opened
            | Stage::Idle
            | Stage::Pushing(_)
            | Stage::Awaiting(_)
            | Stage::Locating { .. }
            | Stage::Landed { .. } => Vec::new(),
        }
    }

    fn join_failed(&mut self) -> Vec<Command> {
        self.stage = Stage::Opened;
        let said = Outbound::error("unavailable", "The room could not be read.");
        vec![Command::Send(said), Command::Close]
    }
}

#[cfg(test)]
mod tests;
