//! Calls on a fake host whose program is the real one: the `huddle`
//! program over a mock store answers the view's queries and runs its ops
//! as the reader's account, and the test speaks for the node's live side
//! (the room's track list, what each piece tells). The desktop's tree under
//! a pointer; the phone's incoming screen under a finger.
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use ::program::{Cause, Env, Error, MockHost, Principal, Program, QueryCtx};
use huddle::{Huddle as Calls, Op};
use identity_role::mock::{HostIdentity as _, Roster};
use resource_trait::{Access, Described, Posting, Resources, To, What};
use view::methods::{
    ChainHeads, ChainTx, Haptic, Head, HostHaptic, HostRandom, HostRoute, HostSession, HostUnfloat,
    LiveAnnounce, LiveMode, LiveTrack, LiveTracks, Located, LowerHostCard, NamedChanges,
    OpFarewell, Outcome, Query as Ask, RaiseHostCard, Receipt, Session, Submit, Tx, WatchHostCards,
    Watching, refusal,
};
use view::testing::{Relay, Standings, StreamSender, TestAppContext};
use view::wire::{MediaState, MediaStatus, Node, RemoteMedia, TrackState};

use super::{hosted, is_camera, is_microphone, on_node, path_to, seen_in, walk};
use crate::Huddle;

mod closer;
mod heard;
mod held_on;
mod opening;
mod pointing;
mod talk;
mod two_writers;

/// The reader, and the people who call them.
const ME: u64 = 1;
const ADA: u64 = 2;
const BO: u64 = 3;

/// The call the host mints, and the one Ada starts.
const MINTED: &str = "call-18181818181818181818181818181818";
const ADAS: &str = "call-ada";

const WINDOW: &str = "window-18181818181818181818181818181818";

const SEALED_ROOM: &str = "vault";

const KNOCK_SECS: u64 = huddle::KNOCK_MS / 1000;

/// The chain as the view reads it, the ops it sent, and the feeds the test
/// speaks for the host through.
struct Line {
    cx: TestAppContext,
    view: view::Entity<Huddle>,
    chain: MockHost,
    /// The chain's time, in seconds.
    now: Rc<Cell<u64>>,
    sent: Rc<RefCell<Vec<Op>>>,
    posted: Rc<RefCell<Vec<messaging_trait::Op>>>,
    moves: Standings<Calls>,
    route: StreamSender<HostRoute>,
    ticks: StreamSender<view::methods::ClockTicks>,
    booked: Vec<(u64, Vec<u8>)>,
}

fn env(now: u64) -> Env {
    Env {
        height: now + 1,
        time: now * 1000,
        roles: MockHost::roles_with(rooms_trait::NAME, KEEPER),
        ..MockHost::env(huddle::PROGRAM)
    }
}

/// `op` as `who` on `chain` at `now`; a refusal is the program's.
fn run(chain: &MockHost, now: u64, who: u64, op: Op) -> Result<(), view::host::Error> {
    let ctx = chain.exec(env(now).signed(who.to_be_bytes(), Some(who)));
    chain
        .attempt(|| Calls::execute(&ctx, op))
        .map_err(|refusal| view::host::Error::new(refusal.code, refusal.message))
}

/// How the view joins `call` on the node [`hosted`] is connected to.
fn joined(call: &str) -> Op {
    Op::JoinFrom {
        call: call.into(),
        node: [7; 32],
        window: WINDOW.into(),
    }
}

fn gone_from(call: &str) -> Op {
    Op::LeaveFrom {
        call: call.into(),
        window: WINDOW.into(),
    }
}

fn named(call: &str) -> Result<crate::call::Named, view::host::Error> {
    Ok(crate::call::Named {
        call: call.into(),
        window: WINDOW.into(),
    })
}

/// The view open in the desk's pane, the reader seated, over a chain with
/// the huddle program and people named Ada and Bo.
fn line(touch: bool) -> Line {
    seated(ME, MockHost::default(), Rc::new(Cell::new(1_000)), touch)
}

fn returning_alone() -> Line {
    let mut line = line(false);
    line.block(
        ME,
        Op::Start {
            call: MINTED.into(),
            invited: vec![],
        },
    );
    line.cx.simulate_click("huddle-head-back");
    line.cx.run_until_parked();
    line.cx.simulate_click(&format!("huddle-return-{MINTED}"));
    line.cx.run_until_parked();
    line
}

pub(super) fn checking_for_return() -> TestAppContext {
    returning_alone().cx
}

/// Whoever keeps the rooms: a program of its own, which shares nothing with chat but the traits.
const KEEPER: &str = "hall";

/// It as the huddle program asks it who may post where a call is held: in a direct room its two peers,
/// in every other room anyone.
struct Rooms;

impl Program for Rooms {
    const NAME: &'static str = KEEPER;
    type Op = ();
    type Query = ();
    type Reply = ();
    const IMPLEMENTS: Option<::program::implements::Implements> =
        Some(::program::implements!(Rooms: resource_trait));

    fn query(_: &QueryCtx, (): ()) -> Result<(), Error> {
        Ok(())
    }
}

impl Resources for Rooms {
    fn access(_: &QueryCtx, _: &str, id: &str) -> Result<Option<Access>, Error> {
        let posting = match rooms_trait::direct::peers(id) {
            Some(_) => Posting::Asked,
            None => Posting::Anyone,
        };
        Ok(Some(Access {
            posting,
            ..Access::OPEN
        }))
    }

    fn admits(
        _: &QueryCtx,
        _: &str,
        id: &str,
        _: To,
        mut who: Vec<Principal>,
    ) -> Result<Vec<Principal>, Error> {
        if let Some((low, high)) = rooms_trait::direct::peers(id) {
            who.retain(|one| [low, high].map(Principal::Account).contains(one));
        }
        Ok(who)
    }

    fn describe(_: &QueryCtx, _: What) -> Result<Option<Described>, Error> {
        Ok(None)
    }
}

/// How each place stands: a room of two people and the encrypted one take only sealed posts.
fn heads(places: Vec<messaging_trait::Address>) -> messaging_trait::Reply {
    let stands = |at: messaging_trait::Address| {
        let id = at.resource.id.as_str();
        let sealed = Some(id == SEALED_ROOM || rooms_trait::direct::is_direct(id));
        let head = messaging_trait::Head {
            sealed,
            ..messaging_trait::Head::at(at)
        };
        head.into()
    };
    messaging_trait::Reply::Heads(messaging_trait::PageResponse {
        height: 1,
        items: places.into_iter().map(stands).collect(),
        next: None,
    })
}

fn start_post(message_id: &str) -> Option<messaging_trait::Message> {
    (message_id == format!("huddle-{ADAS}")).then(|| messaging_trait::Message {
        at: messaging_trait::Address::of(rooms_trait::room(KEEPER, "lobby")),
        seq: 42,
        message_id: message_id.into(),
        ..messaging_trait::Message::by(Principal::Account(ADA))
    })
}

const VOICE_RUNS_AS: &str = "ducktape-industries/voices";

/// The view's questions answered to `me` as `chain` has it at `now`.
fn answers_to(me: u64, cx: &TestAppContext, chain: &MockHost, now: &Rc<Cell<u64>>) {
    let (asked, at) = (chain.clone(), now.clone());
    cx.host().handle::<Ask<Calls>>(move |query| {
        let asks = env(at.get()).signed(me.to_be_bytes(), Some(me));
        Calls::query(&asked.query(asks), query)
            .map_err(|refusal| view::host::Error::new(refusal.code, refusal.message))
    });
}

fn answers(cx: &TestAppContext, chain: &MockHost, now: &Rc<Cell<u64>>) {
    answers_to(ME, cx, chain, now);
}

fn reads_as(account: u64, signer: &str) -> Session {
    Session {
        connected: true,
        chain_id: "lab#0a1b2c3d".into(),
        signer: signer.into(),
        account: Some(account),
        endpoint: String::new(),
        ..Default::default()
    }
}

/// The view open as account `me`, over `chain` at `now`.
fn seated(me: u64, chain: MockHost, now: Rc<Cell<u64>>, touch: bool) -> Line {
    let (mut cx, ticks) = hosted();
    let sent = Rc::new(RefCell::new(Vec::new()));
    chain.sibling::<Rooms>(KEEPER, &MockHost::default());
    chain.identity(Roster {
        keys: (1..=300)
            .map(|one: u64| (one.to_be_bytes().to_vec(), one))
            .collect(),
        ..Roster::users(1..=300)
    });
    let posted = Rc::new(RefCell::new(Vec::new()));
    let wrote = posted.clone();
    cx.host().fills(rooms_trait::NAME, Some(KEEPER));
    cx.host()
        .handle::<Submit<rooms_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
    cx.host()
        .handle::<Submit<messaging_trait::Asked>>(move |op| {
            wrote.borrow_mut().push(op);
            Ok(view::testing::applied(Vec::new()))
        });
    cx.host()
        .handle::<Ask<messaging_trait::Asked>>(|query| match query {
            messaging_trait::Query::Message { message_id, .. } => {
                Ok(messaging_trait::Reply::Message(start_post(&message_id)))
            }
            messaging_trait::Query::Heads {
                of: messaging_trait::Places::These(places),
                ..
            } => Ok(heads(places)),
            query => panic!("unexpected question of what was said: {query:?}"),
        });
    answers_to(me, &cx, &chain, &now);
    let (ran, at, log) = (chain.clone(), now.clone(), sent.clone());
    cx.host().handle::<Submit<Calls>>(move |op| {
        log.borrow_mut().push(op.clone());
        Ok(match run(&ran, at.get(), me, op) {
            Ok(()) => view::testing::applied(Vec::new()),
            Err(refusal) => view::methods::Submitted::Refused {
                frame: [0; 32],
                until: 0,
                refusal,
            },
        })
    });
    cx.host()
        .handle::<Ask<identity_role::Contract>>(|query| Ok(who_is_who(query)));
    cx.host()
        .handle::<HostRandom>(|n| Ok(vec![0x18; n as usize]));
    cx.host()
        .fills(voice_agents_trait::NAME, Some(VOICE_RUNS_AS));
    let sessions = cx.host().stream::<HostSession>();
    let moves = cx.host().stand::<Calls>();
    let route = cx.host().stream::<HostRoute>();
    let view = cx.open::<Huddle>();
    cx.update(&view, |view, _, cx| {
        view.prepare_entry(crate::entry::Intent::Private, cx)
    });
    if touch {
        cx.simulate_touch(true);
        cx.simulate_resize(390., 844.);
    }
    sessions.send(reads_as(me, "0102"));
    cx.run_until_parked();
    Line {
        cx,
        view,
        chain,
        now,
        sent,
        posted,
        moves,
        route,
        ticks,
        booked: Vec::new(),
    }
}

impl Line {
    /// `op` as `who`, and the block that wrote it reaching the view.
    fn block(&mut self, who: u64, op: Op) {
        if let Err(refusal) = run(&self.chain, self.now.get(), who, op) {
            panic!("refused: {refusal:?}");
        }
        self.wrote();
    }

    /// A block that wrote the calls reaching the view.
    fn wrote(&mut self) {
        self.moves.moved();
        self.cx.run_until_parked();
    }

    /// The room's track list, as the node tells the view.
    fn tracks(&self) -> StreamSender<LiveTracks> {
        self.cx.host().stream::<LiveTracks>()
    }

    /// `who`'s track `name` up or down in the room.
    fn announce(&mut self, tracks: &StreamSender<LiveTracks>, name: String, who: u64, up: bool) {
        let mode = match name.starts_with("mic/") {
            true => LiveMode::Datagram,
            false => LiveMode::Stream,
        };
        tracks.send(Watching::Announce(LiveAnnounce {
            name,
            by: who,
            mode,
            up,
        }));
        self.cx.run_until_parked();
    }

    /// `who` in the call: their microphone's track up.
    fn arrives(&mut self, tracks: &StreamSender<LiveTracks>, who: u64) {
        self.announce(tracks, huddle::microphone_track(who), who, true);
    }

    fn joins(&self) -> usize {
        let sent = self.sent.borrow();
        sent.iter()
            .filter(|op| matches!(op, Op::Join { .. } | Op::JoinFrom { .. }))
            .count()
    }

    /// The pieces in the tree: each publishing piece's track and each
    /// remote piece's, by kind.
    fn pieces(&self) -> Pieces {
        let mut pieces = Pieces::default();
        walk(self.cx.root(), &mut |node| match node {
            Node::Camera { publish, .. } => pieces.camera = Some(publish.clone()),
            Node::Screen { publish, audio, .. } => {
                pieces.screen = Some((publish.clone(), audio.clone()))
            }
            Node::Microphone { publish, muted, .. } => {
                pieces.microphone = Some((publish.clone(), *muted))
            }
            Node::Voices {
                room,
                hears,
                except,
                ..
            } => pieces
                .everyone
                .push((room.clone(), hears.clone(), except.clone())),
            Node::Remote { track, media, .. } => match media {
                RemoteMedia::Audio { .. } => pieces.voices.push(track.name.clone()),
                RemoteMedia::Video { .. } => pieces.pictures.push(track.name.clone()),
            },
            _ => {}
        });
        pieces
    }

    /// The tiles on the stage, in order, by their ids.
    fn tiles(&self) -> Vec<String> {
        let mut tiles = Vec::new();
        walk(self.cx.root(), &mut |node| {
            if let Some(name) = node.identity().and_then(|id| id.name())
                && name.starts_with("huddle-tile-")
            {
                tiles.push(name.to_owned());
            }
        });
        tiles
    }

    /// `media` from the piece `name`.
    fn tell(&mut self, name: &str, media: MediaState) {
        self.cx.simulate_media_state(name.to_owned(), media);
        self.cx.run_until_parked();
    }

    /// A second on the view's clock.
    fn second(&mut self) {
        self.ticks.send(());
        self.cx.run_until_parked();
    }

    /// The chain at `now`: each run-out huddle booked for a moment up to it
    /// run, and a block that ran one reaching the view.
    fn pass(&mut self, now: u64) {
        self.now.set(now);
        let due_by = env(now).time;
        let mut ran = false;
        loop {
            self.book();
            let booked = &self.booked;
            let next = (0..booked.len())
                .filter(|at| booked[*at].0 <= due_by)
                .min_by_key(|at| booked[*at].0);
            let Some(next) = next else {
                break;
            };
            let (at, payload) = self.booked.remove(next);
            let op: Op = abi::decode(&payload).expect("a run-out");
            let scheduled = Env {
                height: at / 1000 + 1,
                time: at,
                cause: Cause::Scheduled { entry: 0 },
                ..env(now)
            }
            .from_program(huddle::PROGRAM, None);
            let ctx = self.chain.exec(scheduled);
            if let Err(refusal) = self.chain.attempt(|| Calls::execute(&ctx, op)) {
                panic!("a run-out refused: {refusal}");
            }
            ran = true;
        }
        if ran {
            self.wrote();
        }
    }

    fn book(&mut self) {
        for message in self.chain.take_emissions() {
            let Ok(scheduler_role::Op::Book {
                when: scheduler_role::When::Time(time),
                payload,
                ..
            }) = abi::decode(&message.payload)
            else {
                panic!("huddle emits only the bookings of its run-outs");
            };
            self.booked.push((time, payload));
        }
    }
}

#[derive(Default, Debug)]
struct Pieces {
    camera: Option<Option<LiveTrack>>,
    screen: Option<(Option<LiveTrack>, Option<LiveTrack>)>,
    microphone: Option<(Option<LiveTrack>, bool)>,
    voices: Vec<String>,
    everyone: Vec<(String, Vec<String>, Vec<String>)>,
    pictures: Vec<String>,
}

fn track(room: &str, name: String) -> Option<LiveTrack> {
    Some(LiveTrack {
        room: room.into(),
        name,
    })
}

fn waiting() -> MediaState {
    MediaState {
        status: MediaStatus::Live,
        track: TrackState::Waiting,
        ..MediaState::default()
    }
}

fn up() -> MediaState {
    MediaState {
        status: MediaStatus::Live,
        track: TrackState::Up { subscribers: 1 },
        ..MediaState::default()
    }
}

fn speaking(speaking: bool) -> MediaState {
    MediaState {
        status: MediaStatus::Live,
        speaking,
        ..up()
    }
}

/// The key of your microphone's piece.
fn mic(line: &Line) -> String {
    super::mic_key(&line.cx)
}

/// Ada calls: the ring is a card on the check, named for her; Answer joins
/// at once, the microphone on, both your pieces publishing into your own
/// tracks of her call, and the card gone.
#[test]
fn a_ring_is_a_card_on_the_check_and_answer_joins_at_once() {
    let mut line = line(false);
    assert!(line.cx.find(&format!("huddle-ring-{ADAS}")).is_none());
    // muted on the check: answering turns the microphone on
    line.cx.simulate_click("huddle-mic");
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    assert!(line.cx.has_text("ada is calling"), "{:?}", line.cx.texts());
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert_eq!(line.joins(), 1);
    assert!(line.cx.find("huddle-bar").is_some(), "in the room");
    let pieces = line.pieces();
    assert_eq!(pieces.camera, Some(track(ADAS, "cam/1".into())));
    assert_eq!(
        pieces.microphone,
        Some((track(ADAS, "mic/1".into()), false))
    );
    assert!(!line.cx.has_text("ada is calling"));
}

/// The microphone did not start before an earlier huddle, so that one was joined muted. Answering a
/// ring turns it on all the same: it is asked for again, and what it told then mutes nobody now.
#[test]
fn a_ring_answered_turns_on_a_microphone_that_did_not_start_before_the_last_huddle() {
    let mut line = line(false);
    let refused = mic(&line);
    line.tell(&refused, super::status(MediaStatus::Failed));
    for press in ["huddle-join", "huddle-leave", "huddle-check-private"] {
        line.cx.simulate_click(press);
        line.cx.run_until_parked();
    }
    assert_eq!(super::toggled(&line.cx, "huddle-mic"), Some(false));
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert_ne!(mic(&line), refused, "a new piece");
    assert_eq!(super::toggled(&line.cx, "huddle-mic"), Some(true));
    assert_eq!(
        line.pieces().microphone,
        Some((track(ADAS, "mic/1".into()), false))
    );
}

#[test]
fn nobody_can_answer_before_the_name_of_who_calls_is_read_or_cannot_be() {
    let ring = format!("huddle-ring-{ADAS}");
    for (touch, key) in [(false, ring.as_str()), (true, "huddle-incoming-caller")] {
        for refused in [false, true] {
            let mut line = line(touch);
            line.cx.host().never::<Ask<identity_role::Contract>>();
            line.block(
                ADA,
                Op::Start {
                    call: ADAS.into(),
                    invited: vec![ME],
                },
            );
            assert!(line.cx.find(key).is_none(), "not read yet");
            let host = line.cx.host();
            let calls = match refused {
                true => {
                    host.refuse::<Ask<identity_role::Contract>>("unavailable", "no node answered");
                    "account 2 is calling"
                }
                false => {
                    host.handle::<Ask<identity_role::Contract>>(|query| Ok(who_is_who(query)));
                    "ada is calling"
                }
            };
            host.answer_held::<Ask<identity_role::Contract>>();
            line.cx.run_until_parked();
            let seen = seen_in(&line.cx, key);
            assert!(seen.iter().any(|said| said == calls), "{seen:?}");
        }
    }
}

#[test]
fn a_way_back_into_a_call_says_whose_it_is_only_once_their_name_is_read_or_cannot_be() {
    for (touch, refused) in [(false, false), (false, true), (true, false), (true, true)] {
        let mut line = line(touch);
        let saved = line.cx.snapshot().expect("a snapshot");
        line.block(
            ADA,
            Op::Start {
                call: ADAS.into(),
                invited: vec![ME],
            },
        );
        line.block(ME, Op::Join { call: ADAS.into() });
        line.cx.host().never::<Ask<identity_role::Contract>>();
        line.view = line.cx.restore::<Huddle>(&saved).expect("restored");
        line.cx.host().stream::<HostSession>().send(Session {
            connected: true,
            chain_id: "lab#0a1b2c3d".into(),
            signer: "0102".into(),
            account: Some(ME),
            endpoint: String::new(),
            ..Default::default()
        });
        line.cx.run_until_parked();
        line.cx.simulate_click(&format!("huddle-return-{ADAS}"));
        line.cx.run_until_parked();
        let named = |line: &Line| {
            let join = line.cx.interactivity("huddle-join");
            join.aria.label.as_ref().map(ToString::to_string)
        };
        let numbered = "Return to account 2's huddle";
        assert_eq!(named(&line).as_deref(), Some(numbered), "it can be pressed");
        let titled = match touch {
            true => "huddle-check-heading",
            false => "huddle-head-heading",
        };
        for key in ["huddle-join", titled] {
            let seen = seen_in(&line.cx, key);
            assert!(!seen.iter().any(|said| said == numbered), "{key}: {seen:?}");
        }
        let host = line.cx.host();
        let back = match refused {
            true => {
                host.refuse::<Ask<identity_role::Contract>>("unavailable", "no node answered");
                numbered
            }
            false => {
                host.handle::<Ask<identity_role::Contract>>(|query| Ok(who_is_who(query)));
                "Return to ada's huddle"
            }
        };
        host.answer_held::<Ask<identity_role::Contract>>();
        line.cx.run_until_parked();
        assert_eq!(named(&line).as_deref(), Some(back));
        for key in ["huddle-join", titled] {
            let seen = seen_in(&line.cx, key);
            assert!(seen.iter().any(|said| said == back), "{key}: {seen:?}");
        }
    }
}

/// Decline takes the ring away at once and tells the program.
#[test]
fn decline_takes_the_ring_away() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-decline-{ADAS}"));
    line.cx.run_until_parked();
    assert!(!line.cx.has_text("ada is calling"));
    assert_eq!(
        line.sent.borrow().last(),
        Some(&Op::Decline { call: ADAS.into() })
    );
    assert!(line.cx.find("huddle-join").is_some(), "still on the check");
}

/// A link to a call (`call/<id>`, a ring's) joins it at once, from the
/// check.
#[test]
fn a_call_link_joins_at_once() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert_eq!(line.joins(), 1);
    assert!(line.cx.find("huddle-bar").is_some(), "in the room");
    assert_eq!(
        line.pieces().microphone,
        Some((track(ADAS, "mic/1".into()), false))
    );
}

/// A ring's end link (`call/<id>/leave`, opened when the answered call is
/// ended from the system's call screen) leaves that call as Leave does,
/// joining nothing first; an end for another call, or with no call, does
/// nothing. An end right behind its answer finds the call answered.
#[test]
fn an_end_link_leaves_its_call_and_no_other() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert_eq!(line.joins(), 1);

    // another call's end: still in Ada's
    line.route.send("call/call-old/leave".into());
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some(), "still in the room");
    assert!(
        !line
            .sent
            .borrow()
            .iter()
            .any(|op| matches!(op, Op::Leave { .. }))
    );

    line.route.send(format!("call/{ADAS}/leave"));
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().last(),
        Some(&Op::Leave { call: ADAS.into() })
    );
    assert_eq!(line.joins(), 1, "no Join on the way out");
    assert!(
        line.cx.find("huddle-check-private").is_some(),
        "browsing without capture"
    );
    let pieces = line.pieces();
    assert_eq!(pieces.camera, None, "publishing nothing");
    assert_eq!(pieces.microphone, None, "no hot mic");

    // out of every call: the same end again sends nothing
    let sent = line.sent.borrow().len();
    line.route.send(format!("call/{ADAS}/leave"));
    line.cx.run_until_parked();
    assert_eq!(line.sent.borrow().len(), sent);

    // answered and ended in one go: the end finds the answer still reading
    // the call, and calls it off; nothing is joined to be left
    line.route.send(format!("call/{ADAS}"));
    line.route.send(format!("call/{ADAS}/leave"));
    line.cx.run_until_parked();
    assert_eq!(line.sent.borrow().len(), sent, "{:?}", line.sent.borrow());
    assert!(
        line.cx.find("huddle-check-private").is_some(),
        "browsing without capture"
    );
    assert_eq!(line.pieces().microphone, None, "no hot mic");
}

fn who_is_who(query: identity_role::Query) -> identity_role::Reply {
    let person = |number, name: &str| identity_role::Profile {
        number,
        name: name.into(),
        kind: identity_role::Kind::User,
    };
    let people = [person(ME, "me"), person(ADA, "ada"), person(BO, "bo")];
    let answer = identity_role::mock::found(&people.map(identity_role::Known::from), &query);
    answer.unwrap_or_else(|| panic!("unexpected identity query: {query:?}"))
}

#[test]
fn the_people_to_invite_who_did_not_come_say_why_and_are_asked_for_again() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.host().never::<Ask<identity_role::Contract>>();
    line.cx.simulate_click("huddle-invite");
    line.cx.run_until_parked();
    assert!(line.cx.is_reading(say!(looking_for_people)));
    line.cx
        .host()
        .refuse::<Ask<identity_role::Contract>>("unavailable", "no node answered");
    line.cx.host().answer_held::<Ask<identity_role::Contract>>();
    line.cx.run_until_parked();
    assert!(
        line.cx.has_text("no node answered"),
        "{:?}",
        line.cx.texts()
    );
    line.cx
        .host()
        .handle::<Ask<identity_role::Contract>>(|query| Ok(who_is_who(query)));
    line.cx.simulate_click("huddle-menu-1");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("bo"), "{:?}", line.cx.texts());
    assert!(!line.cx.has_text("no node answered"));
}

/// Invite in a room with no call starts one, ringing whoever was picked,
/// under the id the host mints, and joins it through the app's node; the
/// pieces then publish into it. The tracks' `Waiting` sends no Join beside
/// that one, however many say it; one more once a track was up and waits
/// again.
#[test]
fn invite_starts_a_call_and_a_waiting_track_sends_one_join() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(line.pieces().microphone, Some((None, false)), "no call yet");
    line.cx.simulate_click("huddle-invite");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("bo"), "{:?}", line.cx.texts());
    assert!(!line.cx.has_text("me"), "you are not listed");
    // ada, then bo: you are not on the list
    line.cx.simulate_click("huddle-menu-1");
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().as_slice(),
        [
            Op::StartIn {
                call: MINTED.into(),
                place: huddle::Place {
                    channel: "dm-1-3".into(),
                    thread: None,
                },
                invited: vec![BO],
            },
            joined(MINTED),
        ]
    );
    assert!(
        line.posted.borrow().is_empty(),
        "two people's room takes sealed posts alone"
    );
    assert_eq!(
        line.pieces().microphone,
        Some((track(MINTED, "mic/1".into()), false))
    );
    let tracks = line.tracks();
    tracks.send(Watching::Waiting);
    line.cx.run_until_parked();
    let key = mic(&line);
    line.tell(&key, waiting());
    assert_eq!(line.joins(), 1, "one Join for the Waiting");
    line.tell(&key, up());
    line.tell(&key, waiting());
    line.tell(&key, waiting());
    assert_eq!(line.joins(), 2, "one more for the next");
    // asked in, Bo is rung: no one else is in the room yet
    assert!(line.cx.has_text("00:00 \u{b7} only you"));
}

/// In a call, muting keeps the microphone's piece and its track (your
/// presence), muted; leaving says Leave and goes back to the check.
#[test]
fn muted_in_a_call_you_stay_in_it_and_leave_leaves_it() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-mic");
    assert_eq!(
        line.pieces().microphone,
        Some((track(ADAS, "mic/1".into()), true))
    );
    line.cx.simulate_click("huddle-leave");
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().last(),
        Some(&Op::Leave { call: ADAS.into() })
    );
    assert!(
        line.cx.find("huddle-entry").is_some(),
        "browsing without capture"
    );
    assert_eq!(line.pieces().camera, None, "publishing nothing");
}

/// Sharing alone, you see your own screen on the stage, said to be yours, and
/// your tile beside it; stopping takes both away. While the system still asks
/// you which screen, nothing says you share one.
#[test]
fn your_shared_screen_fills_the_stage_while_you_share() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-sharing-yours").is_none());
    line.cx.simulate_click("huddle-share");
    line.cx.run_until_parked();
    assert!(line.pieces().screen.is_some());
    assert!(line.cx.find("huddle-sharing-yours").is_none());
    let is_struck = |line: &Line| super::struck(&line.cx, "huddle-share");
    let is_said = |line: &Line| super::toggled(&line.cx, "huddle-share");
    assert_eq!(is_struck(&line), [false], "there is nothing to stop yet");
    assert_eq!(is_said(&line), Some(false), "nor is it said to be on");
    line.tell("huddle-own-screen", up());
    assert_eq!(is_struck(&line), [true]);
    assert_eq!(is_said(&line), Some(true));
    assert!(line.cx.find("huddle-sharing-yours").is_some());
    assert!(line.cx.find("huddle-tile-you").is_some());
    line.cx.simulate_click("huddle-share");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-sharing-yours").is_none());
    assert_eq!(line.pieces().screen, None);
}

/// Your screen's sound waiting for its grant asks for the row, though the
/// picture's track is up: a row written before the sound was granted.
#[test]
fn a_waiting_sound_asks_for_the_row_while_the_picture_is_up() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert_eq!(line.joins(), 1);
    line.cx.simulate_click("huddle-share");
    line.cx.run_until_parked();
    assert_eq!(
        line.pieces().screen,
        Some((
            track(ADAS, "screen/1".into()),
            track(ADAS, "sound/1".into())
        ))
    );
    line.tell("huddle-own-screen", up());
    let asked = line.joins();
    let sound_waits = MediaState {
        audio: TrackState::Waiting,
        ..up()
    };
    line.tell("huddle-own-screen", sound_waits);
    assert_eq!(line.joins(), asked + 1, "the sound's Waiting asks");
}

/// A locked phone gives the view no turn, so the app has to know beforehand whom to play.
#[test]
fn whoever_comes_into_the_call_later_is_heard_with_no_turn_of_the_view() {
    for touch in [false, true] {
        assert!(line(touch).pieces().everyone.is_empty(), "in no call");
        let (line, ..) = in_adas_call(touch);
        let pieces = line.pieces();
        assert!(pieces.voices.is_empty(), "nobody is up yet");
        let [(room, hears, except)] = &pieces.everyone[..] else {
            panic!("one piece for the whole room: {pieces:?}");
        };
        let plays = |name: String| {
            hears.iter().any(|start| name.starts_with(start.as_str())) && !except.contains(&name)
        };
        assert_eq!(room, ADAS);
        assert!(plays(huddle::microphone_track(BO)));
        assert!(plays(huddle::sound_track(BO)));
        assert!(plays(huddle::voice_track(BO)));
        assert!(!plays(huddle::microphone_track(ME)));
        assert!(!plays(huddle::sound_track(ME)));
        assert!(!plays(huddle::voice_track(ME)));
        assert!(!plays(huddle::camera_track(BO)));
        assert!(!plays(huddle::screen_track(BO)));
        assert!(!plays(voice_agents_trait::words_track(BO)));
    }
}

/// The sound of a screen someone shares plays beside their voice while its
/// track is up.
#[test]
fn a_shared_screens_sound_plays_while_its_track_is_up() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let tracks = line.tracks();
    line.arrives(&tracks, ME);
    line.arrives(&tracks, ADA);
    line.announce(&tracks, huddle::sound_track(ADA), ADA, true);
    assert_eq!(line.pieces().voices, ["mic/2", "sound/2"]);
    line.announce(&tracks, huddle::sound_track(ADA), ADA, false);
    assert_eq!(line.pieces().voices, ["mic/2"]);
}

#[test]
fn someone_who_joined_is_counted_and_named_before_their_voice_is_up() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let tracks = line.tracks();
    // your own track, announced to you too, is not another person
    line.arrives(&tracks, ME);
    assert!(line.cx.has_text("00:00 \u{b7} 2"), "{:?}", line.cx.texts());
    assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
    let not_connected = "Not connected";
    assert!(!line.cx.has_text(not_connected), "you connect yet");
    let key = mic(&line);
    line.tell(&key, up());
    assert!(line.cx.has_text(not_connected), "{:?}", line.cx.texts());
    line.cx.simulate_click("huddle-count");
    assert_eq!(
        line.cx.interactivity("huddle-here-2").aria.label.as_deref(),
        Some("ada, not connected")
    );
    line.cx.simulate_key_down("huddle-menu", "escape");
    line.arrives(&tracks, ADA);
    assert!(line.cx.has_text("00:00 \u{b7} 2"), "{:?}", line.cx.texts());
    assert!(!line.cx.has_text(not_connected), "she is heard");
    assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
    assert_eq!(line.pieces().voices, ["mic/2"]);
    assert!(line.pieces().pictures.is_empty(), "no camera up: her face");
    assert!(line.cx.has_text("ada"));
    line.announce(&tracks, "cam/2".into(), ADA, true);
    assert_eq!(line.pieces().pictures, ["cam/2"]);
    assert_eq!(
        line.cx.interactivity("huddle-count").aria.label.as_deref(),
        Some("2 in the huddle")
    );
    line.announce(&tracks, "mic/2".into(), ADA, false);
    assert!(line.pieces().voices.is_empty());
    assert!(line.cx.has_text(not_connected), "her way broke");
    line.block(ADA, Op::Leave { call: ADAS.into() });
    assert!(line.cx.has_text("00:00 \u{b7} only you"), "she left");
    assert_eq!(line.tiles(), ["huddle-tile-you"]);
    let alone = "Only you are here. Invite someone, or copy the link.";
    assert!(line.cx.has_text(alone), "{:?}", line.cx.texts());
}

/// The main tile (the stage's first) goes to who speaks and stays theirs
/// until they stop, then to the last to start; never you with others there.
#[test]
fn the_speaker_takes_the_main_tile() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME, BO],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    line.arrives(&tracks, BO);
    assert_eq!(
        line.tiles(),
        ["huddle-tile-2", "huddle-tile-3", "huddle-tile-you"],
        "before anyone speaks, the first other"
    );
    // you speak: you stay last
    let key = mic(&line);
    line.tell(&key, speaking(true));
    assert_eq!(line.tiles()[0], "huddle-tile-2");
    line.tell("huddle-voice-3", speaking(true));
    assert_eq!(line.tiles()[0], "huddle-tile-3");
    line.tell("huddle-voice-2", speaking(true));
    for _ in 0..3 {
        line.second();
    }
    assert_eq!(line.tiles()[0], "huddle-tile-3", "held while Bo speaks");
    line.tell("huddle-voice-3", speaking(false));
    assert_eq!(line.tiles()[0], "huddle-tile-2", "handed on as Bo stops");
    line.tell("huddle-voice-3", speaking(true));
    assert_eq!(line.tiles()[0], "huddle-tile-2", "held while Ada speaks");
    line.tell("huddle-voice-3", speaking(false));
    line.tell("huddle-voice-2", speaking(false));
    assert_eq!(
        line.tiles()[0],
        "huddle-tile-2",
        "quiet, the holder keeps it"
    );
    line.tell("huddle-voice-3", speaking(true));
    assert_eq!(line.tiles()[0], "huddle-tile-3", "until someone starts");
}

/// Seven in the call: six on the stage, you among them, and "+1".
#[test]
fn seven_in_a_call_are_six_tiles_and_one_more() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let tracks = line.tracks();
    for who in 2..8 {
        line.arrives(&tracks, who);
    }
    assert!(line.cx.has_text("00:00 \u{b7} 7"));
    assert_eq!(line.tiles().len(), 6, "{:?}", line.tiles());
    assert!(line.tiles().contains(&"huddle-tile-you".to_owned()));
    assert!(line.cx.has_text("+1"));
    // everyone is heard, on the stage or not
    assert_eq!(line.pieces().voices.len(), 6);
    // and named by either count
    for opener in ["huddle-more", "huddle-count"] {
        assert!(!line.cx.has_text("In this huddle \u{b7} 7"));
        line.cx.simulate_click(opener);
        assert!(line.cx.has_text("In this huddle \u{b7} 7"));
        for who in 2..8 {
            assert!(line.cx.find(&format!("huddle-here-{who}")).is_some());
        }
        assert!(line.cx.find("huddle-here-you").is_some());
        line.cx.simulate_key_down("huddle-menu", "escape");
        assert!(line.cx.find("huddle-here").is_none());
        assert_eq!(super::focused(&line.cx).as_deref(), Some(opener));
    }
}

/// A phone's stage holds one of the others, so the rest are named by its count.
#[test]
fn a_phones_count_opens_the_names_of_everyone_here() {
    let (mut line, tracks, _) = in_adas_call(true);
    line.arrives(&tracks, ADA);
    line.arrives(&tracks, BO);
    line.cx.simulate_click("huddle-more");
    assert!(
        line.cx.has_text("In this huddle \u{b7} 3"),
        "{:?}",
        line.cx.texts()
    );
    let names = [ADA, BO].map(|who| line.cx.find(&format!("huddle-here-{who}")).is_some());
    assert_eq!(names, [true, true]);
    line.cx.simulate_back();
    assert!(line.cx.find("huddle-here").is_none());
    assert!(line.cx.find("huddle-more").is_some(), "still in the call");
}

#[test]
fn what_an_ended_call_said_is_not_on_the_check_of_the_next() {
    for touch in [false, true] {
        for next in ["huddle-create-public", "huddle-check-private"] {
            let (mut line, tracks, _) = in_adas_call(touch);
            line.block(ADA, Op::End { call: ADAS.into() });
            tracks.refuse("not_granted", "the grant was taken back");
            line.cx.run_until_parked();
            assert!(line.cx.has_text("The call ended."));
            line.cx.simulate_click(next);
            line.cx.run_until_parked();
            assert!(line.cx.find("huddle-join").is_some());
            assert!(!line.cx.has_text("The call ended."), "{next}");
        }
    }
}

#[test]
fn what_an_ended_call_said_is_not_at_the_door_of_the_next() {
    const BOS: &str = "call-bo";
    for touch in [false, true] {
        let (mut line, tracks, _) = in_adas_call(touch);
        line.block(ADA, Op::End { call: ADAS.into() });
        tracks.refuse("not_granted", "the grant was taken back");
        line.cx.run_until_parked();
        assert!(line.cx.has_text("The call ended."));
        let alone = Op::Start {
            call: BOS.into(),
            invited: vec![],
        };
        line.block(BO, alone);
        line.route.send(format!("call/{BOS}"));
        line.cx.run_until_parked();
        let texts = line.cx.texts();
        assert!(line.cx.find("huddle-door").is_some(), "{texts:?}");
        assert!(!line.cx.has_text("The call ended."), "{texts:?}");
    }
}

/// The node ends the room's track list `not_granted` (the caller ended
/// the call, and your grant went): back to the check, with why.
#[test]
fn a_call_ended_under_you_says_so() {
    let (mut line, tracks, _) = in_adas_call(false);
    line.block(ADA, Op::End { call: ADAS.into() });
    tracks.refuse("not_granted", "the grant was taken back");
    line.cx.run_until_parked();
    assert!(
        line.cx.find("huddle-check-private").is_some(),
        "browsing without capture"
    );
    assert!(line.cx.has_text("The call ended."));
}

fn in_adas_call(touch: bool) -> (Line, StreamSender<LiveTracks>, String) {
    let mut line = line(touch);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    let answer = match touch {
        true => "huddle-answer".to_owned(),
        false => format!("huddle-answer-{ADAS}"),
    };
    line.cx.simulate_click(&answer);
    line.cx.run_until_parked();
    let (tracks, key) = (line.tracks(), mic(&line));
    (line, tracks, key)
}

fn gone(code: &str) -> MediaState {
    MediaState {
        status: MediaStatus::Gone,
        track: TrackState::Ended { code: code.into() },
        ..MediaState::default()
    }
}

#[test]
fn a_lost_way_to_the_node_is_no_ones_leaving() {
    for touch in [false, true] {
        let (mut line, tracks, key) = in_adas_call(touch);
        line.tell(&key, up());
        line.arrives(&tracks, ADA);
        line.tell("huddle-voice-2", speaking(false));
        line.cx.simulate_click("huddle-mic");
        let sent = line.sent.borrow().len();

        tracks.refuse("live_unavailable", "the node was not reached");
        line.cx.run_until_parked();
        line.tell(&key, gone("live_unavailable"));
        assert!(line.cx.find("huddle-leave").is_some(), "still in the call");
        assert!(line.cx.has_text("Reconnecting"), "{:?}", line.cx.texts());
        assert!(
            line.cx.find("huddle-solo").is_none(),
            "no one is known to have left"
        );
        assert_eq!(line.sent.borrow().len(), sent, "no Leave is said");
        assert!(!tracks.subscribed());

        line.tell(&key, up());
        assert_eq!(tracks.subscriptions(), 1, "the list is followed again");
        line.arrives(&tracks, ADA);
        line.tell("huddle-voice-2", speaking(false));
        assert!(
            line.cx.find("huddle-network").is_none(),
            "{:?}",
            line.cx.texts()
        );
        let (_, muted) = line.pieces().microphone.expect("your microphone's piece");
        assert!(muted, "muted as you left it");
    }
}

#[test]
fn a_first_way_in_is_connecting_and_says_when_there_is_none_yet() {
    let (mut line, _tracks, key) = in_adas_call(false);
    line.tell(&key, waiting());
    assert!(line.cx.has_text("Connecting"), "{:?}", line.cx.texts());
    line.tell(&key, gone("live_unavailable"));
    assert!(
        line.cx.has_text(say!(call_cant_be_reached_through)),
        "{:?}",
        line.cx.texts()
    );
    line.tell(&key, up());
    assert!(line.cx.find("huddle-network").is_none());
    line.tell(&key, waiting());
    assert!(line.cx.has_text("Reconnecting"), "{:?}", line.cx.texts());
}

#[test]
fn a_picture_that_cannot_be_sent_is_the_cameras_trouble_and_the_call_goes_on() {
    let (mut line, _tracks, key) = in_adas_call(false);
    line.tell(&key, up());
    let unsent = MediaState {
        status: MediaStatus::Unsupported,
        detail: "no picture sent: the encoder broke".into(),
        ..MediaState::default()
    };
    line.tell("huddle-camera-0", unsent);
    assert!(
        line.cx.find("huddle-leave").is_some(),
        "{:?}",
        line.cx.texts()
    );
    assert_eq!(
        line.pieces().camera,
        None,
        "the camera is let go until Try again"
    );
    assert!(line.pieces().microphone.is_some());
}

#[test]
fn a_voice_the_node_opened_is_through_before_it_says_a_word() {
    let (mut line, tracks, key) = in_adas_call(false);
    line.tell(&key, up());
    line.arrives(&tracks, ADA);
    let silent = MediaState {
        status: MediaStatus::Starting,
        ..up()
    };
    line.tell("huddle-voice-2", silent);
    assert!(
        line.cx.find("huddle-network").is_none(),
        "{:?}",
        line.cx.texts()
    );
}

#[test]
fn a_tile_says_what_of_a_person_does_not_reach_you_and_shows_their_face() {
    let (mut line, tracks, key) = in_adas_call(false);
    line.tell(&key, up());
    line.arrives(&tracks, ADA);
    line.tell("huddle-voice-2", speaking(false));
    line.announce(&tracks, huddle::camera_track(ADA), ADA, true);
    assert_eq!(line.pieces().pictures, ["cam/2"]);
    assert!(
        line.cx.has_text(say!(no_picture_yet)),
        "{:?}",
        line.cx.texts()
    );
    line.tell("huddle-picture-2", up());
    assert!(!line.cx.has_text(say!(no_picture_yet)));
    line.tell("huddle-picture-2", gone("publisher_gone"));
    assert!(
        line.cx.has_text(say!(picture_lost)),
        "{:?}",
        line.cx.texts()
    );
    line.tell("huddle-voice-2", gone("publisher_gone"));
    assert!(
        line.cx.has_text(say!(cant_be_heard)),
        "{:?}",
        line.cx.texts()
    );
}

#[test]
fn whoever_opens_another_microphone_is_seen_all_along() {
    let (mut line, tracks, key) = in_adas_call(false);
    line.tell(&key, up());
    line.arrives(&tracks, ADA);
    line.announce(&tracks, huddle::camera_track(ADA), ADA, true);
    line.tell("huddle-picture-2", up());
    let shows_her_picture = |line: &Line| {
        assert_eq!(line.pieces().pictures, ["cam/2"]);
        assert!(
            !line.cx.has_text(say!(no_picture_yet)),
            "{:?}",
            line.cx.texts()
        );
    };
    shows_her_picture(&line);
    line.announce(&tracks, huddle::microphone_track(ADA), ADA, false);
    line.arrives(&tracks, ADA);
    shows_her_picture(&line);
    line.announce(&tracks, huddle::camera_track(ADA), ADA, true);
    shows_her_picture(&line);
}

/// A person's track says so in the network row until it comes through.
#[test]
fn a_track_not_through_yet_says_connecting() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let key = mic(&line);
    line.tell(&key, up());
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    assert!(line.cx.has_text("Connecting"), "{:?}", line.cx.texts());
    line.tell("huddle-voice-2", speaking(false));
    assert!(line.cx.find("huddle-network").is_none());
}

#[test]
fn a_call_says_what_is_wrong_with_your_speaker_for_as_long_as_it_holds() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let key = mic(&line);
    line.tell(&key, up());
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    line.tell("huddle-voice-2", speaking(false));
    assert!(line.cx.find("huddle-network").is_none());
    let muted_and_back = MediaState {
        status: MediaStatus::Gone,
        detail: "publisher_gone".into(),
        ..up()
    };
    line.tell("huddle-voice-2", muted_and_back);
    assert!(
        line.cx.find("huddle-network").is_none(),
        "what a person's track says is not said of your speaker"
    );
    let elsewhere = MediaState {
        speaker_problem: "On the system's speaker.".into(),
        ..speaking(false)
    };
    line.tell("huddle-voice-2", elsewhere);
    assert!(line.cx.has_text("On the system's speaker."));
    line.tell("huddle-voice-2", speaking(false));
    assert!(line.cx.find("huddle-network").is_none());
}

#[test]
fn the_tiles_keep_the_stage_under_what_the_network_says() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let key = mic(&line);
    line.tell(&key, up());
    let yours = pieces(&line.cx);
    assert!(yours.1.is_some(), "your microphone is on the stage");
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    line.tell(
        "huddle-voice-2",
        MediaState {
            status: MediaStatus::Starting,
            ..MediaState::default()
        },
    );
    let stage = line.cx.node("huddle-stage");
    let mut says_it = false;
    walk(stage, &mut |node| {
        says_it |= node.identity().and_then(|id| id.name()) == Some("huddle-network");
    });
    assert!(says_it, "over the stage, not in a row that takes from it");
    let ada_tile = format!("huddle-tile-{ADA}");
    for key in ["huddle-tile-you", ada_tile.as_str()] {
        let style = line.cx.style(key);
        assert_eq!(style.size.height, None, "{key} is as tall as its row");
        assert_eq!(style.flex_grow, Some(1.), "{key} shares its row");
    }
    assert_eq!(rows(&line.cx), Some(1), "side by side");
    assert_eq!(
        pieces(&line.cx),
        yours,
        "your pieces keep their path as she is heard"
    );
    line.cx
        .simulate_bounds("huddle-grid-at", (24., 24.), (300., 600.));
    line.cx.run_until_parked();
    assert_eq!(
        rows(&line.cx),
        Some(2),
        "one above the other on a tall stage"
    );
    assert_eq!(
        pieces(&line.cx),
        yours,
        "your pieces keep their path stacked"
    );
}

fn pieces(cx: &TestAppContext) -> (Option<Vec<String>>, Option<Vec<String>>) {
    (path_to(cx, is_camera), path_to(cx, is_microphone))
}

fn rows(cx: &TestAppContext) -> Option<usize> {
    fn yours(node: &Node) -> bool {
        let name = node.identity().and_then(|id| id.name().map(str::to_owned));
        name.as_deref() == Some("huddle-tile-you")
    }
    fn holds_you(node: &Node) -> bool {
        node.children().iter().any(yours)
    }
    fn grid(node: &Node) -> Option<usize> {
        if node.children().iter().any(holds_you) {
            return Some(node.children().len());
        }
        node.children().iter().find_map(grid)
    }
    grid(cx.root())
}

/// On a phone a ring takes the whole screen; Answer joins at once, in
/// place.
#[test]
fn on_a_phone_a_ring_is_the_whole_screen() {
    let mut line = line(true);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME, BO],
        },
    );
    assert!(line.cx.has_text("ada is calling"), "{:?}", line.cx.texts());
    assert!(line.cx.has_text("Huddle with 3 people"));
    assert!(
        line.cx.find("huddle-join").is_none(),
        "the check is under it"
    );
    line.cx.simulate_click("huddle-answer");
    line.cx.run_until_parked();
    assert_eq!(line.joins(), 1);
    assert!(line.cx.find("huddle-bar").is_some(), "in the room");
    assert_eq!(
        line.pieces().microphone,
        Some((track(ADAS, "mic/1".into()), false))
    );
    // Ada is there: she fills the stage, you a thumbnail
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    assert_eq!(line.tiles(), ["huddle-tile-2", "huddle-tile-you"]);
}

/// Each view runs until neither has anything left from the other: what
/// one frame asks of the relay lands in the other's host.
fn settle(lines: &mut [&mut Line]) {
    for _ in 0..4 {
        for line in lines.iter_mut() {
            line.cx.run_until_parked();
        }
    }
}

/// Two views in one call over the test relay, each its own account on one
/// chain: Ada rings me from her room's Invite and I answer; each plays the
/// other's voice on their tile. Ada leaving ends her track under me and
/// takes her tile away; I stay in the call alone.
#[test]
fn two_views_call_each_other_over_the_relay() {
    let (chain, now) = (MockHost::default(), Rc::new(Cell::new(1_000)));
    let mut me = seated(ME, chain.clone(), now.clone(), false);
    let mut ada = seated(ADA, chain, now, false);
    let relay = Relay::new();
    relay.link(&me.cx).link(&ada.cx);
    // the rows the call's Start writes: each one asked in, never `*`
    relay.hold(MINTED);
    for who in [ME, ADA] {
        relay.grant(MINTED, Some(who), huddle::seat());
    }

    ada.cx.simulate_click("huddle-join");
    ada.cx.simulate_click("huddle-invite");
    ada.cx.run_until_parked();
    // me, then bo: Ada is not on her own list
    ada.cx.simulate_click("huddle-menu-0");
    ada.wrote();
    me.wrote();
    let alone = pieces(&ada.cx);
    let answer = format!("huddle-answer-{MINTED}");
    assert!(me.cx.has_text("ada is calling"), "{:?}", me.cx.texts());
    me.cx.simulate_click(&answer);
    settle(&mut [&mut me, &mut ada]);

    assert_eq!(me.pieces().voices, ["mic/2"]);
    assert_eq!(ada.pieces().voices, ["mic/1"]);
    assert!(me.tiles().contains(&"huddle-tile-2".to_owned()));
    assert!(ada.tiles().contains(&"huddle-tile-1".to_owned()));
    assert_eq!(pieces(&ada.cx), alone, "no device opens again beside me");
    assert_eq!(
        (me.joins(), ada.joins()),
        (1, 1),
        "each named its node once"
    );

    ada.cx.simulate_click("huddle-leave");
    relay.revoke(MINTED, Some(ADA));
    settle(&mut [&mut me, &mut ada]);
    me.wrote();
    assert_eq!(
        ada.sent.borrow().last(),
        Some(&Op::Leave {
            call: MINTED.into()
        })
    );
    assert!(me.pieces().voices.is_empty(), "her voice ended");
    assert!(!me.tiles().contains(&"huddle-tile-2".to_owned()));
    assert!(me.cx.find("huddle-leave").is_some(), "still in the call");
}

/// A ring runs out on the chain's clock: an invitee who never answered a
/// call that goes on without them sees its card go once the ring is asked
/// again.
#[test]
fn a_ring_that_ran_out_is_no_card() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME, BO],
        },
    );
    line.block(BO, Op::Join { call: ADAS.into() });
    let card = format!("huddle-ring-{ADAS}");
    assert!(line.cx.find(&card).is_some(), "ringing");
    line.pass(1_000 + 105);
    assert!(line.cx.find(&card).is_none(), "{:?}", line.cx.texts());
}

/// A link to a call its caller ended, or to no call, says so where calls are started and found,
/// and joins nothing.
#[test]
fn a_link_to_an_ended_or_unknown_call_says_so_where_calls_are_found() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.block(ADA, Op::End { call: ADAS.into() });
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-join").is_none(), "nothing to join");
    assert!(line.cx.find("huddle-create-public").is_some());
    assert!(line.cx.has_text("The call ended."), "{:?}", line.cx.texts());
    line.route.send("call/nowhere".into());
    line.cx.run_until_parked();
    assert!(line.cx.has_text("There is no such call."));
    line.route.send("nowhere".into());
    line.cx.run_until_parked();
    assert!(line.cx.has_text("This link opens nothing here: nowhere"));
    assert!(line.sent.borrow().is_empty(), "{:?}", line.sent.borrow());
}

#[test]
fn a_link_to_no_call_leaves_you_in_the_one_you_are_in() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    let key = mic(&line);
    line.tell(&key, up());
    let sent = line.sent.borrow().len();
    line.route.send("call/nowhere".into());
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some(), "still in Ada's call");
    assert!(line.cx.has_text("There is no such call."));
    line.route.send("nowhere".into());
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-bar").is_some(), "still in Ada's call");
    assert!(line.cx.has_text("This link opens nothing here: nowhere"));
    assert_eq!(line.sent.borrow().len(), sent, "{:?}", line.sent.borrow());
}

#[test]
fn a_call_ended_under_you_unfloats_and_leaves_nothing_to_leave() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx
        .host()
        .refuse::<LiveTracks>("not_granted", "the room is gone");
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert!(
        line.cx.find("huddle-check-private").is_some(),
        "browsing without capture"
    );
    assert_eq!(
        line.cx.host().requests::<HostUnfloat>().len(),
        1,
        "back on the desk"
    );
    assert!(
        line.cx
            .host()
            .requests::<view::methods::HostNavigate>()
            .is_empty()
    );
    let leave = Op::Leave { call: ADAS.into() };
    assert!(!line.sent.borrow().contains(&leave));
    assert_eq!(farewell(&line), None, "nothing left to leave");
}

/// What the host holds to send for the view once its instance ends.
fn farewell(line: &Line) -> Option<Op> {
    let left = line.cx.host().requests::<OpFarewell>().pop()??;
    assert_eq!(left.target, huddle::PROGRAM);
    Some(view::methods::decode(&left.body).expect("the farewell is one of huddle's ops"))
}

/// Nothing of the view runs as its window closes, so the host holds your Leave from the moment
/// you are in a call until you are out of it.
#[test]
fn the_host_holds_your_leave_as_long_as_you_are_in_a_call() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    assert_eq!(farewell(&line), None, "a ring is no call you are in");
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert_eq!(farewell(&line), Some(gone_from(ADAS)));
    line.cx.simulate_click("huddle-leave");
    line.cx.run_until_parked();
    assert_eq!(farewell(&line), None, "you left it yourself");
}

/// You leave the room before the Start of your call lands: the call is
/// left at once, so no one is rung into an empty room.
#[test]
fn a_start_landing_after_you_left_says_leave() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    let view = line.view.clone();
    line.cx.update(&view, |view, _, cx| view.invite(ADA, cx));
    // the minted id lands, and Start goes out; its answer is still owed
    for _ in 0..8 {
        if !line.sent.borrow().is_empty() {
            break;
        }
        line.cx.tick(Vec::new());
    }
    let leave = Op::Leave {
        call: MINTED.into(),
    };
    assert_eq!(
        farewell(&line),
        Some(gone_from(MINTED)),
        "it is held before Start lands"
    );
    line.cx.update(&view, |view, _, cx| view.leave(cx));
    line.cx.run_until_parked();
    assert_eq!(farewell(&line), None, "taken back once the Leave landed");
    let start = Op::StartIn {
        call: MINTED.into(),
        place: huddle::Place {
            channel: "dm-1-2".into(),
            thread: None,
        },
        invited: vec![ADA],
    };
    assert_eq!(line.sent.borrow().as_slice(), [start, leave]);
    let call = Calls::query(
        &line.chain.query(env(line.now.get())),
        huddle::Query::Call { id: MINTED.into() },
    );
    let Ok(huddle::Reply::Call(Some(call))) = call else {
        panic!("the call is kept");
    };
    assert!(call.ended.is_some(), "no one is rung into it");
}

#[test]
fn a_note_on_your_join_is_said_until_you_are_in() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx
        .host()
        .refuse::<Submit<Calls>>("unavailable", "the node is away");
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    let note = "The call did not go through: the node is away";
    assert!(line.cx.has_text(note), "{:?}", line.cx.texts());
    let key = mic(&line);
    line.tell(&key, waiting());
    for _ in 0..60 {
        line.second();
    }
    assert!(line.cx.has_text(note), "it is why the track waits");
    line.tell(&key, up());
    assert!(!line.cx.has_text(note), "you are in");
    assert!(line.cx.find("huddle-leave").is_some(), "still in the room");
}

#[test]
fn a_call_that_met_a_connection_that_gave_way_says_so_in_a_persons_words() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.host().refuse::<Submit<Calls>>(
        view::methods::refusal::STALE_CONNECTION,
        "view belongs to a previous network connection",
    );
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    let note = "The call did not go through: The app had just reconnected. Try again.";
    assert!(line.cx.has_text(note), "{:?}", line.cx.texts());
}

fn refused_in_your_call(line: &mut Line) -> &'static str {
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    line.cx
        .host()
        .refuse::<Submit<huddle::Huddle>>("wrong_state", "too many are in it");
    "The call did not go through: too many are in it"
}

#[test]
fn a_refused_invite_is_said_until_it_was_read_or_closed_or_until_they_are_in() {
    let mut line = line(false);
    let note = refused_in_your_call(&mut line);
    let tracks = line.tracks();
    let invites = |line: &mut Line| {
        let view = line.view.clone();
        line.cx.update(&view, |view, _, cx| view.invite(BO, cx));
        line.cx.run_until_parked();
        assert!(line.cx.has_text(note), "{:?}", line.cx.texts());
    };
    invites(&mut line);
    for _ in 0..4 {
        line.second();
    }
    assert!(line.cx.has_text(note), "{:?}", line.cx.texts());
    line.second();
    assert!(!line.cx.has_text(note), "read");
    invites(&mut line);
    line.cx.simulate_click("huddle-note-close");
    assert!(!line.cx.has_text(note), "closed");
    invites(&mut line);
    line.arrives(&tracks, ADA);
    assert!(line.cx.has_text(note), "it was not about ada");
    line.arrives(&tracks, BO);
    assert!(!line.cx.has_text(note), "bo is in");
}

#[test]
fn a_refused_answer_to_a_knock_is_said_until_no_one_knocks() {
    let mut line = line(false);
    let note = refused_in_your_call(&mut line);
    let knock = Op::Knock {
        call: MINTED.into(),
    };
    line.block(BO, knock);
    line.cx.simulate_click(&format!("huddle-admit-{BO}"));
    line.cx.run_until_parked();
    assert!(line.cx.has_text(note), "{:?}", line.cx.texts());
    let leave = Op::Leave {
        call: MINTED.into(),
    };
    line.block(BO, leave);
    assert!(!line.cx.has_text(note), "bo went away");
}

/// The room lists tracks in no set order: Ada's camera up before her
/// microphone (her row first lets her publish the camera alone) still
/// shows her picture once her microphone brings her in.
#[test]
fn a_camera_heard_before_its_microphone_still_shows() {
    let (chain, now) = (MockHost::default(), Rc::new(Cell::new(1_000)));
    let mut me = seated(ME, chain.clone(), now.clone(), false);
    let mut ada = seated(ADA, chain, now, false);
    let relay = Relay::new();
    relay.link(&me.cx).link(&ada.cx);
    relay.hold(MINTED);
    relay.grant(MINTED, Some(ME), huddle::seat());
    let camera_only = ::program::live::Grant {
        publish: vec!["cam/{account}".into()],
        subscribe: vec!["*".into()],
    };
    relay.grant(MINTED, Some(ADA), camera_only);

    ada.cx.simulate_click("huddle-join");
    ada.cx.simulate_click("huddle-invite");
    ada.cx.run_until_parked();
    ada.cx.simulate_click("huddle-menu-0");
    ada.wrote();
    me.wrote();
    me.cx.simulate_click(&format!("huddle-answer-{MINTED}"));
    settle(&mut [&mut me, &mut ada]);
    assert!(
        me.pieces().voices.is_empty(),
        "her microphone is not up yet"
    );

    relay.grant(MINTED, Some(ADA), huddle::seat());
    settle(&mut [&mut me, &mut ada]);
    assert_eq!(me.pieces().voices, ["mic/2"]);
    assert_eq!(me.pieces().pictures, ["cam/2"], "her picture");
}

// ---------- the door ----------

/// Ada's call, started alone: no one rung, its link is the way in.
fn adas_alone(line: &mut Line) {
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![],
        },
    );
}

/// A link to a call you were not asked into is the door: the caller named,
/// Ask to join knocks and waits; let in, you join at once, floated as an
/// answer is.
#[test]
fn a_link_to_a_call_you_were_not_asked_into_is_the_door() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert!(
        line.cx.find("huddle-door").is_some(),
        "{:?}",
        line.cx.texts()
    );
    assert!(line.cx.has_text("ada is in a call"));
    assert!(line.sent.borrow().is_empty(), "nothing sent before the ask");
    assert_eq!(line.pieces().microphone, None, "no piece at the door");
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().as_slice(),
        [Op::Knock { call: ADAS.into() }]
    );
    assert!(line.cx.has_text("Waiting for someone to let you in"));
    assert!(line.cx.find("huddle-ask").is_none(), "one knock at a time");
    line.block(
        ADA,
        Op::Admit {
            call: ADAS.into(),
            account: ME,
        },
    );
    assert_eq!(line.joins(), 1, "{:?}", line.sent.borrow());
    assert!(line.cx.find("huddle-bar").is_some(), "in the room");
    assert!(line.cx.find("huddle-door").is_none());
    assert_eq!(
        line.pieces().microphone,
        Some((track(ADAS, "mic/1".into()), false))
    );
}

/// Turned away, the door says so and Ask again knocks again; unanswered a
/// minute by the view's clock, it says no one answered; Back is the check.
#[test]
fn turned_away_or_unanswered_the_door_says_so_and_asks_again() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.block(
        ADA,
        Op::TurnAway {
            call: ADAS.into(),
            account: ME,
        },
    );
    assert!(
        line.cx.has_text("You were not let in."),
        "{:?}",
        line.cx.texts()
    );
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().as_slice(),
        [
            Op::Knock { call: ADAS.into() },
            Op::Knock { call: ADAS.into() },
        ]
    );
    assert!(line.cx.has_text("Waiting for someone to let you in"));
    line.pass(line.now.get() + KNOCK_SECS);
    assert!(
        line.cx.has_text("No one answered."),
        "{:?}",
        line.cx.texts()
    );
    line.cx.simulate_click("huddle-door-leave");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-join").is_some(), "on the check");
    assert_eq!(
        line.sent.borrow().len(),
        2,
        "a knock run out is not withdrawn"
    );
}

/// Let in while nobody looks at the pane: your microphone opens at once and her voice as it comes,
/// and both go as the call ends. After it the pane rests as any other does.
#[test]
fn let_in_with_nobody_looking_you_are_in_the_call_until_it_ends() {
    let mut line = line(false);
    let tracks = line.tracks();
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.cx.simulate_drawn(false);
    line.block(
        ADA,
        Op::Admit {
            call: ADAS.into(),
            account: ME,
        },
    );
    assert_eq!(
        line.pieces().microphone,
        Some((track(ADAS, "mic/1".into()), false))
    );
    line.arrives(&tracks, ADA);
    assert_eq!(line.pieces().voices, ["mic/2"]);
    tracks.refuse("not_granted", "the grant was taken back");
    line.cx.run_until_parked();
    let pieces = line.pieces();
    assert!(
        pieces.microphone.is_none() && pieces.voices.is_empty(),
        "{pieces:?}"
    );
    let renders = line.cx.renders();
    line.block(
        BO,
        Op::Start {
            call: "call-bo".into(),
            invited: vec![ME],
        },
    );
    assert_eq!(line.cx.renders(), renders);
}

/// The link opened again after a turn away asks anew: what was answered
/// before is not said until you ask.
#[test]
fn a_door_opened_again_asks_anew() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.block(
        ADA,
        Op::TurnAway {
            call: ADAS.into(),
            account: ME,
        },
    );
    line.cx.simulate_click("huddle-door-leave");
    line.cx.run_until_parked();
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.wrote();
    assert!(
        line.cx.has_text("ada is in a call"),
        "{:?}",
        line.cx.texts()
    );
    assert!(!line.cx.has_text("You were not let in."));
}

/// Cancel while waiting withdraws the knock (Leave); Not now before asking
/// sends nothing.
#[test]
fn cancel_withdraws_the_knock_and_not_now_sends_nothing() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-door-leave");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-join").is_some(), "on the check");
    assert!(line.sent.borrow().is_empty());
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-door-leave");
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().as_slice(),
        [
            Op::Knock { call: ADAS.into() },
            Op::Leave { call: ADAS.into() },
        ]
    );
    assert!(line.cx.find("huddle-join").is_some(), "on the check");
}

/// Start a call in a room with no call starts one with no one rung; the
/// knocks at its door are cards over the stage, Let in admits, Turn away
/// turns away, and a knock that ran out goes with the next read.
#[test]
fn start_a_call_alone_and_answer_the_knocks_at_its_door() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Start a call"), "{:?}", line.cx.texts());
    assert!(!line.cx.has_text("Copy link"), "no call to link yet");
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    let start = Op::Start {
        call: MINTED.into(),
        invited: vec![],
    };
    assert_eq!(line.sent.borrow().as_slice(), [start, joined(MINTED)]);
    assert!(line.cx.has_text("Copy link"));
    assert!(!line.cx.has_text("Start a call"));
    assert!(
        line.cx
            .has_text("Only you are here. Invite someone, or copy the link.")
    );
    assert_eq!(
        line.pieces().microphone,
        Some((track(MINTED, "mic/1".into()), false))
    );
    line.block(
        BO,
        Op::Knock {
            call: MINTED.into(),
        },
    );
    line.block(
        ADA,
        Op::Knock {
            call: MINTED.into(),
        },
    );
    assert!(
        line.cx.has_text("bo is asking to join"),
        "{:?}",
        line.cx.texts()
    );
    assert!(line.cx.has_text("ada is asking to join"));
    line.cx.simulate_click(&format!("huddle-admit-{BO}"));
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().last(),
        Some(&Op::Admit {
            call: MINTED.into(),
            account: BO,
        })
    );
    assert!(!line.cx.has_text("bo is asking to join"), "answered");
    line.cx.simulate_click(&format!("huddle-turn-away-{ADA}"));
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().last(),
        Some(&Op::TurnAway {
            call: MINTED.into(),
            account: ADA,
        })
    );
    assert!(
        line.cx.find("huddle-knocks").is_none(),
        "{:?}",
        line.cx.texts()
    );
    line.block(
        5,
        Op::Knock {
            call: MINTED.into(),
        },
    );
    assert!(line.cx.has_text("account 5 is asking to join"));
    line.pass(1_000 + KNOCK_SECS);
    assert!(
        line.cx.find("huddle-knocks").is_none(),
        "{:?}",
        line.cx.texts()
    );
}

#[test]
fn in_a_call_the_view_joins_once_and_never_again_as_time_goes_by() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    let joins = line.joins();
    for _ in 0..600 {
        line.second();
    }
    assert_eq!(line.joins(), joins, "{:?}", line.sent.borrow());
    line.now.set(1_000_000);
    line.block(
        BO,
        Op::Knock {
            call: MINTED.into(),
        },
    );
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    assert_eq!(line.joins(), joins, "the door is open with no Join since");
}

/// At one call's door, a link to another withdraws the knock at the
/// first.
#[test]
fn a_door_left_for_another_withdraws_its_knock() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.block(
        BO,
        Op::Start {
            call: "call-bo".into(),
            invited: vec![],
        },
    );
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.route.send("call/call-bo".into());
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().as_slice(),
        [
            Op::Knock { call: ADAS.into() },
            Op::Leave { call: ADAS.into() },
        ]
    );
    assert!(line.cx.has_text("bo is in a call"), "{:?}", line.cx.texts());
}

/// At one call's door, answering another you were asked into withdraws
/// the knock at the first.
#[test]
fn answering_a_call_from_a_door_withdraws_its_knock() {
    let mut line = line(false);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    line.block(
        BO,
        Op::Start {
            call: "call-bo".into(),
            invited: vec![ME],
        },
    );
    line.route.send("call/call-bo".into());
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().as_slice(),
        [
            Op::Knock { call: ADAS.into() },
            Op::Leave { call: ADAS.into() },
            joined("call-bo"),
        ]
    );
    assert!(line.cx.find("huddle-bar").is_some(), "in Bo's call");
}

/// Copy link puts the call's link on the clipboard and says so in place, and
/// its words stay Copy link.
#[test]
fn copy_link_puts_the_calls_link_on_the_clipboard() {
    let mut line = line(false);
    let copied = Rc::new(RefCell::new(String::new()));
    let seen = copied.clone();
    line.cx
        .host()
        .handle::<view::methods::ClipboardWrite>(move |text| {
            *seen.borrow_mut() = text;
            Ok(())
        });
    line.cx.simulate_click("huddle-join");
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-copy-link");
    line.cx.run_until_parked();
    assert_eq!(
        *copied.borrow(),
        format!("duck://lab-0a1b2c3d/@ducktape-industries/huddle/call/{MINTED}")
    );
    assert_eq!(line.cx.answers(), [(1, "Link copied")]);
    assert!(line.cx.has_text("Copy link"), "{:?}", line.cx.texts());
}

#[test]
fn a_refused_link_is_said_on_its_button_and_not_as_the_calls_trouble() {
    let mut line = line(false);
    let why = "the clipboard is locked";
    line.cx
        .host()
        .refuse::<view::methods::ClipboardWrite>(refusal::HOST_FAULT, why);
    line.cx.simulate_click("huddle-join");
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-copy-link");
    line.cx.run_until_parked();
    assert_eq!(line.cx.answers(), [(1, "Failed")]);
    let texts = line.cx.texts();
    assert!(!texts.iter().any(|said| said.contains(why)), "{texts:?}");
}

#[test]
fn a_call_goes_on_the_lock_screen_by_a_press_where_the_phone_keeps_cards() {
    let mut line = line(true);
    let labelled = |line: &Line| {
        line.cx.find("huddle-card")?;
        let label = line.cx.interactivity("huddle-card").aria.label.as_ref()?;
        Some(label.to_string())
    };
    let up = line.cx.host().stream::<WatchHostCards>();
    let why = "The card could not be put up.";
    line.cx
        .host()
        .refuse::<RaiseHostCard>(refusal::HOST_FAULT, why);
    line.cx.host().handle::<LowerHostCard>(|_| Ok(()));
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    assert_eq!(labelled(&line), None, "a phone that keeps no cards");
    up.send(Vec::new());
    line.cx.run_until_parked();
    assert_eq!(labelled(&line).as_deref(), Some("Show on the lock screen"));
    line.cx.simulate_click("huddle-card");
    line.cx.run_until_parked();
    let path = vec!["call".to_owned(), MINTED.to_owned()];
    let asked = line.cx.host().requests::<RaiseHostCard>();
    assert_eq!(asked.last().map(|card| &card.path), Some(&path));
    assert!(line.cx.has_text(why), "{:?}", line.cx.texts());
    up.send(vec![path.clone()]);
    line.cx.run_until_parked();
    assert_eq!(labelled(&line).as_deref(), Some("Take off the lock screen"));
    line.cx.simulate_click("huddle-card");
    line.cx.run_until_parked();
    assert_eq!(line.cx.host().requests::<LowerHostCard>(), [path]);
}

/// On a phone the door is the whole screen, and the room's knocks a strip
/// over the stage, with Start a call and Copy link in the title row.
#[test]
fn on_a_phone_the_door_is_the_whole_screen_and_knocks_a_strip() {
    let mut line = line(true);
    adas_alone(&mut line);
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    assert!(
        line.cx.find("huddle-door").is_some(),
        "{:?}",
        line.cx.texts()
    );
    assert!(line.cx.has_text("ada is in a call"));
    assert!(
        line.cx.find("huddle-join").is_none(),
        "the check is under it"
    );
    line.cx.simulate_click("huddle-ask");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Waiting for someone to let you in"));
    line.block(
        ADA,
        Op::Admit {
            call: ADAS.into(),
            account: ME,
        },
    );
    assert_eq!(line.joins(), 1);
    assert!(line.cx.find("huddle-leave").is_some(), "in the room");
    assert_eq!(
        line.cx
            .interactivity("huddle-copy-link")
            .aria
            .label
            .as_deref(),
        Some("Copy link")
    );
    // a knock at this call's door, which Ada started and I am now in
    line.block(BO, Op::Knock { call: ADAS.into() });
    assert!(
        line.cx.has_text("bo is asking to join"),
        "{:?}",
        line.cx.texts()
    );
    line.cx.simulate_click(&format!("huddle-admit-{BO}"));
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().last(),
        Some(&Op::Admit {
            call: ADAS.into(),
            account: BO,
        })
    );
    assert!(line.cx.find("huddle-knocks").is_none());
    // out, and a call started alone from the title row
    line.cx.simulate_click("huddle-leave");
    assert!(line.pieces().camera.is_none());
    line.cx.simulate_click("huddle-check-private");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(
        line.cx.interactivity("huddle-start").aria.label.as_deref(),
        Some("Start a call")
    );
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    let start = Op::Start {
        call: MINTED.into(),
        invited: vec![],
    };
    assert!(line.sent.borrow().ends_with(&[start, joined(MINTED)]));
}

#[test]
fn public_creation_waits_for_explicit_check_and_keeps_mute() {
    for touch in [false, true] {
        let mut line = line(touch);
        line.cx
            .update(&line.view, |view, _, cx| view.leave_room(cx));
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-create-public");
        line.cx.run_until_parked();
        assert!(line.sent.borrow().is_empty());
        line.cx.update(&line.view, |view, _, cx| {
            view.muted = true;
            cx.notify();
        });
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        assert!(line.sent.borrow().iter().any(|op| matches!(op,
            Op::StartPublic { call, title: None } if call == MINTED)));
        assert_eq!(
            line.cx.update(&line.view, |view, _, _| view
                .call
                .as_ref()
                .unwrap()
                .id
                .clone()),
            MINTED
        );
        assert_eq!(
            line.pieces().microphone.as_ref().map(|(_, muted)| *muted),
            Some(true)
        );
        line.cx
            .update(&line.view, |view, _, cx| view.leave_room(cx));
        line.cx.run_until_parked();
        assert_eq!(line.pieces().microphone, None);
        assert_eq!(line.pieces().camera, None);
    }
}

#[test]
fn public_directory_join_uses_check_without_a_private_knock() {
    for touch in [false, true] {
        let mut line = line(touch);
        line.block(
            ADA,
            Op::StartPublic {
                call: ADAS.into(),
                title: Some("Open room".into()),
            },
        );
        let start = line.now.get();
        line.now.set(start + 100_000);
        line.cx
            .update(&line.view, |view, _, cx| view.leave_room(cx));
        line.cx.run_until_parked();
        assert_eq!(line.pieces().camera, None);
        assert_eq!(line.pieces().microphone, None);
        line.cx
            .simulate_click(&format!("huddle-public-join-{ADAS}"));
        line.cx.run_until_parked();
        assert_eq!(line.joins(), 0);
        assert!(line.cx.find("huddle-join").is_some());
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        assert!(line.joins() > 0);
        assert!(
            !line
                .sent
                .borrow()
                .iter()
                .any(|op| matches!(op, Op::Knock { .. }))
        );
        assert_eq!(
            line.cx.update(&line.view, |view, _, _| view
                .call
                .as_ref()
                .unwrap()
                .id
                .clone()),
            ADAS
        );
    }
}

fn pending_public_start(line: &mut Line) -> crate::call::StartRequest {
    line.cx.host().never::<HostRandom>();
    line.cx.update(&line.view, |view, _, cx| {
        view.screen = crate::Screen::Room;
        view.start_public(cx);
        view.starting.clone().unwrap()
    })
}

#[test]
fn a_link_to_no_call_leaves_the_one_you_are_starting_to_start() {
    let mut line = line(false);
    let start = pending_public_start(&mut line);
    line.route.send("call/nowhere".into());
    line.cx.run_until_parked();
    line.cx.update(&line.view, |view, _, cx| {
        view.start_minted(start, crate::call::Start::Public, named("mine"), cx);
    });
    line.cx.run_until_parked();
    let id = line.cx.update(&line.view, |view, _, _| {
        view.call.as_ref().map(|call| call.id.clone())
    });
    assert_eq!(id.as_deref(), Some("mine"));
}

#[test]
fn an_obsolete_minted_id_cannot_submit_into_a_new_start() {
    let mut line = line(false);
    let old = pending_public_start(&mut line);
    line.cx
        .update(&line.view, |view, _, cx| view.leave_room(cx));
    let new = pending_public_start(&mut line);
    line.cx.update(&line.view, |view, _, cx| {
        view.start_minted(old, crate::call::Start::Public, named("obsolete"), cx);
    });
    line.cx.run_until_parked();
    assert!(line.cx.host().requests::<Submit<Calls>>().is_empty());
    line.cx.update(&line.view, |view, _, cx| {
        view.start_minted(new, crate::call::Start::Public, named("current"), cx);
    });
    line.cx.run_until_parked();
    assert_eq!(
        line.cx.update(&line.view, |view, _, _| view
            .call
            .as_ref()
            .unwrap()
            .id
            .clone()),
        "current"
    );
}

#[test]
fn an_obsolete_success_leaves_only_its_own_call() {
    let mut line = line(false);
    line.cx.host().never::<Submit<Calls>>();
    let old = pending_public_start(&mut line);
    line.cx.update(&line.view, |view, _, cx| {
        view.start_minted(
            old.clone(),
            crate::call::Start::Public,
            named("obsolete"),
            cx,
        );
    });
    line.cx
        .update(&line.view, |view, _, cx| view.leave_room(cx));
    let _new = pending_public_start(&mut line);
    line.cx.update(&line.view, |view, _, cx| {
        view.start_finished(old, "obsolete".into(), view::Ended::Applied(Vec::new()), cx);
        assert!(view.call.is_none());
        assert!(view.starting.is_some());
    });
    line.cx.run_until_parked();
    assert!(
        matches!(line.cx.host().requests::<Submit<Calls>>().last(), Some(Op::Leave { call }) if call == "obsolete")
    );
}

#[test]
fn changing_principal_cancels_pending_start_without_using_the_new_signer() {
    let mut line = line(false);
    let old = pending_public_start(&mut line);
    line.cx.host().stream::<HostSession>().send(Session {
        connected: true,
        chain_id: "lab#0a1b2c3d".into(),
        signer: "0304".into(),
        account: Some(ADA),
        endpoint: String::new(),
        ..Default::default()
    });
    line.cx.run_until_parked();
    line.cx.update(&line.view, |view, _, cx| {
        view.start_minted(
            old.clone(),
            crate::call::Start::Public,
            named("obsolete"),
            cx,
        );
        view.start_finished(old, "obsolete".into(), view::Ended::Applied(Vec::new()), cx);
        assert!(view.starting.is_none());
        assert!(view.call.is_none());
        assert_eq!(view.screen, crate::Screen::Entry);
    });
    line.cx.run_until_parked();
    assert!(line.cx.host().requests::<Submit<Calls>>().is_empty());
    assert_eq!(line.pieces().camera, None);
    assert_eq!(line.pieces().microphone, None);
}

#[test]
fn empty_directory_pages_keep_the_cursor_through_a_failed_more() {
    let mut line = line(false);
    let seen = Rc::new(RefCell::new(Vec::new()));
    let (log, failing) = (seen.clone(), Rc::new(Cell::new(true)));
    let fails = failing.clone();
    let chain = line.chain.clone();
    line.cx.host().handle::<Ask<Calls>>(move |query| {
        let baseline = match &query {
            huddle::Query::PublicRooms { .. } => huddle::Query::PublicRooms {
                page: store::PageRequest::default(),
            },
            other => other.clone(),
        };
        let mut reply = Calls::query(&chain.query(env(1_000)), baseline)
            .map_err(|error| view::host::Error::new(error.code, error.message))?;
        if let huddle::Query::PublicRooms { page } = query {
            let first = page.after.is_none();
            log.borrow_mut().push(page.after);
            let refused = !first && fails.get();
            if refused {
                return Err(view::host::Error::new(
                    "directory_failed",
                    "Directory unavailable",
                ));
            }
            if let huddle::Reply::PublicRooms(page) = &mut reply {
                if first {
                    page.next = Some(vec![7, 9]);
                } else {
                    page.items = vec![huddle::PublicRoom {
                        id: ADAS.into(),
                        title: Some("Later room".into()),
                        creator: ADA,
                        participants: 1,
                    }];
                    page.next = None;
                }
            }
        }
        Ok(reply)
    });
    line.cx
        .update(&line.view, |view, _, cx| view.leave_room(cx));
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-public-more").is_some());
    line.cx.simulate_click("huddle-public-more");
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-public-more-refused").is_some());
    assert!(line.cx.find("huddle-public-refused").is_none(), "said once");
    failing.set(false);
    line.cx.simulate_click("huddle-public-more-retry");
    line.cx.run_until_parked();
    assert!(
        line.cx
            .find(&format!("huddle-public-join-{ADAS}"))
            .is_some()
    );
    assert!(line.cx.find("huddle-public-more").is_none());
    let next = Some(vec![7, 9]);
    assert_eq!(*seen.borrow(), [None, next.clone(), next.clone(), next]);
    assert_eq!(line.pieces().camera, None);
    assert_eq!(line.pieces().microphone, None);
}

#[test]
fn a_public_link_opens_explicit_check_without_an_admission_door() {
    for touch in [false, true] {
        let mut line = line(touch);
        line.block(
            ADA,
            Op::StartPublic {
                call: ADAS.into(),
                title: None,
            },
        );
        line.route.send(format!("call/{ADAS}"));
        line.cx.run_until_parked();
        assert_eq!(line.joins(), 0);
        line.cx.update(&line.view, |view, _, _| {
            assert!(view.door.is_none());
            assert!(view.call.is_none());
            assert!(
                matches!(view.entry.intent, Some(crate::entry::Intent::Join { ref id, .. }) if id == ADAS)
            );
        });
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        assert!(line.joins() > 0);
        assert!(
            !line
                .sent
                .borrow()
                .iter()
                .any(|op| matches!(op, Op::Knock { .. }))
        );
    }
}

#[test]
fn a_public_end_link_cancels_only_its_pending_join() {
    for (touch, invited) in [(false, false), (true, false), (false, true)] {
        let mut line = line(touch);
        line.block(
            ADA,
            Op::StartPublic {
                call: ADAS.into(),
                title: None,
            },
        );
        if invited {
            line.block(
                ADA,
                Op::Invite {
                    call: ADAS.into(),
                    accounts: vec![ME],
                },
            );
        }
        line.route.send(format!("call/{ADAS}"));
        line.cx.run_until_parked();
        assert!(line.cx.find("huddle-join").is_some());
        assert_eq!(line.joins(), 0);
        line.route.send("call/call-old/leave".into());
        line.cx.run_until_parked();
        assert!(line.cx.find("huddle-join").is_some());
        line.cx.update(&line.view, |view, _, _| {
            assert!(
                matches!(view.entry.intent, Some(crate::entry::Intent::Join { ref id, .. }) if id == ADAS)
            );
        });
        assert!(line.pieces().camera.is_some());
        assert!(line.pieces().microphone.is_some());
        let sent = line.sent.borrow().len();
        line.route.send(format!("call/{ADAS}/leave"));
        line.cx.run_until_parked();
        assert_eq!(line.pieces().camera, None);
        assert_eq!(line.pieces().microphone, None);
        assert!(line.cx.find("huddle-check-private").is_some());
        line.cx.update(&line.view, |view, _, _| {
            assert!(view.entry.intent.is_none())
        });
        assert!(line.cx.find("huddle-join").is_none());
        line.route.send(format!("call/{ADAS}/leave"));
        line.cx.run_until_parked();
        assert_eq!(line.joins(), 0);
        assert_eq!(line.sent.borrow().len(), sent);
    }
}

fn lobby(thread: Option<u64>) -> huddle::Place {
    huddle::Place {
        channel: "lobby".into(),
        thread,
    }
}

#[test]
fn a_place_with_no_call_starts_one_there_and_posts_its_link() {
    let mut line = line(false);
    line.route.send("place/lobby/7".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(
        line.sent.borrow().first(),
        Some(&Op::StartIn {
            call: MINTED.into(),
            place: lobby(Some(7)),
            invited: vec![],
        })
    );
    let posted = line.posted.borrow();
    let start_post = format!("huddle-{MINTED}");
    assert!(
        matches!(
            posted.as_slice(),
            [messaging_trait::Op::Post(messaging_trait::Post { at, message_id, .. })]
                if *at == messaging_trait::Address::at(
                    rooms_trait::room(KEEPER, "lobby"),
                    vec![messaging_trait::Part::new(resource_trait::address::MESSAGE, "7")],
                ) && *message_id == start_post
        ),
        "{posted:?}"
    );
}

#[test]
fn a_call_started_in_a_sealed_room_posts_no_link_there_in_the_clear() {
    let mut line = line(false);
    line.route.send(format!("place/{SEALED_ROOM}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(!line.sent.borrow().is_empty(), "the call starts");
    let posted = line.posted.borrow();
    assert!(posted.is_empty(), "{posted:?}");
}

#[test]
fn a_call_names_the_node_the_app_is_on_and_the_next_one_once_it_moves() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    assert_eq!(line.sent.borrow().as_slice(), [joined(ADAS)]);
    on_node(&line.cx, 8);
    let sessions = line.cx.host().stream::<HostSession>();
    sessions.send(Session {
        connected: true,
        chain_id: "lab#0a1b2c3d".into(),
        signer: "0102".into(),
        account: Some(ME),
        endpoint: "https://second.example".into(),
        ..Default::default()
    });
    line.cx.run_until_parked();
    let moved = Op::JoinFrom {
        call: ADAS.into(),
        node: [8; 32],
        window: WINDOW.into(),
    };
    assert_eq!(line.sent.borrow().as_slice(), [joined(ADAS), moved]);
}

#[test]
fn an_app_that_cannot_read_its_nodes_key_says_the_call_did_not_go_on() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx
        .host()
        .refuse::<view::methods::ChainStatus>("unavailable", "the node is away");
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let told = crate::words::call_trouble("the node is away");
    assert!(line.cx.has_text(&told), "{:?}", line.cx.texts());
    assert_eq!(line.joins(), 0, "no node to name");
    on_node(&line.cx, 7);
    let key = mic(&line);
    line.tell(&key, waiting());
    assert_eq!(
        line.sent.borrow().as_slice(),
        [joined(ADAS)],
        "the next Waiting asks again"
    );
}

#[test]
fn one_in_a_call_as_the_view_is_replaced_names_their_node_as_they_return() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.block(ME, Op::Join { call: ADAS.into() });
    let saved = line.cx.snapshot().expect("a snapshot");
    line.view = line.cx.restore::<Huddle>(&saved).expect("restored");
    let sessions = line.cx.host().stream::<HostSession>();
    sessions.send(Session {
        connected: true,
        chain_id: "lab#0a1b2c3d".into(),
        signer: "0102".into(),
        account: Some(ME),
        endpoint: String::new(),
        ..Default::default()
    });
    line.cx.run_until_parked();
    let left = line.cx.host().requests::<OpFarewell>();
    assert!(left.is_empty(), "the Leave the code before it left stands");
    line.cx.simulate_click(&format!("huddle-return-{ADAS}"));
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(line.sent.borrow().as_slice(), [joined(ADAS)]);
}

#[test]
fn a_place_with_a_live_call_joins_it_unasked() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::StartIn {
            call: ADAS.into(),
            place: lobby(None),
            invited: vec![],
        },
    );
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(
        line.sent.borrow().contains(&joined(ADAS)),
        "{:?}",
        line.sent.borrow()
    );
    assert!(line.posted.borrow().is_empty(), "one start post, Ada's");
}

#[test]
fn a_place_link_read_after_a_later_one_takes_the_person_nowhere() {
    let mut line = line(false);
    for (who, call, channel) in [(ADA, ADAS, "lobby"), (BO, "call-bo", "den")] {
        let place = huddle::Place {
            channel: channel.into(),
            thread: None,
        };
        line.block(
            who,
            Op::StartIn {
                call: call.into(),
                place,
                invited: vec![],
            },
        );
    }
    line.cx.host().never::<Ask<Calls>>();
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    answers(&line.cx, &line.chain, &line.now);
    line.route.send("place/den".into());
    line.cx.run_until_parked();
    line.cx.host().answer_held::<Ask<Calls>>();
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert_eq!(line.sent.borrow().as_slice(), [joined("call-bo")]);
}

#[test]
fn a_call_to_a_person_left_before_their_room_opened_starts_nothing() {
    let mut line = line(false);
    line.cx.host().never::<Submit<rooms_trait::Asked>>();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-invite");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-menu-1");
    line.cx.run_until_parked();
    line.cx
        .update(&line.view, |view, _, cx| view.leave_room(cx));
    line.cx
        .host()
        .handle::<Submit<rooms_trait::Asked>>(|_| Ok(view::testing::applied(Vec::new())));
    line.cx.host().answer_held::<Submit<rooms_trait::Asked>>();
    line.cx.run_until_parked();
    assert!(line.sent.borrow().is_empty(), "{:?}", line.sent.borrow());
    assert_eq!(line.pieces().microphone, None);
}

#[test]
fn what_rings_one_account_never_shows_to_the_next() {
    let mut line = line(false);
    let sessions = line.cx.host().stream::<HostSession>();
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![BO],
        },
    );
    line.cx.host().never::<Ask<Calls>>();
    sessions.send(reads_as(BO, "0304"));
    line.cx.run_until_parked();
    answers(&line.cx, &line.chain, &line.now);
    sessions.send(reads_as(ME, "0102"));
    line.cx.run_until_parked();
    line.cx.host().answer_held::<Ask<Calls>>();
    line.cx.run_until_parked();
    assert!(!line.cx.has_text("ada is calling"), "{:?}", line.cx.texts());
}

/// What the block that carried an op sent in doubt says of it.
fn carried(outcome: Outcome) -> Located {
    Located {
        tx: Tx {
            receipt: Some(Receipt {
                program: huddle::PROGRAM.into(),
                outcome,
                events: Vec::new(),
                nested: Vec::new(),
            }),
            ..Tx::default()
        },
        ..Located::default()
    }
}

#[test]
fn a_call_started_in_doubt_goes_on_as_the_block_that_carried_it_says() {
    let refused = Outcome::Rejected(view::host::Error::new("wrong_state", "too many calls"));
    let applied = Outcome::Applied { output: Vec::new() };
    let said = crate::words::call_trouble("too many calls");
    let unread = crate::words::call_trouble(say!(network_didnt_take_it_in));
    for (found, note) in [
        (Some(carried(applied)), None),
        (Some(carried(refused)), Some(said)),
        (None, Some(unread)),
    ] {
        let mut line = line(false);
        let heads = line.cx.host().stream::<ChainHeads>();
        let _ = line.cx.host().stream::<NamedChanges>();
        line.cx.host().handle::<Submit<Calls>>(|_| {
            Ok(view::methods::Submitted::InDoubt {
                frame: [7; 32],
                until: 9,
            })
        });
        line.cx.host().handle::<ChainTx>(|_| Ok(None));
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-start");
        line.cx.run_until_parked();
        line.cx.update(&line.view, |view, _, _| {
            assert!(
                view.call.is_none() && view.note().is_none(),
                "nothing said yet"
            );
        });
        line.cx.host().handle::<ChainTx>(move |_| Ok(found.clone()));
        heads.send(Head {
            height: 10,
            ..Head::default()
        });
        line.cx.run_until_parked();
        line.cx.update(&line.view, |view, _, _| {
            assert_eq!(view.call.is_some(), note.is_none());
            assert_eq!(view.note(), note);
        });
    }
}

#[test]
fn a_call_that_did_not_start_is_felt_and_one_declined_or_in_doubt_is_not() {
    let codes = [
        ("wrong_state", vec![Haptic::Failed]),
        (refusal::CONSENT_REFUSED, Vec::new()),
        (refusal::NODE_FAILED, Vec::new()),
    ];
    for (code, felt) in codes {
        let mut line = line(false);
        line.cx.host().refuse::<Submit<Calls>>(code, "no");
        line.cx.simulate_click("huddle-join");
        line.cx.run_until_parked();
        line.cx.simulate_click("huddle-start");
        line.cx.run_until_parked();
        assert_eq!(line.cx.host().requests::<HostHaptic>(), felt, "{code}");
    }
}

#[test]
fn an_invite_refused_once_you_are_in_another_call_says_nothing_there() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    line.cx.host().never::<Submit<Calls>>();
    line.cx
        .update(&line.view, |view, _, cx| view.invite(BO, cx));
    line.cx.run_until_parked();
    line.route.send(format!("call/{ADAS}"));
    line.cx.run_until_parked();
    line.cx.host().handle::<Submit<Calls>>(|op| match op {
        Op::Invite { .. } => Ok(view::methods::Submitted::Refused {
            frame: [0; 32],
            until: 0,
            refusal: view::host::Error::new("wrong_state", "too many are in it"),
        }),
        _ => Ok(view::testing::applied(Vec::new())),
    });
    line.cx.host().answer_held::<Submit<Calls>>();
    line.cx.run_until_parked();
    line.cx.update(&line.view, |view, _, _| {
        let call = view.call.as_ref().map(|call| call.id.as_str());
        assert_eq!((call, view.note()), (Some(ADAS), None));
    });
}

fn app_calls_agents(line: &mut Line, does: bool) {
    line.cx.update(&line.view, |view, _, cx| {
        view.agent_hosted = does;
        cx.notify();
    });
    line.cx.run_until_parked();
}

fn calls_an_agent(line: &mut Line, route: &str) {
    line.route.send(route.into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    app_calls_agents(line, true);
    line.cx.simulate_click("huddle-call-agent");
    line.cx.run_until_parked();
}

fn speech_drawn_at(line: &TestAppContext) -> Option<String> {
    match line.find("huddle-speech")? {
        view::wire::Node::Embed {
            link,
            fits: true,
            body: true,
            ..
        } => Some(link.clone()),
        other => panic!("Speech's view is drawn fitted, as the call's own screen: {other:?}"),
    }
}

fn no_agent_is_in_the_call(line: &mut Line, why: &str) {
    let note = line.cx.update(&line.view, |view, _, _| view.note());
    assert_eq!(note.as_deref(), Some(why));
    assert_eq!(speech_drawn_at(&line.cx), None);
    assert!(line.cx.has_text("Call an agent"));
}

#[test]
fn calling_an_agent_lends_the_room_and_draws_speechs_view_in_the_call_until_it_is_dismissed() {
    let mut line = line(false);
    let lent = line.cx.host().stream::<view::methods::VoiceLendRoom>();
    calls_an_agent(&mut line, "place/lobby/7");
    assert_eq!(
        line.cx.host().requests::<view::methods::VoiceLendRoom>(),
        [view::methods::VoiceLend {
            room: MINTED.into(),
            track: "voice/1".into(),
            to: VOICE_RUNS_AS.into(),
            hears: vec!["mic/".into()],
            tracks: vec!["words/1".into()],
        }]
    );
    let speech_view = ducklink::mint(
        "lab-0a1b2c3d",
        VOICE_RUNS_AS,
        &["huddle", MINTED, "lobby", "7"],
    );
    assert_eq!(speech_drawn_at(&line.cx), speech_view);
    assert!(
        line.cx
            .host()
            .visited(view::methods::LinkPlace::Beside)
            .is_empty(),
        "no other window opens"
    );
    assert!(line.cx.has_text("Cancel"));
    lent.send(view::methods::VoiceLent::Claimed);
    line.cx.run_until_parked();
    assert_eq!(
        speech_drawn_at(&line.cx),
        speech_view,
        "the view that runs the voice stays as the agent speaks"
    );
    line.cx.simulate_click("huddle-dismiss-agent");
    line.cx.run_until_parked();
    assert_eq!(speech_drawn_at(&line.cx), None);
    assert!(line.cx.has_text("Call an agent"));
}

fn is_speech(node: &Node) -> bool {
    matches!(node, Node::Embed { .. })
}

fn sized(line: &mut Line, (width, height): (f32, f32)) {
    line.cx.simulate_resize(width, height);
    line.cx.run_until_parked();
}

fn floats(line: &mut Line) -> StreamSender<view::methods::HostPlacement> {
    let placement = line.cx.host().stream::<view::methods::HostPlacement>();
    placement.send(view::methods::Placement {
        floating: true,
        on_top: true,
    });
    line.cx.run_until_parked();
    placement
}

fn the_controls_keep_their_place(line: &Line) -> f32 {
    for id in ["huddle-mic", "huddle-camera", "huddle-leave"] {
        assert!(line.cx.find(id).is_some(), "{id}");
    }
    let agents = line.cx.style("huddle-agents").min_size.height;
    assert_eq!(
        view::testing::drawn_px(agents),
        Some(0.),
        "the agents give way"
    );
    let stage = line.cx.style("huddle-stage").min_size.height;
    view::testing::drawn_px(stage).expect("the stage never goes under its controls")
}

#[test]
fn an_agent_in_the_small_room_leaves_the_calls_controls_their_place() {
    let mut line = line(false);
    let lent = line.cx.host().stream::<view::methods::VoiceLendRoom>();
    calls_an_agent(&mut line, "place/lobby/7");
    let drawn = path_to(&line.cx, is_speech).expect("Speech's view");
    let most = |line: &Line| {
        view::testing::drawn_px(line.cx.style("huddle-speech").max_size.height)
            .expect("Speech's view stops somewhere")
    };
    let _placement = floats(&mut line);
    for (width, height) in [(320., 200.), (240., 150.)] {
        sized(&mut line, (width, height));
        let controls = the_controls_keep_their_place(&line);
        assert_eq!(most(&line), height - controls, "the agents to pick from");
        assert_eq!(path_to(&line.cx, is_speech).as_ref(), Some(&drawn));
    }
    lent.send(view::methods::VoiceLent::Claimed);
    line.cx.run_until_parked();
    the_controls_keep_their_place(&line);
    assert_eq!(
        Some(most(&line)),
        view::testing::drawn_px(Some(view::design::size::ROW.into())),
        "called, its one line"
    );
    sized(&mut line, (768., 500.));
    assert!(
        most(&line) > 200.,
        "in the whole room its words are under it"
    );
    assert_eq!(path_to(&line.cx, is_speech), Some(drawn));
}

#[test]
fn a_call_to_an_agent_that_fails_before_it_joins_says_speechs_reason_in_the_call() {
    let mut line = line(false);
    let _lent = line.cx.host().stream::<view::methods::VoiceLendRoom>();
    calls_an_agent(&mut line, "place/lobby/7");
    line.cx.simulate_frame_ask(
        "huddle-speech",
        None,
        voice_agents_trait::VOICE_LEFT,
        b"no computer opens speech sessions yet".to_vec(),
    );
    line.cx.run_until_parked();
    no_agent_is_in_the_call(
        &mut line,
        "Couldn't call your agent: no computer opens speech sessions yet",
    );
}

#[test]
fn an_agent_whose_call_ends_leaves_the_call_saying_why() {
    let mut line = line(false);
    let lent = line.cx.host().stream::<view::methods::VoiceLendRoom>();
    calls_an_agent(&mut line, "place/lobby/7");
    lent.send(view::methods::VoiceLent::Claimed);
    line.cx.run_until_parked();
    line.cx.simulate_frame_ask(
        "huddle-speech",
        None,
        voice_agents_trait::VOICE_LEFT,
        b"the budget is spent".to_vec(),
    );
    line.cx.run_until_parked();
    no_agent_is_in_the_call(&mut line, "The agent left: the budget is spent");
}

#[test]
fn a_speech_view_that_will_not_run_says_why_and_offers_calling_again() {
    let mut line = line(false);
    let _lent = line.cx.host().stream::<view::methods::VoiceLendRoom>();
    calls_an_agent(&mut line, "place/lobby/7");
    line.cx
        .simulate_frame_stopped("huddle-speech", "its code did not load");
    line.cx.run_until_parked();
    no_agent_is_in_the_call(&mut line, "Couldn't call your agent: its code did not load");
}

#[test]
fn a_lend_the_host_refuses_says_why_and_offers_calling_again() {
    let mut line = line(false);
    let lent = line.cx.host().stream::<view::methods::VoiceLendRoom>();
    calls_an_agent(&mut line, "place/lobby/7");
    lent.refuse(
        "refused",
        "room call-18181818181818181818181818181818 is lent already",
    );
    line.cx.run_until_parked();
    no_agent_is_in_the_call(
        &mut line,
        "Couldn't call your agent: room call-18181818181818181818181818181818 is lent already",
    );
}

#[test]
fn an_agent_called_into_a_channels_call_asks_in_its_start_posts_thread() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::StartIn {
            call: ADAS.into(),
            place: lobby(None),
            invited: vec![],
        },
    );
    calls_an_agent(&mut line, "place/lobby");
    let speech_view = ducklink::mint(
        "lab-0a1b2c3d",
        VOICE_RUNS_AS,
        &["huddle", ADAS, "lobby", "42"],
    );
    assert_eq!(speech_drawn_at(&line.cx), speech_view);
}

#[test]
fn an_agent_is_offered_only_where_the_app_can_call_one_and_while_speech_runs() {
    let mut line = line(false);
    line.route.send("place/lobby/7".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    app_calls_agents(&mut line, false);
    assert!(line.cx.find("huddle-call-agent").is_none());
    app_calls_agents(&mut line, true);
    assert!(line.cx.find("huddle-call-agent").is_some());
    line.cx.host().fills(voice_agents_trait::NAME, None);
    line.cx.run_until_parked();
    assert!(line.cx.find("huddle-call-agent").is_none());
}

#[test]
fn a_place_someone_else_started_a_call_at_first_is_joined_there() {
    let mut line = line(false);
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    line.block(
        ADA,
        Op::StartIn {
            call: ADAS.into(),
            place: lobby(None),
            invited: vec![],
        },
    );
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    assert!(
        line.sent.borrow().contains(&joined(ADAS)),
        "{:?}",
        line.sent.borrow()
    );
    assert!(line.posted.borrow().is_empty(), "one start post, Ada's");
}

#[test]
fn an_agent_someone_else_called_plays_and_says_who_called_it() {
    let mut line = line(false);
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    line.announce(&tracks, huddle::voice_track(ADA), ADA, true);
    assert!(
        line.cx.has_text("Agent called by ada \u{b7} 0:00"),
        "{:?}",
        line.cx.texts()
    );
    assert!(!line.cx.has_text("Call an agent"), "one voice a call");
    line.announce(&tracks, huddle::voice_track(ADA), ADA, false);
    assert!(line.cx.has_text("Call an agent"));
}

fn voiced(line: &Line, key: &str) -> Option<String> {
    let motion = line.cx.interactivity(key).motion.as_ref()?;
    let track = motion.follows.as_ref()?.voice.as_ref()?;
    Some(track.name.clone())
}

#[test]
fn the_ring_round_a_speaker_is_moved_by_their_voice() {
    let mut line = line(false);
    line.block(
        ADA,
        Op::Start {
            call: ADAS.into(),
            invited: vec![ME],
        },
    );
    line.cx.simulate_click(&format!("huddle-answer-{ADAS}"));
    line.cx.run_until_parked();
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    assert_eq!(voiced(&line, "huddle-voice-far"), None);
    line.tell("huddle-voice-2", speaking(true));
    for key in ["huddle-voice-far", "huddle-voice-near", "huddle-voice-face"] {
        assert_eq!(voiced(&line, key).as_deref(), Some("mic/2"), "{key}");
    }
    line.announce(&tracks, huddle::camera_track(ADA), ADA, true);
    assert_eq!(voiced(&line, "huddle-voice-far").as_deref(), Some("mic/2"));
    assert!(
        line.cx.find("huddle-ring-top").is_none(),
        "her face stands until her picture is in"
    );
    line.tell("huddle-picture-2", up());
    assert!(line.cx.find("huddle-voice-far").is_none());
    assert_eq!(voiced(&line, "huddle-ring-top").as_deref(), Some("mic/2"));
    line.tell("huddle-voice-2", speaking(false));
    assert!(line.cx.find("huddle-ring-top").is_none());
    line.cx.simulate_click("huddle-camera");
    line.cx.run_until_parked();
    let microphone = mic(&line);
    line.tell(&microphone, speaking(true));
    assert_eq!(voiced(&line, "huddle-voice-far").as_deref(), Some("mic/1"));
    line.cx.simulate_click("huddle-mic");
    line.cx.run_until_parked();
    assert_eq!(voiced(&line, "huddle-voice-far"), None, "muted");
}

#[test]
fn an_agents_transcript_reads_from_the_latest_whole_group_past_what_a_later_voice_adds() {
    let mut line = line(false);
    line.route.send("place/lobby".into());
    line.cx.run_until_parked();
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    let tracks = line.tracks();
    line.arrives(&tracks, ADA);
    line.announce(&tracks, huddle::voice_track(ADA), ADA, true);
    let words = line.cx.host().stream::<view::methods::LiveSubscribeTrack>();
    line.announce(&tracks, voice_agents_trait::words_track(ADA), ADA, true);
    let said = |group: u64, who: u64, start_ms: u64, text: &str| {
        let fragment = voice_agents_trait::words::Fragment {
            who: vec![who],
            start_ms,
            end_ms: start_ms + 100,
            text: text.into(),
        };
        let mut body = borsh::to_vec(&fragment).unwrap();
        body.extend(b"a field added later");
        view::methods::LiveItem::Object {
            group,
            object: 0,
            body,
        }
    };
    words.send(said(0, ADA, 0, "stale"));
    words.send(said(1, ADA, 0, "Did it ship?"));
    words.send(said(1, BO, 200, "It shipped."));
    line.cx.run_until_parked();
    assert!(
        line.cx.has_text("ada: Did it ship?"),
        "{:?}",
        line.cx.texts()
    );
    assert!(
        !line.cx.has_text("ada: stale"),
        "a newer group starts whole"
    );
    assert!(line.cx.has_text("bo: It shipped."), "{:?}", line.cx.texts());
    let _placement = floats(&mut line);
    sized(&mut line, (320., 200.));
    the_controls_keep_their_place(&line);
    assert!(
        !line.cx.has_text("ada: Did it ship?"),
        "the small room has one line for the agent"
    );
    sized(&mut line, (768., 500.));
    assert!(line.cx.has_text("ada: Did it ship?"));
    line.announce(&tracks, voice_agents_trait::words_track(ADA), ADA, false);
    assert!(!line.cx.has_text("ada: Did it ship?"));
}

#[test]
fn dropped_words_are_judged_again_when_the_link_word_changes() {
    let mut line = line(false);
    line.cx.simulate_click("huddle-join");
    line.cx.run_until_parked();
    line.cx
        .simulate_bounds("huddle-bar-title-at", (0., 452.), (110., 48.));
    line.cx
        .simulate_bounds("huddle-bar-controls-at", (130., 452.), (560., 48.));
    line.cx
        .simulate_bounds("huddle-bar-people-at", (700., 452.), (130., 48.));
    line.cx
        .simulate_bounds("huddle-bar-at", (0., 452.), (700., 48.));
    line.cx.run_until_parked();
    assert!(!line.cx.has_text("Start a call"), "{:?}", line.cx.texts());
    line.cx
        .simulate_bounds("huddle-bar-controls-at", (130., 452.), (300., 48.));
    line.cx.run_until_parked();
    assert!(
        !line.cx.has_text("Leave"),
        "same content, still short of 800"
    );
    line.cx.simulate_click("huddle-start");
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Copy link"), "{:?}", line.cx.texts());
    line.cx
        .simulate_bounds("huddle-bar-controls-at", (130., 452.), (450., 48.));
    line.cx.run_until_parked();
    assert!(line.cx.has_text("Copy link"), "690 fits in 700");
    assert!(line.cx.has_text("Leave"));
    line.cx
        .simulate_bounds("huddle-bar-controls-at", (130., 452.), (600., 48.));
    line.cx.run_until_parked();
    assert!(!line.cx.has_text("Copy link"), "840 does not fit in 700");
    assert!(!line.cx.has_text("Leave"));
}
