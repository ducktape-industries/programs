//! Voice: a person talks to an agent through the voice program's model, the app's own microphone
//! and speaker on a WebRTC call (`voice.*`); each piece of work the model hands over goes to the
//! agent in the call's chat thread, and the agent's reply comes back spoken.
use chat::{MsgRow, PageRequest, Principal};
use serde::{Deserialize, Serialize};
use view::methods::{
    HostRandom, HostRoute, HostSession, Session as HostSessionInfo, Submitted, VoiceAnswer,
    VoiceAnswerOffer, VoiceConnect, VoiceItem, VoiceMute, VoiceMuting, VoiceOpen, VoiceSend,
    VoiceSendEvent,
};
use view::prelude::*;
use voice::{Standing, Voice as VoiceProgram};

mod notifier;
pub mod talk;
#[cfg(test)]
mod tests;
mod ui;

pub use notifier::VoiceNotices;
#[cfg(feature = "notifier")]
view::export_notifier!(VoiceNotices);

use talk::{Heard, Talk};

#[cfg(not(feature = "notifier"))]
export_view!(Voice);

pub const CHANNEL: &str = "oai-events";
pub const REPLIES_PAGE: u64 = 50;
pub const ROOMS_PAGE: u64 = 100;

/// Where the call stands, as the person sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Idle,
    Offering,
    Connecting,
    Live,
    Ended(String),
}

#[derive(Default, Serialize, Deserialize)]
pub struct Voice {
    pub account: Option<u64>,
    pub room: Option<String>,
    pub rooms: Vec<String>,
    pub answers: Option<String>,
    pub stage: Stage,
    pub talk: Talk,
    pub muted: bool,
    pub session: Option<String>,
    pub microphone: Option<String>,
    call: u64,
    answered: bool,
    root: Option<u64>,
    seen: u64,
    unposted: Vec<talk::Delegation>,
    #[serde(skip)]
    connection: Option<Task<()>>,
}

impl View for Voice {
    const NAME: &'static str = "Voice";
    const DESCRIPTION: &'static str = "Talk to an agent by voice: the voice model answers what it can and hands the rest to the agent, whose reply it speaks.";
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Voice,
    ];
    const MIN_WINDOW_WIDTH: view::Rems = view::design::rem(300.);

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(session) => view.signed_in(session, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |view, route, cx| match route {
            Ok(route) => view.routed(&route, cx),
            Err(refusal) => cx.log_refused("the route", &refusal),
        })
        .detach();
        cx.follow::<Changes<VoiceProgram>>((), |view, change, cx| match change {
            Ok(_) => view.read_session(cx),
            Err(refusal) => cx.log_refused("voice's changes", &refusal),
        })
        .detach();
        cx.follow::<Changes<chat::Chat>>((), |view, change, cx| match change {
            Ok(change) => {
                let touched = view.thread_ask().is_some_and(|ask| {
                    change.is_none_or(|change| change.touches::<chat::Chat, _>(&ask))
                });
                if touched {
                    view.read_replies(cx);
                }
            }
            Err(refusal) => cx.log_refused("chat's changes", &refusal),
        })
        .detach();
    }
}

pub fn route_parts(route: &str) -> (Option<String>, Option<String>) {
    let mut parts = route.split('/').filter(|part| !part.is_empty());
    let room = parts.next().map(str::to_owned);
    let ring = parts.next().map(str::to_owned);
    (room, ring)
}

pub fn agent_of(room: &str, me: u64) -> Option<u64> {
    let rest = room.strip_prefix("dm-")?;
    let (low, high) = rest.split_once('-')?;
    let (low, high): (u64, u64) = (low.parse().ok()?, high.parse().ok()?);
    let other = if low == me { high } else { low };
    let mine = [low, high].contains(&me);
    mine.then_some(other)
}

impl Voice {
    fn signed_in(&mut self, session: HostSessionInfo, cx: &mut Context<Self>) {
        self.account = session.account;
        self.read_rooms(cx);
        cx.notify();
    }

    fn read_rooms(&mut self, cx: &mut Context<Self>) {
        let Some(me) = self.account else {
            return;
        };
        let host = cx.host();
        let reading = async move {
            let mut rooms = Vec::new();
            let mut after = None;
            loop {
                let asked = chat::ask::PostedIn {
                    account: me,
                    page: PageRequest {
                        after,
                        limit: Some(ROOMS_PAGE),
                    },
                };
                let read = host.query(asked).await?;
                rooms.extend(read.items);
                let Some(next) = read.next else {
                    return Ok(rooms);
                };
                after = Some(next);
            }
        };
        cx.land(
            reading,
            move |view, rooms: Result<Vec<String>, Error>, cx| match rooms {
                Ok(rooms) => {
                    view.rooms = rooms
                        .into_iter()
                        .filter(|room| agent_of(room, me).is_some())
                        .collect();
                    cx.notify();
                }
                Err(refusal) => cx.log_refused("the rooms you write in", &refusal),
            },
        )
        .detach();
    }

    pub(crate) fn choose(&mut self, room: String, cx: &mut Context<Self>) {
        self.room = Some(room);
        self.answers = None;
        cx.notify();
    }

    fn routed(&mut self, route: &str, cx: &mut Context<Self>) {
        let (room, ring) = route_parts(route);
        if room.is_some() {
            self.room = room;
            self.answers = ring;
        }
        cx.notify();
    }

    pub fn agent(&self) -> Option<u64> {
        let me = self.account?;
        agent_of(self.room.as_deref()?, me)
    }

    pub(crate) fn start(&mut self, cx: &mut Context<Self>) {
        let ready = matches!(self.stage, Stage::Idle | Stage::Ended(_));
        if !ready {
            return;
        }
        self.call += 1;
        self.talk = Talk::default();
        self.session = None;
        self.microphone = None;
        self.answered = false;
        self.root = None;
        self.seen = 0;
        self.unposted.clear();
        self.muted = false;
        self.stage = Stage::Offering;
        let call = self.call;
        let open = VoiceOpen {
            call,
            input: None,
            output: None,
            channel: CHANNEL.to_owned(),
        };
        self.connection = Some(cx.follow::<VoiceConnect>(open, move |view, item, cx| {
            if view.call == call {
                view.heard(item, cx);
            }
        }));
        cx.notify();
    }

    fn heard(&mut self, item: Result<VoiceItem, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(VoiceItem::Offer { sdp }) => self.offered(sdp, cx),
            Ok(VoiceItem::Connected) => {
                self.stage = Stage::Live;
                self.post_root(cx);
            }
            Ok(VoiceItem::Event(event)) => self.event(&event, cx),
            Ok(VoiceItem::Microphone { problem }) => self.microphone = Some(problem),
            Ok(VoiceItem::Closed { reason }) => self.ended(reason, cx),
            Err(refusal) => self.ended(sentence(&refusal), cx),
        }
        cx.notify();
    }

    fn offered(&mut self, offer: String, cx: &mut Context<Self>) {
        let (Some(me), Some(room), Some(with)) = (self.account, self.room.clone(), self.agent())
        else {
            return self.ended("there is no agent to call in this room".to_owned(), cx);
        };
        let answers = self.answers.clone();
        let host = cx.host();
        let opening = async move {
            let random = host.ask::<HostRandom>(8).await?;
            let session = format!("{me}.{}", hex(&random));
            let open = voice::Op::Open {
                session: session.clone(),
                room,
                with,
                offer,
                answers,
            };
            applied(host.ask::<Submit<VoiceProgram>>(open).await)?;
            Ok(session)
        };
        let call = self.call;
        cx.land(opening, move |view, opened, cx| match opened {
            Ok(session) if !view.on(call) => {
                let close = cx
                    .host()
                    .ask::<Submit<VoiceProgram>>(voice::Op::Close { session });
                cx.land(close, |_, _, _| {}).detach();
            }
            Ok(session) => {
                view.session = Some(session);
                view.stage = Stage::Connecting;
                view.read_session(cx);
                cx.notify();
            }
            Err(refusal) => {
                if view.on(call) {
                    view.ended(sentence(&refusal), cx);
                }
            }
        })
        .detach();
    }

    fn on(&self, call: u64) -> bool {
        let ongoing = !matches!(self.stage, Stage::Idle | Stage::Ended(_));
        ongoing && self.call == call
    }

    fn read_session(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.session.clone() else {
            return;
        };
        let reading = cx.host().query(voice::ask::Session { id });
        let call = self.call;
        cx.land(reading, move |view, row, cx| match row {
            Ok(Some(row)) => {
                if view.on(call) {
                    view.session_stands(row.standing, cx);
                }
            }
            Ok(None) => {}
            Err(refusal) => cx.log_refused("the voice session", &refusal),
        })
        .detach();
    }

    fn session_stands(&mut self, standing: Standing, cx: &mut Context<Self>) {
        match standing {
            Standing::Connecting => {}
            Standing::Open { answer, .. } => self.answer(answer, cx),
            Standing::Refused { reason } => self.ended(reason, cx),
            Standing::Closed { .. } => self.ended("the call was closed".to_owned(), cx),
        }
    }

    fn answer(&mut self, sdp: String, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        cx.notify();
        let answering = cx.host().ask::<VoiceAnswerOffer>(VoiceAnswer {
            call: self.call,
            sdp,
        });
        let call = self.call;
        cx.land(answering, move |view, answered, cx| {
            let refused_on_this_call = answered.is_err() && view.on(call);
            if let (Err(refusal), true) = (answered, refused_on_this_call) {
                view.ended(sentence(&refusal), cx);
            }
        })
        .detach();
    }

    fn event(&mut self, event: &str, cx: &mut Context<Self>) {
        match self.talk.heard(event) {
            Heard::Nothing => {}
            Heard::Delegated(delegation) => {
                self.unposted.push(delegation);
                self.post_delegations(cx);
            }
            Heard::Closed(reason) => self.ended(reason, cx),
            Heard::Refused(why) => cx
                .host()
                .log(format!("Voice: the voice model refused: {why}")),
        }
    }

    fn post_root(&mut self, cx: &mut Context<Self>) {
        let (Some(room), Some(session)) = (self.room.clone(), self.session.clone()) else {
            return;
        };
        let message_id = format!("voice-{session}");
        let post = chat::Op::Post {
            channel_id: room,
            message_id: message_id.clone(),
            text: format!("🎙️ Voice call `{session}`"),
            thread: None,
        };
        let host = cx.host();
        let posting = async move {
            applied(host.ask::<Submit<chat::Chat>>(post).await)?;
            let row = host.query(chat::ask::MessageById { message_id }).await?;
            Ok(row.map(|row| row.seq))
        };
        let call = self.call;
        cx.land(posting, move |view, root, cx| match root {
            Ok(Some(_)) if !view.on(call) => {}
            Ok(Some(root)) => {
                view.root = Some(root);
                view.seen = root;
                view.post_delegations(cx);
                cx.notify();
            }
            Ok(None) => {}
            Err(refusal) => cx.log_refused("the call's thread", &refusal),
        })
        .detach();
    }

    fn post_delegations(&mut self, cx: &mut Context<Self>) {
        let (Some(room), Some(root), Some(session)) =
            (self.room.clone(), self.root, self.session.clone())
        else {
            return;
        };
        for delegation in std::mem::take(&mut self.unposted) {
            let post = chat::Op::Post {
                channel_id: room.clone(),
                message_id: format!("voice-{session}-{}", delegation.id),
                text: talk::post(&delegation, &session),
                thread: Some(root),
            };
            let posting = cx.host().ask::<Submit<chat::Chat>>(post);
            cx.land(posting, |_, posted, cx| {
                if let Err(refusal) = applied(posted) {
                    cx.log_refused("posting the ask", &refusal);
                }
            })
            .detach();
        }
    }

    fn thread_ask(&self) -> Option<chat::ask::Thread> {
        let live = self.stage == Stage::Live;
        let (Some(room), Some(root), Some(me), true) =
            (self.room.clone(), self.root, self.account, live)
        else {
            return None;
        };
        Some(chat::ask::Thread {
            channel_id: room,
            root_seq: root,
            viewer: vec![Principal::Account(me)],
            page: PageRequest {
                after: None,
                limit: Some(REPLIES_PAGE),
            },
        })
    }

    fn read_replies(&mut self, cx: &mut Context<Self>) {
        let (Some(first), Some(agent)) = (self.thread_ask(), self.agent()) else {
            return;
        };
        let host = cx.host();
        let reading = async move {
            let mut replies = Vec::new();
            let mut page = first.page.clone();
            loop {
                let ask = chat::ask::Thread {
                    channel_id: first.channel_id.clone(),
                    root_seq: first.root_seq,
                    viewer: first.viewer.clone(),
                    page: page.clone(),
                };
                let (_, read) = host.query(ask).await?;
                replies.extend(read.items);
                let Some(next) = read.next else {
                    return Ok(replies);
                };
                page.after = Some(next);
            }
        };
        let call = self.call;
        cx.land(
            reading,
            move |view, replies: Result<Vec<MsgRow>, Error>, cx| match replies {
                Ok(_) if !view.on(call) => {}
                Ok(replies) => view.replied(replies, agent, cx),
                Err(refusal) => cx.log_refused("the call's thread", &refusal),
            },
        )
        .detach();
    }

    fn replied(&mut self, replies: Vec<MsgRow>, agent: u64, cx: &mut Context<Self>) {
        let seen = self.seen;
        let from_the_agent: Vec<MsgRow> = replies
            .into_iter()
            .filter(|row| row.seq > seen)
            .filter(|row| row.author == Principal::Account(agent))
            .filter(|row| !row.deleted)
            .collect();
        for row in from_the_agent {
            self.seen = row.seq;
            let spoken = first_block(&row).unwrap_or_else(|| talk::first_paragraph(&row.text));
            for event in self.talk.replied(&spoken) {
                let sending = cx.host().ask::<VoiceSendEvent>(VoiceSend {
                    call: self.call,
                    event,
                });
                cx.land(sending, |_, sent, cx| {
                    if let Err(refusal) = sent {
                        cx.log_refused("speaking the reply", &refusal);
                    }
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub(crate) fn mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        cx.host().notify::<VoiceMuting>(VoiceMute {
            call: self.call,
            muted: self.muted,
        });
        cx.notify();
    }

    pub(crate) fn hang_up(&mut self, cx: &mut Context<Self>) {
        self.ended("you hung up".to_owned(), cx);
    }

    fn ended(&mut self, reason: String, cx: &mut Context<Self>) {
        let ending = !matches!(self.stage, Stage::Idle | Stage::Ended(_));
        if !ending {
            return;
        }
        self.stage = Stage::Ended(reason);
        self.connection = None;
        if let Some(session) = self.session.clone() {
            let close = cx
                .host()
                .ask::<Submit<VoiceProgram>>(voice::Op::Close { session });
            cx.land(close, |_, _, _| {}).detach();
        }
        cx.notify();
    }
}

fn first_block(row: &MsgRow) -> Option<String> {
    row.blocks.iter().find_map(|block| match block {
        chat::Block::Paragraph(spans) => {
            let text: String = spans.iter().map(|span| span.text.as_str()).collect();
            let said = !text.trim().is_empty();
            said.then(|| text.trim().to_owned())
        }
        _ => None,
    })
}

fn applied(submitted: Result<Submitted, Error>) -> Result<(), Error> {
    match submitted? {
        Submitted::Applied { .. } | Submitted::InDoubt { .. } => Ok(()),
        Submitted::Refused { refusal, .. } => Err(refusal),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn sentence(refusal: &Error) -> String {
    refusal.to_string()
}
