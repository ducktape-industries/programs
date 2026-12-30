//! One call, made at Talk and let go whole at the next: whom it is with, how far it is, where it is
//! written, what was said on it and what it still owes its thread. It reads nothing of what the
//! screen has picked since.
use std::collections::BTreeSet;
use std::rc::Rc;

use abi::open::Open;
use agents_trait::{Followed, LiveFeed, Now, PostFate, PostHeld, Which, Work};
use messaging_trait::{Address, Block, Message, PageRequest, Principal, Said};
use serde::{Deserialize, Serialize};
use speech_contract::{Contract as SpeechProgram, Standing};
use view::Ended;
use view::accounts::Names;
use view::live::{DEFAULT_PRIORITY, Track};
use view::methods::{
    AudioDevice, AudioKind, FrameAsking, FrameTell, HostRandom, Interface, LiveMode, LivePublish,
    LiveTrack, MicrophoneDevices, OpAllow, Publishing, ReadPlace, TellShown, Unseen, VoiceAccept,
    VoiceAcceptAnswer, VoiceConnect, VoiceFarewell, VoiceFarewellEvent, VoiceItem, VoiceJoin,
    VoiceJoinRoom, VoiceMute, VoiceMuting, VoiceOpen, VoiceOutput, VoiceOutputRoute, VoiceSeal,
    VoiceSealOffer, VoiceSealed, VoiceSend, VoiceSendEvent,
};
use view::prelude::*;
use voice_agents_trait::Lent;
use voice_agents_trait::words::Fragment;
use working_view::{Doing, Hears, Turns};

use crate::talk::{self, Heard, Moment, Talk};
use crate::{Language, called, failed, log, refused, why_not};

pub const CHANNEL: &str = "oai-events";
pub const REPLIES_PAGE: u64 = 50;

/// Where the call stands, as the person sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stage {
    #[default]
    Offering,
    Connecting,
    Live,
    Ending,
    Ended(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct With {
    pub me: u64,
    pub agent: u64,
    pub room: String,
    pub huddle: Option<Lent>,
    pub ring: Option<String>,
    /// Drawn inside the huddle, which is told why the call ended.
    pub framed: bool,
    pub is_written_apart: bool,
}

impl With {
    async fn header_goes_at(&self, host: &Host, session: &str) -> Result<Address, Error> {
        if self.is_written_apart {
            return Ok(Address::of(speech_contract::told::place(session)));
        }
        let keeper = host.seat(rooms_trait::NAME).await?;
        let thread = self.huddle.as_ref().and_then(|huddle| huddle.thread);
        let room = rooms_trait::room(&keeper, &self.room);
        Ok(Address::in_thread(room, thread))
    }
}

/// A phone's loudspeaker and earpiece by their `microphone.devices` ids, and which the host plays on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outputs {
    pub speaker: String,
    pub earpiece: String,
    pub plays_on: Option<AudioKind>,
}

pub(crate) struct Timeline {
    pub(crate) moments: Rc<Vec<Moment>>,
    rows: usize,
    pub(crate) list: ListState,
}

#[derive(Default)]
struct Follows {
    session: Option<view::Standing>,
    marks: Option<Task<()>>,
    /// The agent at work in the call's thread.
    mark: Option<Work>,
    turns: Turns,
    drafts: Option<view::Standing>,
    /// The post it writes, as far as the chain has it.
    written: Option<agents_trait::Draft>,
    replies: Option<Task<()>>,
    /// What the agent writes, as it writes it.
    answers: working_view::Heard,
    /// The post spoken last, by its message, and what becomes of it on chain.
    fate: Option<(Draft, Task<()>)>,
}

/// A post of the agent's as far as it is written, and where it was heard. One that landed was heard
/// nowhere.
#[derive(Clone)]
struct Draft {
    message: String,
    conversation: u64,
    text: String,
    feed: Option<LiveFeed>,
}

/// Why the post will never be a message, once that is settled.
async fn fate(host: Host, draft: Draft) -> Result<Option<&'static str>, Error> {
    let post = PostHeld {
        message: draft.message,
        bytes: draft.text.len() as u64,
        heard: draft.feed,
    };
    let of = showing(draft.conversation, vec![post]);
    let now = host.query(agents_trait::ask::Now { of }).await?;
    let now: Option<Now> = now.first().and_then(Open::read);
    Ok(match now.as_ref().and_then(|now| now.fates.first()) {
        Some(PostFate::Failed) => Some(say!(agents_answer_failed_to_post)),
        Some(PostFate::Withdrawn) => Some(say!(agents_answer_was_withdrawn)),
        Some(PostFate::BrokeOff) => Some(say!(agents_answer_broke_off_before)),
        Some(PostFate::Forms | PostFate::Posted | PostFate::Other(_)) | None => None,
    })
}

/// A conversation whose words are shown, `held` of them already.
fn showing(conversation: u64, held: Vec<PostHeld>) -> Vec<Followed> {
    vec![Followed {
        shows: Some(held),
        ..Followed::by_its_turn(conversation)
    }]
}

struct Offered {
    node: Vec<u8>,
    offer: Vec<u8>,
    to: Vec<u8>,
    random: Vec<u8>,
    answers: Option<String>,
}

pub enum Told {
    /// Its session is billed and closed.
    Closed,
    /// A post of it may not have reached its thread, and why.
    Unposted(String),
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Call {
    number: u64,
    pub with: With,
    pub stage: Stage,
    pub talk: Talk,
    pub language: Language,
    pub muted: bool,
    pub session: Option<String>,
    pub live: Option<String>,
    /// The program that keeps what is said, and the thread the call is written in.
    posts_to: String,
    pub thread: Option<Address>,
    pub unfolded: BTreeSet<usize>,
    answered: bool,
    seen: u64,
    a_reply_went_unshown: bool,
    unposted: Vec<talk::Delegation>,
    unposted_end: Option<String>,
    #[serde(skip)]
    names: Names,
    #[serde(skip)]
    pub outputs: Option<Outputs>,
    #[serde(skip)]
    pub reconnecting: bool,
    /// What is wrong with the speaker now, as the host says it.
    #[serde(skip)]
    pub speaker_problem: String,
    #[serde(skip)]
    pub scrolled_up: bool,
    #[serde(skip)]
    pub(crate) timeline: Option<Timeline>,
    #[serde(skip)]
    here: Vec<u64>,
    #[serde(skip)]
    speaking: Vec<u64>,
    #[serde(skip)]
    last_speaking: Vec<u64>,
    /// The step the call waits on before its session opens.
    #[serde(skip)]
    reaching: Option<Task<()>>,
    #[serde(skip)]
    connection: Option<Task<()>>,
    #[serde(skip)]
    listing: Option<Task<()>>,
    #[serde(skip)]
    follows: Follows,
    #[serde(skip)]
    words: Option<Track<Fragment>>,
    #[serde(skip)]
    words_listening: u32,
}

impl EventEmitter<Told> for Call {}

impl Hears for Call {
    fn replies_heard(&mut self) -> &mut working_view::Heard {
        &mut self.follows.answers
    }

    fn went_on(&mut self, _: u64, cx: &mut Context<Self>) {
        let said = self.follows.answers.being_said();
        self.follows.turns.hears(said);
        self.let_go_unsaid(cx);
        self.speak_draft(cx);
        cx.notify();
    }
}

impl Call {
    pub(crate) fn open(
        number: u64,
        with: With,
        language: Language,
        names: Names,
        cx: &mut Context<Self>,
    ) -> Self {
        let voices = talk::Voices {
            person: vec![with.me],
            model: vec![with.agent],
            in_room: with.huddle.is_some(),
        };
        let mut call = Call {
            number,
            with,
            language,
            talk: Talk::for_call(voices),
            ..Call::default()
        };
        call.attach(names, cx);
        let host = cx.host();
        let allowing = async move {
            let posts_to = host.seat(messaging_trait::NAME).await?;
            host.ask::<OpAllow>(posts_to.clone()).await?;
            Ok::<_, Error>(posts_to)
        };
        let reaching = cx.land(allowing, |call, allowed, cx| match allowed {
            Ok(posts_to) => {
                call.posts_to = posts_to;
                call.connect(cx);
            }
            Err(refusal) => {
                let why = refused(&cx.host(), say!(calls_posts), &refusal);
                call.finish(why, cx);
            }
        });
        call.reaching = Some(reaching);
        call
    }

    pub(crate) fn attach(&mut self, names: Names, cx: &mut Context<Self>) {
        self.learn(names);
        cx.observe_self(|call, _, cx| call.settle_timeline(cx))
            .detach();
    }

    pub(crate) fn learn(&mut self, names: Names) {
        self.names = names;
    }

    pub fn ongoing(&self) -> bool {
        !matches!(self.stage, Stage::Ended(_))
    }

    fn named(&self, account: u64) -> String {
        format!("{} ({account})", called(&self.names, account))
    }

    fn all_named(&self, accounts: &[u64]) -> Vec<String> {
        accounts
            .iter()
            .map(|account| self.named(*account))
            .collect()
    }

    fn to_agent(&self, text: &str) -> String {
        talk::addressed(self.with.agent, text)
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        let Some(huddle) = self.with.huddle.clone() else {
            let open = VoiceOpen {
                call: self.number,
                input: None,
                output: None,
                channel: CHANNEL.to_owned(),
            };
            let connection = cx.follow::<VoiceConnect>(open, Self::heard);
            return self.connected(connection, cx);
        };
        let host = cx.host();
        let asked = async move { host.seated(calls_trait::NAME).await };
        let reaching = cx.land(asked, move |call, answered, cx| {
            let program = match answered {
                Ok(Some(program)) => program,
                Ok(None) => {
                    return call.finish(say!(this_network_runs_no_huddle).to_owned(), cx);
                }
                Err(refusal) => {
                    let why = refused(&cx.host(), say!(huddles_program), &refusal);
                    return call.finish(why, cx);
                }
            };
            let join = VoiceJoin {
                call: call.number,
                channel: CHANNEL.to_owned(),
                program,
                room: huddle.call,
            };
            let connection = cx.follow::<VoiceJoinRoom>(join, Self::heard);
            call.connected(connection, cx);
        });
        self.reaching = Some(reaching);
    }

    fn connected(&mut self, connection: Task<()>, cx: &mut Context<Self>) {
        self.connection = Some(connection);
        self.list_outputs(cx);
        cx.notify();
    }

    fn list_outputs(&mut self, cx: &mut Context<Self>) {
        let listing = cx.host().ask::<MicrophoneDevices>(());
        let listing = cx.land(listing, |call, listed, cx| match listed {
            Ok(listed) => {
                call.outputs = phone_outputs(&listed.outputs);
                cx.notify();
            }
            Err(refusal) => log(&cx.host(), "the speakers", refusal),
        });
        self.listing = Some(listing);
    }

    fn heard(&mut self, item: Result<VoiceItem, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(VoiceItem::Offer { .. }) => {
                self.hand_farewell(cx);
                self.offered(cx);
            }
            Ok(VoiceItem::Connected) if self.reconnecting => self.reconnecting = false,
            Ok(VoiceItem::Reconnecting) => self.reconnecting = true,
            Ok(VoiceItem::Connected) => {
                self.stage = Stage::Live;
                self.list_outputs(cx);
                self.post_root(cx);
                self.tell_huddle(cx);
                self.open_words(cx);
                if self.language != Language::Auto {
                    self.tell_language(cx);
                }
            }
            Ok(VoiceItem::Room {
                here,
                speaking,
                at_ms,
            }) => self.room_heard(here, speaking, at_ms, cx),
            Ok(VoiceItem::Event(event)) => self.event(&event, cx),
            Ok(VoiceItem::Microphone { problem }) => self.talk.problem(say!(microphone), problem),
            Ok(VoiceItem::Speaker { problem }) => {
                if !problem.is_empty() {
                    self.talk.problem(say!(speaker), problem.as_str());
                }
                self.speaker_problem = problem;
            }
            Ok(VoiceItem::Closed { reason }) => self.finish(reason, cx),
            Err(refusal) => {
                let why = refused(&cx.host(), say!(calls_connection), &refusal);
                self.finish(why, cx);
            }
        }
        cx.notify();
    }

    fn offered(&mut self, cx: &mut Context<Self>) {
        let (number, ring) = (self.number, self.with.ring.clone());
        let host = cx.host();
        let offering = async move {
            let serving = speech_contract::ask::Serving {
                page: PageRequest::first(1),
            };
            let Some(served) = host.query(serving).await?.items.into_iter().next() else {
                return Ok(None);
            };
            let answers = match ring {
                Some(id) => still_rings(&host, id).await?,
                None => None,
            };
            let sealing = VoiceSeal {
                call: number,
                node: served.node.clone(),
                program: speech_contract::PROGRAM.to_owned(),
            };
            let VoiceSealed { offer, to } = host.ask::<VoiceSealOffer>(sealing).await?;
            let random = host.ask::<HostRandom>(8).await?;
            Ok(Some(Offered {
                node: served.node,
                offer,
                to,
                random,
                answers,
            }))
        };
        let reaching = cx.land(offering, |call, offered, cx| match offered {
            Ok(Some(offered)) => call.open_session(offered, cx),
            Ok(None) => call.finish(say!(no_node_opens_speech_sessions).to_owned(), cx),
            Err(refusal) => {
                let why = refused(&cx.host(), say!(calls_offer), &refusal);
                call.finish(why, cx);
            }
        });
        self.reaching = Some(reaching);
    }

    fn open_session(&mut self, offered: Offered, cx: &mut Context<Self>) {
        let session = format!("{}.{}", self.with.me, hex(&offered.random));
        let close = speech_contract::Op::Close {
            session: session.clone(),
        };
        cx.host().farewell::<SpeechProgram>(Some(&close));
        let open = speech_contract::Op::Open {
            session: session.clone(),
            room: self.with.room.clone(),
            with: self.with.agent,
            node: offered.node,
            offer: offered.offer,
            to: offered.to,
            answers: offered.answers,
        };
        submit::<SpeechProgram>(cx.host(), open, cx, move |call, opened, cx| {
            call.session_opened(session, opened, cx);
        });
    }

    /// A session that may or may not have opened is asked for once: nothing can bring it later. One
    /// in doubt for a call hung up meanwhile is the farewell's to close.
    fn session_opened(&mut self, session: String, opened: Ended, cx: &mut Context<Self>) {
        let ongoing = self.ongoing();
        match opened {
            Ended::Applied(_) if !ongoing => self.close(session, cx),
            _ if !ongoing => {}
            Ended::Applied(_) => self.follow_session(session, cx),
            Ended::Refused(refusal) | Ended::Unsent(refusal) => {
                let why = refused(&cx.host(), say!(opening_voice_session), &refusal);
                self.finish(why, cx);
            }
            Ended::Lost => self.finish(say!(call_never_reached_network).to_owned(), cx),
            Ended::Unknown => {
                let id = session.clone();
                let asked = cx.host().query(speech_contract::ask::Session { id });
                let reaching = cx.land(asked, move |call, row, cx| match row {
                    Ok(Some(_)) => call.follow_session(session, cx),
                    Ok(None) => call.finish(say!(call_never_reached_network).to_owned(), cx),
                    Err(refusal) => {
                        let why = refused(&cx.host(), say!(opening_voice_session), &refusal);
                        call.finish(why, cx);
                    }
                });
                self.reaching = Some(reaching);
            }
        }
    }

    fn follow_session(&mut self, session: String, cx: &mut Context<Self>) {
        self.stage = Stage::Connecting;
        self.session = Some(session.clone());
        let session = cx.watch(
            speech_contract::ask::Session { id: session },
            |call: &mut Self, row, cx| match row {
                Ok(Some(row)) => call.session_stands(row.standing, cx),
                Ok(None) => {}
                Err(refusal) => {
                    let why = refused(&cx.host(), say!(voice_session), &refusal);
                    let why = say!(app_lost_touch_with_this, why);
                    call.problem(say!(session), why, cx);
                }
            },
        );
        self.follows.session = Some(session);
        cx.notify();
    }

    fn session_stands(&mut self, standing: Standing, cx: &mut Context<Self>) {
        match standing {
            Standing::Connecting => {}
            Standing::Open { .. } => {
                self.finish(say!(call_was_opened_before_answers).to_owned(), cx)
            }
            Standing::Answered { live, sealed } => {
                self.live = Some(live);
                self.accept(sealed, cx);
            }
            Standing::Refused { reason } => self.finish(reason, cx),
            Standing::Closed { .. } => self.finish(say!(call_was_closed).to_owned(), cx),
        }
    }

    fn accept(&mut self, sealed: Vec<u8>, cx: &mut Context<Self>) {
        if self.answered {
            return;
        }
        self.answered = true;
        cx.notify();
        let accepting = cx.host().ask::<VoiceAcceptAnswer>(VoiceAccept {
            call: self.number,
            sealed,
        });
        cx.land(accepting, |call, accepted, cx| {
            if let Err(refusal) = accepted {
                let why = refused(&cx.host(), say!(sessions_answer), &refusal);
                call.finish(why, cx);
            }
        })
        .detach();
    }

    fn hand_farewell(&mut self, cx: &mut Context<Self>) {
        let farewell = VoiceFarewell {
            call: self.number,
            event: serde_json::json!({ "type": "session.close" }).to_string(),
        };
        let handing = cx.host().ask::<VoiceFarewellEvent>(farewell);
        cx.land(handing, |call, handed, cx| {
            if let (Err(refusal), true) = (handed, call.ongoing()) {
                let what = say!(closing_this_window_wont_end);
                let why = refused(&cx.host(), what, &refusal);
                call.problem(say!(hanging_up), format!("{what}: {why}"), cx);
            }
        })
        .detach();
    }

    pub(crate) fn number(&self) -> u64 {
        self.number
    }

    pub(crate) fn problem(&mut self, what: &str, sentence: String, cx: &mut Context<Self>) {
        self.talk.problem(what, sentence);
        cx.notify();
    }

    fn event(&mut self, event: &str, cx: &mut Context<Self>) {
        let fragments_before = self.talk.fragments.len();
        let heard = self.talk.heard(event);
        self.share_words(fragments_before, cx);
        match heard {
            Heard::Nothing => {}
            Heard::Billed => self.bill(cx),
            Heard::Delegated(mut delegation) => {
                delegation.huddle = self.asked_in_huddle();
                for event in talk::taken(&delegation) {
                    self.send(event, cx);
                }
                self.unposted.push(delegation);
                self.post_delegations(cx);
            }
            Heard::Reply(events) => {
                for event in events {
                    self.send(event, cx);
                }
            }
            Heard::HangUp => self.hang_up(cx),
            Heard::Closed(code) => {
                let agent = called(&self.names, self.with.agent);
                self.finish(talk::closed_because(&code, &agent), cx);
            }
        }
    }

    fn asked_in_huddle(&self) -> Option<talk::Asked> {
        self.with.huddle.as_ref()?;
        Some(talk::Asked {
            by: self.all_named(&self.last_speaking),
            here: self.all_named(&self.here),
        })
    }

    fn tell_huddle(&mut self, cx: &mut Context<Self>) {
        if self.with.huddle.is_some() {
            let here = self.all_named(&self.here);
            self.send(talk::huddle_cue(&here), cx);
        }
    }

    fn room_heard(
        &mut self,
        here: Vec<u64>,
        speaking: Vec<u64>,
        at_ms: u64,
        cx: &mut Context<Self>,
    ) {
        self.talk.cue(at_ms, speaking.clone());
        self.names.want(here.iter().copied());
        self.here = here;
        let someone_speaks = !speaking.is_empty();
        let cue_due = someone_speaks && speaking != self.speaking && self.stage == Stage::Live;
        self.speaking = speaking;
        if someone_speaks {
            self.last_speaking = self.speaking.clone();
        }
        if cue_due {
            let speaking = self.all_named(&self.speaking);
            self.send(talk::speakers_cue(&speaking), cx);
        }
        cx.notify();
    }

    fn open_words(&mut self, cx: &mut Context<Self>) {
        let Some(huddle) = self.with.huddle.as_ref() else {
            return;
        };
        if self.words.is_some() {
            return;
        }
        let request = LivePublish {
            track: LiveTrack {
                room: huddle.call.clone(),
                name: voice_agents_trait::words_track(self.with.me),
            },
            mode: LiveMode::Stream,
            priority: DEFAULT_PRIORITY,
        };
        self.words = Some(Track::publish(cx, request, Self::words_heard));
        self.words_listening = 0;
    }

    fn words_heard(&mut self, item: Result<Publishing, Error>, cx: &mut Context<Self>) {
        match item {
            Ok(Publishing::Waiting) => self.words_listening = 0,
            Ok(Publishing::Subscribers(listening)) => {
                let someone_new_listens = listening > self.words_listening;
                self.words_listening = listening;
                if someone_new_listens {
                    self.resend_words(cx);
                }
            }
            Ok(Publishing::Cut { .. }) => self.resend_words(cx),
            Err(refusal) => {
                self.words = None;
                let what = say!(room_no_longer_reads_this);
                let why = refused(&cx.host(), what, &refusal);
                self.problem(say!(transcript), format!("{what}: {why}"), cx);
            }
        }
    }

    fn resend_words(&mut self, cx: &mut Context<Self>) {
        let Some(words) = self.words.as_mut() else {
            return;
        };
        let host = cx.host();
        words.next_group(&host);
        for fragment in &self.talk.fragments {
            words.send(&host, fragment);
        }
    }

    fn share_words(&mut self, from: usize, cx: &mut Context<Self>) {
        let Some(words) = self.words.as_mut() else {
            return;
        };
        let host = cx.host();
        for fragment in self.talk.fragments.iter().skip(from) {
            words.send(&host, fragment);
        }
    }

    fn send(&mut self, event: String, cx: &mut Context<Self>) {
        self.talk.sent(&event);
        cx.notify();
        let sending = cx.host().ask::<VoiceSendEvent>(VoiceSend {
            call: self.number,
            event,
        });
        cx.land(sending, |call, sent, cx| {
            if let Err(refusal) = sent {
                let why = refused(&cx.host(), say!(event_to_voice), &refusal);
                call.problem(say!(sending), why, cx);
            }
        })
        .detach();
    }

    fn bill(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let seconds = self.talk.billed_ms.div_ceil(1000);
        let bill = speech_contract::Op::Bill { session, seconds };
        submit::<SpeechProgram>(cx.host().unfelt(), bill, cx, |call, billed, cx| {
            if let Some(why) = why_not(&cx.host(), say!(bill), &billed) {
                call.problem(say!(billing), why, cx);
            }
        });
    }

    fn post_root(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let message_id = format!("voice-{session}");
        let text = self.to_agent(&talk::root_post(&session, self.with.me, self.with.agent));
        let (host, with) = (cx.host(), self.with.clone());
        let posting = async move {
            let unread =
                |refusal: Error| refused(&host, say!(calls_thread_wasnt_posted_so), &refusal);
            let at = with.header_goes_at(&host, &session).await.map_err(unread)?;
            let post = messaging_trait::act::Post(messaging_trait::Post {
                at: at.clone(),
                message_id: message_id.clone(),
                said: Said::typed(&text),
                author: None,
            });
            let posted = host.act(post).await;
            let unposted = || {
                let absent = || {
                    failed(
                        &host,
                        say!(calls_thread_wasnt_posted_so),
                        say!(chat_has_no_such_message),
                    )
                };
                why_not(&host, say!(calls_thread_wasnt_posted_so), &posted).unwrap_or_else(absent)
            };
            if !matches!(posted, Ended::Applied(_) | Ended::Unknown) {
                return Err(unposted());
            }
            let asked = messaging_trait::ask::Message {
                message_id,
                reader: None,
            };
            let header = host.query(asked).await.map_err(unread)?;
            let header = header.ok_or_else(unposted)?.seq;
            let root = at.thread().unwrap_or(header);
            Ok((Address::in_thread(at.resource, Some(root)), header))
        };
        cx.see_out(posting, Self::rooted);
    }

    fn rooted(&mut self, posted: Result<(Address, u64), String>, cx: &mut Context<Self>) {
        let (thread, header) = match posted {
            Ok(posted) => posted,
            Err(why) => return self.post_failed(say!(calls_thread_wasnt_posted_so), why, cx),
        };
        self.thread = Some(thread);
        self.seen = header;
        if self.ongoing() {
            self.follow_work(cx);
            self.follow_replies(cx);
        }
        self.post_delegations(cx);
        if let Some(ending) = self.unposted_end.take() {
            self.post_ending(ending, cx);
        }
        cx.notify();
    }

    pub(crate) fn posts_to(&self) -> &str {
        &self.posts_to
    }

    fn post_delegations(&mut self, cx: &mut Context<Self>) {
        let Some(session) = self.session.clone().filter(|_| self.thread.is_some()) else {
            return;
        };
        for delegation in std::mem::take(&mut self.unposted) {
            let ask = self.to_agent(&talk::post(&delegation, &session));
            let what = say!(ask_may_not_have_reached);
            self.post(&delegation.id, ask, what, cx);
        }
    }

    fn post_ending(&mut self, ending: String, cx: &mut Context<Self>) {
        self.post("end", ending, say!(calls_ending_may_not_be), cx);
    }

    fn post(&mut self, suffix: &str, text: String, failing: &'static str, cx: &mut Context<Self>) {
        let (Some(thread), Some(session)) = (self.thread.clone(), self.session.as_ref()) else {
            return;
        };
        let post = messaging_trait::act::Post(messaging_trait::Post {
            at: thread,
            message_id: format!("voice-{session}-{suffix}"),
            said: Said::typed(&text),
            author: None,
        });
        let posted = cx.host().unfelt().act(post);
        cx.see_out(posted, move |call, posted, cx| {
            if let Some(why) = why_not(&cx.host(), failing, &posted) {
                call.post_failed(failing, why, cx);
            }
        });
    }

    fn post_failed(&mut self, what: &str, why: String, cx: &mut Context<Self>) {
        self.problem(say!(chat), format!("{what}: {why}"), cx);
        cx.emit(Told::Unposted(why));
    }

    fn follow_work(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.thread.clone() else {
            return;
        };
        let marks = cx.keep(
            move |_: &mut Self, reading: &Reading| {
                let (host, at) = (reading.host(), thread.clone());
                async move {
                    let marks = host.query_all(|page| agents_trait::ask::At {
                        which: Which::At(at.clone()),
                        page,
                    });
                    let read =
                        |marks: Vec<Open<Work>>| marks.iter().filter_map(Open::read).collect();
                    marks.await.map(read)
                }
            },
            |call: &mut Self, marks: Result<Vec<Work>, Error>, cx| match marks {
                Ok(marks) => call.marked(marks, cx),
                Err(refusal) => log(&cx.host(), "the agent's work", refusal),
            },
        );
        self.follows.marks = Some(marks);
    }

    fn marked(&mut self, marks: Vec<Work>, cx: &mut Context<Self>) {
        let is_the_agents = |mark: &Work| mark.at == self.thread && mark.agent == self.with.agent;
        let mark = marks.into_iter().find(is_the_agents);
        let conversation = mark.as_ref().map(|mark| mark.conversation);
        let before = std::mem::replace(&mut self.follows.mark, mark);
        if before.map(|mark| mark.conversation) != conversation {
            self.follow_drafts(conversation, cx);
        }
        working_view::hear(self, conversation.into_iter().collect(), cx);
        let turns: fn(&mut Self) -> &mut Turns = |call| &mut call.follows.turns;
        working_view::follow(self, turns, Self::working, conversation, cx);
        self.speak_draft(cx);
        cx.notify();
    }

    fn follow_drafts(&mut self, conversation: Option<u64>, cx: &mut Context<Self>) {
        self.follows.written = None;
        self.follows.drafts = conversation.map(|conversation| {
            let now = agents_trait::ask::Now {
                of: showing(conversation, Vec::new()),
            };
            cx.watch(now, |call: &mut Self, now, cx| match now {
                Ok(now) => {
                    let now: Option<Now> = now.first().and_then(Open::read);
                    call.follows.written = now.and_then(|now| now.draft);
                    call.speak_draft(cx);
                    cx.notify();
                }
                Err(refusal) => log(&cx.host(), "what the agent writes", refusal),
            })
        });
    }

    fn speak_draft(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.draft() else {
            return;
        };
        let Some(events) = self.talk.drafted(&draft.message, &draft.text) else {
            return;
        };
        for event in events {
            self.send(event, cx);
        }
        let followed = self.follows.fate.as_ref().map(|(draft, _)| &draft.message);
        if followed != Some(&draft.message) {
            self.follow_fate(draft, cx);
        }
    }

    /// The agent's post to speak now, as far as it is known: heard as it is written, or landed.
    fn draft(&self) -> Option<Draft> {
        let mark = self.mark()?;
        let written = self.follows.written.as_ref();
        let written = written.filter(|written| Some(&written.at) == mark.at.as_ref());
        let landed = written.filter(|written| self.talk.awaits(&written.message));
        let landed = landed.map(|written| Draft {
            message: written.message.clone(),
            conversation: mark.conversation,
            text: written.text.clone(),
            feed: None,
        });
        let Some(heard) = self.heard_draft(mark) else {
            return landed;
        };
        let same = landed.filter(|landed| landed.message == heard.message);
        let further = same.filter(|landed| landed.text.len() > heard.text.len());
        Some(further.unwrap_or(heard))
    }

    fn heard_draft(&self, mark: &Work) -> Option<Draft> {
        let answers = &self.follows.answers;
        let reply = answers.reply(mark.conversation)?;
        let mut here = reply
            .posts()
            .filter(|post| Some(&post.at) == mark.at.as_ref());
        let post = here.find(|post| self.talk.awaits(&post.message))?;
        Some(Draft {
            message: post.message,
            conversation: mark.conversation,
            text: post.text.to_owned(),
            feed: answers.feed(mark.conversation).cloned(),
        })
    }

    fn follow_fate(&mut self, draft: Draft, cx: &mut Context<Self>) {
        let (asked, message) = (draft.clone(), draft.message.clone());
        let fate = cx.keep(
            move |_: &mut Self, reading: &Reading| fate(reading.host(), asked.clone()),
            move |call: &mut Self, fate: Result<Option<&'static str>, Error>, cx| match fate {
                Ok(Some(why)) => call.dropped(&message, why, cx),
                Ok(None) => {}
                Err(refusal) => log(&cx.host(), "the agent's post", refusal),
            },
        );
        self.follows.fate = Some((draft, fate));
    }

    /// Lets go of a post that the reply it was heard in says no more: another model answers it now.
    fn let_go_unsaid(&mut self, cx: &mut Context<Self>) {
        let Some((draft, _)) = &self.follows.fate else {
            return;
        };
        let heard = draft.feed.as_ref().map(|feed| feed.reply);
        let reply = self.follows.answers.reply(draft.conversation);
        let reply = reply.filter(|reply| heard == Some(reply.number));
        let is_unsaid =
            reply.is_some_and(|reply| reply.posts().all(|post| post.message != draft.message));
        if is_unsaid {
            let message = draft.message.clone();
            self.follows.fate = None;
            self.dropped(&message, say!(agents_answer_broke_off_before), cx);
        }
    }

    fn dropped(&mut self, message: &str, why: &str, cx: &mut Context<Self>) {
        self.talk.dropped(message, why);
        self.speak_draft(cx);
        cx.notify();
    }

    pub fn written(&self) -> Option<String> {
        self.draft().map(|draft| draft.text)
    }

    /// What the agent does, while it is at work in the call's thread.
    pub fn working(&self) -> Option<Doing> {
        let mark = self.mark()?;
        let doing = self.follows.turns.doing(mark);
        (doing != Doing::Stopped).then_some(doing)
    }

    fn mark(&self) -> Option<&Work> {
        let live = matches!(self.stage, Stage::Live | Stage::Ending);
        self.follows.mark.as_ref().filter(|_| live)
    }

    fn follow_replies(&mut self, cx: &mut Context<Self>) {
        let Some(thread) = self.thread.clone() else {
            return;
        };
        let replies = cx.keep(
            move |call: &mut Self, reading: &Reading| {
                new_since(reading.host(), thread.clone(), call.seen)
            },
            |call: &mut Self, replies: Result<Vec<Message>, Error>, cx| match replies {
                Ok(replies) => call.replied(replies, cx),
                Err(refusal) => {
                    let why = refused(&cx.host(), say!(calls_thread), &refusal);
                    let why = say!(agents_replies_werent_read_why, why);
                    call.problem(say!(chat), why, cx);
                }
            },
        );
        self.follows.replies = Some(replies);
    }

    fn replied(&mut self, replies: Vec<Message>, cx: &mut Context<Self>) {
        let seen = self.seen;
        self.seen = replies.last().map_or(seen, |row| row.seq.max(seen));
        let agent = Principal::Account(self.with.agent);
        let from_the_agent: Vec<Message> = replies
            .into_iter()
            .filter(|row| row.seq > seen)
            .filter(|row| row.author == agent)
            .collect();
        for row in from_the_agent {
            if row.deleted {
                self.talk.over(&row.message_id);
                continue;
            }
            self.a_reply_went_unshown |= self.talk.open.is_empty();
            let (first, rest) = paragraphs(&row);
            for event in self.talk.replied(&row.message_id, &first, &rest) {
                self.send(event, cx);
            }
            self.tell_replies_shown_through(row.seq, cx);
        }
        self.speak_draft(cx);
        cx.notify();
    }

    fn tell_replies_shown_through(&self, reply: u64, cx: &mut Context<Self>) {
        let shows_all = self.with.is_written_apart && !self.a_reply_went_unshown;
        let thread = self.thread.as_ref().filter(|_| shows_all);
        let Some((thread, root)) = thread.and_then(|thread| Some((thread, thread.thread()?)))
        else {
            return;
        };
        let conversation = Address::of(thread.resource.clone());
        cx.host().notify::<TellShown>(ReadPlace {
            conversation: messaging_trait::link::path(&conversation, None).join("/"),
            read_to: root,
            threads: vec![(root, reply)],
            since: 0,
            unseen: Unseen::default(),
        });
    }

    pub(crate) fn speak(&mut self, language: Language, cx: &mut Context<Self>) {
        self.language = language;
        if self.stage == Stage::Live {
            self.tell_language(cx);
        }
        cx.notify();
    }

    fn tell_language(&mut self, cx: &mut Context<Self>) {
        let told = serde_json::json!({
            "type": "session.thinking.append",
            "delegation_id": null,
            "content": self.language.told(),
        });
        self.send(told.to_string(), cx);
    }

    pub(crate) fn mute(&mut self, cx: &mut Context<Self>) {
        self.muted = !self.muted;
        cx.host().notify::<VoiceMuting>(VoiceMute {
            call: self.number,
            muted: self.muted,
        });
        cx.notify();
    }

    pub(crate) fn pick_output(&mut self, earpiece: bool, cx: &mut Context<Self>) {
        let Some(outputs) = &self.outputs else {
            return;
        };
        let (kind, output) = match earpiece {
            true => (AudioKind::Earpiece, outputs.earpiece.clone()),
            false => (AudioKind::Speaker, outputs.speaker.clone()),
        };
        if outputs.plays_on == Some(kind) {
            return;
        }
        let routing = cx.host().ask::<VoiceOutputRoute>(VoiceOutput {
            call: self.number,
            output: Some(output),
        });
        cx.land(routing, |call, routed, cx| {
            if !call.ongoing() {
                return;
            }
            if let Err(refusal) = routed {
                let why = refused(&cx.host(), say!(where_call_plays), &refusal);
                call.problem(say!(speaker), why, cx);
            }
            call.list_outputs(cx);
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn hang_up(&mut self, cx: &mut Context<Self>) {
        match self.stage {
            Stage::Live => {
                self.stage = Stage::Ending;
                let event = serde_json::json!({ "type": "session.close" }).to_string();
                self.talk.sent(&event);
                let sending = cx.host().ask::<VoiceSendEvent>(VoiceSend {
                    call: self.number,
                    event,
                });
                cx.land(sending, |call, sent, cx| {
                    if sent.is_err() {
                        call.finish(say!(you_hung_up).to_owned(), cx);
                    }
                })
                .detach();
                cx.notify();
            }
            Stage::Offering | Stage::Connecting => self.finish(say!(you_hung_up).to_owned(), cx),
            Stage::Ending | Stage::Ended(_) => {}
        }
    }

    pub(crate) fn finish(&mut self, reason: String, cx: &mut Context<Self>) {
        if !self.ongoing() {
            return;
        }
        self.talk.ended(&reason);
        self.reaching = None;
        self.words = None;
        self.follows = Follows::default();
        if let Some(session) = self.session.clone() {
            let ending = self.to_agent(&talk::ending_post(&session, &reason));
            match self.thread {
                Some(_) => self.post_ending(ending, cx),
                None => self.unposted_end = Some(ending),
            }
            self.close(session, cx);
        }
        self.hang_up_saying(&reason, cx);
        self.stage = Stage::Ended(reason);
        cx.notify();
    }

    fn hang_up_saying(&mut self, reason: &str, cx: &mut Context<Self>) {
        let connection = self.connection.take();
        if !self.with.framed {
            return;
        }
        let telling = cx.host().ask::<FrameTell>(FrameAsking {
            kind: voice_agents_trait::VOICE_LEFT.to_owned(),
            body: reason.as_bytes().to_vec(),
        });
        cx.land(telling, move |_, _, _| drop(connection)).detach();
    }

    fn close(&mut self, session: String, cx: &mut Context<Self>) {
        let seconds = self.talk.billed_ms.div_ceil(1000);
        let host = cx.host().unfelt();
        let closing = async move {
            if seconds > 0 {
                let bill = speech_contract::Op::Bill {
                    session: session.clone(),
                    seconds,
                };
                let billed = host.ask::<Submit<SpeechProgram>>(bill).await;
                let billed = host.ended(speech_contract::PROGRAM, billed).await;
                if let Some(why) = why_not(&host, say!(session_may_not_be_billed), &billed) {
                    return Some(why);
                }
            }
            let close = speech_contract::Op::Close { session };
            let closed = host.ask::<Submit<SpeechProgram>>(close).await;
            let closed = host.ended(speech_contract::PROGRAM, closed).await;
            why_not(&host, say!(session_may_not_be_billed), &closed)
        };
        cx.see_out(closing, |call, unclosed, cx| match unclosed {
            None => cx.emit(Told::Closed),
            Some(why) => {
                call.problem(
                    say!(closing),
                    format!("{}: {why}", say!(session_may_not_be_billed)),
                    cx,
                );
            }
        });
    }

    pub(crate) fn unfold(&mut self, at: usize, cx: &mut Context<Self>) {
        if !self.unfolded.remove(&at) {
            self.unfolded.insert(at);
        }
        cx.notify();
    }

    pub(crate) fn jump_to_live(&mut self, cx: &mut Context<Self>) {
        if let Some(timeline) = &self.timeline {
            timeline.list.set_follow_mode(FollowMode::Tail);
            timeline.list.scroll_to_end();
        }
        self.scrolled_up = false;
        cx.notify();
    }

    pub(crate) fn relay(&mut self, cx: &mut Context<Self>) {
        self.timeline = None;
        cx.notify();
    }

    fn settle_timeline(&mut self, cx: &mut Context<Self>) {
        let moments = Rc::new(self.talk.timeline());
        let rows = moments.len() + usize::from(self.working().is_some());
        let list = match self.timeline.take() {
            Some(Timeline {
                rows: before, list, ..
            }) => {
                match rows.cmp(&before) {
                    std::cmp::Ordering::Greater => list.splice(before..before, rows - before),
                    std::cmp::Ordering::Less => list.splice(rows..before, 0),
                    std::cmp::Ordering::Equal => {}
                }
                list.remeasure_items(rows.saturating_sub(2)..rows);
                list
            }
            None => {
                let list = ListState::new(rows, ListAlignment::Top, px(0.));
                list.set_follow_mode(FollowMode::Tail);
                list.scroll_to_end();
                list.set_scroll_handler(cx.listener(Self::scrolled));
                list
            }
        };
        self.timeline = Some(Timeline {
            moments,
            rows,
            list,
        });
    }

    fn scrolled(&mut self, event: &ListScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let at_live = event.is_following_tail || event.visible_range.end >= event.count;
        let scrolled_up = !at_live;
        if self.scrolled_up != scrolled_up {
            self.scrolled_up = scrolled_up;
            cx.notify();
        }
    }
}

fn submit<P: Interface>(
    host: Host,
    op: P::Op,
    cx: &mut Context<Call>,
    landed: impl FnOnce(&mut Call, Ended, &mut Context<Call>) + 'static,
) {
    let sent = host.ask::<Submit<P>>(op);
    let ended = async move { host.ended(P::NAME, sent.await).await };
    cx.see_out(ended, landed);
}

/// Speech refuses a session that answers a ring no longer ringing.
async fn still_rings(host: &Host, id: String) -> Result<Option<String>, Error> {
    let ring = host
        .query(speech_contract::ask::Ring { id: id.clone() })
        .await?;
    Ok(ring.is_some_and(|ring| ring.rings()).then_some(id))
}

pub fn phone_outputs(listed: &[AudioDevice]) -> Option<Outputs> {
    let of_kind = |kind: AudioKind| listed.iter().find(|device| device.kind == kind);
    let (speaker, earpiece) = (of_kind(AudioKind::Speaker)?, of_kind(AudioKind::Earpiece)?);
    let plays_on = [speaker, earpiece]
        .into_iter()
        .find(|device| device.default)
        .map(|device| device.kind);
    Some(Outputs {
        speaker: speaker.id.clone(),
        earpiece: earpiece.id.clone(),
        plays_on,
    })
}

/// What was said in the thread after `seen`, oldest first.
async fn new_since(host: Host, thread: Address, seen: u64) -> Result<Vec<Message>, Error> {
    let (mut replies, mut after) = (Vec::new(), None);
    loop {
        let ask = messaging_trait::ask::Messages {
            at: thread.clone(),
            around: None,
            reader: None,
            page: PageRequest {
                after,
                limit: Some(REPLIES_PAGE),
            },
        };
        let read = host.query(ask).await?;
        let oldest = read.items.last().map_or(0, |reply| reply.seq);
        replies.extend(read.items.into_iter().filter(|reply| reply.seq > seen));
        after = read.next.filter(|_| oldest > seen);
        if after.is_none() {
            replies.reverse();
            return Ok(replies);
        }
    }
}

fn paragraphs(row: &Message) -> (String, String) {
    let blocks: Vec<String> = row
        .blocks
        .iter()
        .filter_map(|block| match block {
            Block::Paragraph(spans) => {
                let text: String = spans.iter().map(|span| span.text.as_str()).collect();
                let said = !text.trim().is_empty();
                said.then(|| text.trim().to_owned())
            }
            _ => None,
        })
        .collect();
    match blocks.split_first() {
        Some((first, rest)) => (first.clone(), rest.join("\n\n")),
        None => (
            talk::first_paragraph(&messaging_trait::plain_text(&row.blocks)),
            String::new(),
        ),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
