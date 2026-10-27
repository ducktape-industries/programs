//! Canvas: Grida's editor as a web page, whose room sockets this view serves as Grida's room
//! server over the `canvas` program, one session per socket.
mod protocol;
mod session;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use view::methods::Submitted;
use view::prelude::*;

use crate::protocol::Outbound;
use crate::session::{Command, Input, Landing, Session};

pub const ROOM: &str = "main";
pub const ROOMS: &str = "wss://live.grida.co/room/";

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    #[serde(skip)]
    page: WebHandle,
    #[serde(skip)]
    sessions: BTreeMap<u32, Session>,
    #[serde(skip)]
    work: BTreeMap<u32, Task<()>>,
}

impl View for Canvas {
    const NAME: &'static str = "Canvas";
    const DESCRIPTION: &'static str =
        "A shared Grida canvas, its edits kept by the canvas program.";
    const CAPABILITIES: &'static [Capability] = &[
        // the heads: a push's frame is looked for each block, a quiet room's too
        Capability::Chain,
        Capability::Web,
        Capability::Program,
        Capability::Op,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(480.);

    fn attach(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<Changes<::canvas::Canvas>>((), |view, change, cx| match change {
            Ok(Some(change)) => view.changed(change.height, cx),
            Ok(None) => view.changed(0, cx),
            Err(refusal) => cx.log_refused("the changes", &refusal),
        })
        .detach();
        cx.follow::<ChainHeads>((), |view, head, cx| match head {
            Ok(head) => view.headed(head.height, cx),
            Err(refusal) => cx.log_refused("the chain's heads", &refusal),
        })
        .detach();
    }
}

impl Render for Canvas {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        web("grida", format!("https://grida.co/canvas?room={ROOM}"))
            .track(&self.page)
            .serves(
                [ROOMS],
                cx.listener(|view: &mut Canvas, socket: &PageSocket, _, cx| {
                    view.socket(socket, cx)
                }),
            )
            .size_full()
    }
}

pub fn room_of(url: &str) -> Option<String> {
    let tail = url.strip_prefix(ROOMS)?;
    let room = tail.split(['?', '#']).next()?.trim_end_matches('/');
    let named = !room.is_empty();
    named.then(|| room.to_owned())
}

impl Canvas {
    fn socket(&mut self, socket: &PageSocket, cx: &mut Context<Self>) {
        match &socket.event {
            SocketEvent::Opened { url } => self.opened(socket.socket, url, cx),
            SocketEvent::Text(text) => self.heard(socket.socket, text, cx),
            SocketEvent::Closed => self.closed(socket.socket),
        }
    }

    fn opened(&mut self, socket: u32, url: &str, cx: &mut Context<Self>) {
        let Some(room) = room_of(url) else {
            self.page.close(socket);
            cx.notify();
            return;
        };
        self.page.accept(socket);
        self.sessions.insert(socket, Session::new(room));
        cx.notify();
    }

    fn heard(&mut self, socket: u32, text: &str, cx: &mut Context<Self>) {
        if !self.sessions.contains_key(&socket) {
            self.page.close(socket);
            cx.notify();
            return;
        }
        match protocol::parse(text) {
            Ok(message) => self.step(socket, Input::Message(message), cx),
            Err(_) => {
                let said = Outbound::error("invalid_message", "The message did not parse.");
                self.run(socket, vec![Command::Send(said)], cx);
            }
        }
    }

    fn closed(&mut self, socket: u32) {
        self.sessions.remove(&socket);
        self.work.remove(&socket);
    }

    fn changed(&mut self, height: u64, cx: &mut Context<Self>) {
        let sockets: Vec<u32> = self.sessions.keys().copied().collect();
        for socket in sockets {
            self.step(socket, Input::Changed { height }, cx);
        }
    }

    fn headed(&mut self, height: u64, cx: &mut Context<Self>) {
        let sockets: Vec<u32> = self.sessions.keys().copied().collect();
        for socket in sockets {
            self.step(socket, Input::Head { height }, cx);
        }
    }

    fn step(&mut self, socket: u32, input: Input, cx: &mut Context<Self>) {
        let Some(session) = self.sessions.get_mut(&socket) else {
            return;
        };
        let commands = session.step(input);
        self.run(socket, commands, cx);
    }

    fn run(&mut self, socket: u32, commands: Vec<Command>, cx: &mut Context<Self>) {
        for command in commands {
            match command {
                Command::Send(message) => self.send(socket, &message, cx),
                Command::AskClock => self.ask_clock(socket, cx),
                Command::AskSince(after) => self.ask_since(socket, after, cx),
                Command::Submit(diff) => self.submit(socket, diff, cx),
                Command::Locate(frame) => self.locate(socket, frame, cx),
                Command::Close => self.close(socket),
                Command::Dropped(clock) => self.dropped(socket, clock, cx),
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

    fn dropped(&mut self, socket: u32, clock: u64, cx: &mut Context<Self>) {
        cx.host().log(format!(
            "Canvas: socket {socket}: diff {clock} is no JSON, not sent"
        ));
    }

    fn close(&mut self, socket: u32) {
        self.page.close(socket);
        self.closed(socket);
    }

    fn room(&self, socket: u32) -> Option<String> {
        self.sessions
            .get(&socket)
            .map(|session| session.room().to_owned())
    }

    fn ask_clock(&mut self, socket: u32, cx: &mut Context<Self>) {
        let Some(room) = self.room(socket) else {
            return;
        };
        let read = cx.host().query(::canvas::ask::Clock { room });
        let task = cx.land(read, move |view: &mut Canvas, answer, cx| {
            let input = match answer {
                Ok(clock) => Input::Clock(clock),
                Err(refusal) => {
                    cx.log_refused("the room's clock", &refusal);
                    Input::ReadFailed
                }
            };
            view.step(socket, input, cx);
        });
        self.work.insert(socket, task);
    }

    fn ask_since(&mut self, socket: u32, after: u64, cx: &mut Context<Self>) {
        let Some(room) = self.room(socket) else {
            return;
        };
        let read = cx.host().query(::canvas::ask::Since { room, after });
        let task = cx.land(read, move |view: &mut Canvas, answer, cx| {
            let input = match answer {
                Ok(entries) => Input::Entries(entries),
                Err(refusal) => {
                    cx.log_refused("the room's diffs", &refusal);
                    Input::ReadFailed
                }
            };
            view.step(socket, input, cx);
        });
        self.work.insert(socket, task);
    }

    fn submit(&mut self, socket: u32, diff: String, cx: &mut Context<Self>) {
        let Some(room) = self.room(socket) else {
            return;
        };
        let push = cx
            .host()
            .ask::<Submit<::canvas::Canvas>>(::canvas::Op::Push { room, diff });
        let task = cx.land(push, move |view: &mut Canvas, answer, cx| {
            let input = pushed(answer);
            view.step(socket, input, cx);
        });
        self.work.insert(socket, task);
    }

    fn locate(&mut self, socket: u32, frame: [u8; 32], cx: &mut Context<Self>) {
        let ask = TxAsk {
            tx: TxRef::Hash(frame),
            most: 0,
        };
        let read = cx.host().ask::<ChainTx>(ask);
        let task = cx.land(read, move |view: &mut Canvas, answer, cx| {
            let input = match answer {
                Ok(located) => located_input(located),
                Err(refusal) => {
                    cx.log_refused("the push's frame", &refusal);
                    Input::LocateFailed
                }
            };
            view.step(socket, input, cx);
        });
        self.work.insert(socket, task);
    }
}

// Every arm names the frame: a predicted refusal may still land, a predicted application may
// still drop, and an answer that went missing may have been pooled. Only `Err` is final: nothing
// left.
fn pushed(answer: Result<Submitted, Error>) -> Input {
    match answer {
        Ok(
            Submitted::Applied { frame, until, .. }
            | Submitted::Refused { frame, until, .. }
            | Submitted::InDoubt { frame, until },
        ) => Input::Pushed { frame, until },
        Err(_) => Input::Refused,
    }
}

/// A located frame's outcome from its receipt: the canvas program's own run, the clock it
/// returned. A receipt it can't read (none kept, an output that isn't a clock) leaves the frame to
/// be looked for again.
fn located_input(located: Option<Located>) -> Input {
    let Some(located) = located else {
        return Input::Located(None);
    };
    let Some(receipt) = located.tx.receipt else {
        return Input::LocateFailed;
    };
    let ours = std::iter::once(&receipt)
        .chain(receipt.nested.iter())
        .find(|receipt| receipt.program == ::canvas::PROGRAM)
        .unwrap_or(&receipt);
    match &ours.outcome {
        Outcome::Applied { output } => match borsh::from_slice::<u64>(output) {
            Ok(clock) => Input::Located(Some(Landing::Applied { clock })),
            Err(_) => Input::LocateFailed,
        },
        Outcome::Rejected(_) => Input::Located(Some(Landing::Rejected)),
    }
}

export_view!(Canvas);

#[cfg(test)]
mod tests;
