//! Call membership, private admission and owned asynchronous starts.
use std::collections::{BTreeMap, BTreeSet};

use huddle_contract::Lent;
use huddle_contract::words::Fragment;
use huddle_contract::{Listed, Op, Place, Standing};
use identity_contract::{Kind as Account, Profile};
use view::live::{Received, subscribe};
use view::methods::{
    ChainStatus, ClipboardWrite, LinkPane, LiveAnnounce, LiveStart, LiveSubscribe, LiveTrack,
    NodeStatus, Submitted, VoiceLend, VoiceLendRoom, VoiceLent, Watching,
};
use view::prelude::*;

use crate::{DoorStage, Huddle, Screen, said, words};

#[derive(Clone)]
pub(crate) struct StartRequest {
    session: Session,
    token: std::rc::Rc<()>,
    place: Option<Place>,
}

impl StartRequest {
    fn same_principal(&self, session: &Session) -> bool {
        self.session.account == session.account
            && self.session.chain_id == session.chain_id
            && self.session.signer == session.signer
    }

    fn current(&self, view: &Huddle) -> bool {
        let owns_start = view
            .starting
            .as_ref()
            .is_some_and(|pending| std::rc::Rc::ptr_eq(&self.token, &pending.token));
        owns_start
            && self.same_principal(&view.session)
            && view.screen == Screen::Room
            && view.call.is_none()
    }
}

/// What a new call is: one ringing people, a public room, or one held at a
/// place, ringing people.
pub(crate) enum Start {
    Ringing(Vec<u64>),
    Public,
    At(Place, Vec<u64>),
}

/// The voice you called into a call: the room lent to it, where it stands,
/// and the link of the Speech pane it is picked in.
pub(crate) struct Lend {
    pub(crate) call: String,
    pub(crate) stage: LendStage,
    speech: String,
    _lend: Task<()>,
}

/// Where the voice you called stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LendStage {
    /// Lent: the Speech pane picks the agent, and its Talk takes the room.
    InSpeech,
    /// Speech's call took the room, its voice on your track from this tick.
    Speaking { since: u64 },
}

/// The most people the desktop's stage shows; the rest are a "+N" chip.
pub(crate) const STAGE: usize = 6;

/// Why something in the call did not go through, and what it was for: the
/// note goes once that comes about another way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    words: String,
    about: About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    Press,
    Joining,
    Person(u64),
    Knock(u64),
    Agent,
}

/// The call the room is in.
pub(crate) struct Call {
    pub(crate) id: String,
    /// Everyone else in the room, by account: in while their microphone
    /// track is up.
    pub(crate) people: BTreeMap<u64, Person>,
    /// Everyone whose camera's track is up, in the room or not yet: the
    /// room lists tracks in no set order, so a camera heard before its
    /// microphone still shows once its person is in.
    pub(crate) cameras: BTreeSet<u64>,
    pub(crate) screens: BTreeSet<u64>,
    /// Everyone whose shared screen's sound is up.
    pub(crate) sounds: BTreeSet<u64>,
    waiting: Vec<u64>,
    answering: BTreeSet<u64>,
    _door: view::Standing,
    /// The room's track list, followed while in the call.
    _watch: Task<()>,
    /// A Join went out for the `Waiting` heard; cleared when a track is up
    /// or the Join is refused, so each `Waiting` sends one.
    row_asked: bool,
    /// Who holds the main tile.
    speaker: Option<u64>,
    /// The last person whose voice turned to speaking: the main tile's
    /// next holder once the one holding it stops.
    last_spoke: Option<u64>,
    pub(crate) place: Option<Place>,
    pub(crate) voices: BTreeMap<u64, u64>,
    /// The transcript of each other person's voice, read off their words track.
    pub(crate) words: BTreeMap<u64, Words>,
}

/// One voice's transcript as its words track carries it: the latest group, which starts whole.
pub(crate) struct Words {
    pub(crate) fragments: Vec<Fragment>,
    group: Option<u64>,
    _heard: Task<()>,
}

/// One other person in the call.
#[derive(Default)]
pub(crate) struct Person {
    /// What their voice's piece last told: whether they speak, and how its
    /// track stands.
    pub(crate) voice: MediaState,
    /// What their picture's piece last told.
    pub(crate) picture: MediaState,
}

/// You at the door of a call you were not asked into: which, whose, and where you stand, followed
/// while you are there.
pub(crate) struct AtTheDoor {
    pub(crate) id: String,
    pub(crate) caller: u64,
    pub(crate) stage: DoorStage,
    _heard: Task<()>,
}

/// Which of a person's pieces told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Voice,
    Picture,
}

impl Call {
    /// What is wrong with your speaker, as the host says it with every voice while it holds.
    fn speaker_problem(&self) -> Option<&str> {
        let mut voices = self.people.values().map(|person| &person.voice);
        voices.find_map(|voice| said(&voice.speaker_problem))
    }

    pub(crate) fn shown_screen(&self) -> Option<u64> {
        self.screens
            .iter()
            .copied()
            .find(|who| self.people.contains_key(who))
    }

    fn new(id: String, watch: Task<()>, door: view::Standing) -> Self {
        Self {
            id,
            people: BTreeMap::new(),
            cameras: BTreeSet::new(),
            screens: BTreeSet::new(),
            sounds: BTreeSet::new(),
            waiting: Vec::new(),
            answering: BTreeSet::new(),
            _door: door,
            _watch: watch,
            row_asked: false,
            speaker: None,
            last_spoke: None,
            place: None,
            voices: BTreeMap::new(),
            words: BTreeMap::new(),
        }
    }

    /// The person on the main tile: the speaker while they hold it, else
    /// the first other person; `None` alone.
    pub(crate) fn main(&self) -> Option<u64> {
        self.speaker
            .filter(|account| self.people.contains_key(account))
            .or_else(|| self.people.keys().next().copied())
    }

    /// Everyone else in stage order: the main tile's first, the rest by
    /// number.
    pub(crate) fn order(&self) -> Vec<u64> {
        let main = self.main();
        main.into_iter()
            .chain(self.people.keys().copied().filter(|n| Some(*n) != main))
            .collect()
    }

    pub(crate) fn knocks(&self) -> Vec<u64> {
        let waiting = self.waiting.iter().copied();
        waiting
            .filter(|knocker| !self.answering.contains(knocker))
            .collect()
    }

    /// Who is in the call, you among them.
    pub(crate) fn count(&self) -> usize {
        self.people.len() + 1
    }

    /// The main tile handed on once the one holding it is not speaking: to
    /// the last person to start of those speaking. No one speaking, it stays.
    fn hand_on(&mut self) {
        let speaks = |who: &u64| (self.people.get(who)).is_some_and(|person| person.voice.speaking);
        if self.speaker.as_ref().is_some_and(speaks) {
            return;
        }
        let speaking = self.people.keys().copied().find(|who| speaks(who));
        let next = self.last_spoke.filter(speaks).or(speaking);
        self.speaker = next.or(self.speaker);
    }

    /// Whether a person's voice, or a picture their camera sends, has not
    /// come through yet.
    pub(crate) fn connecting(&self) -> bool {
        self.people.iter().any(|(who, person)| {
            let picture = self.cameras.contains(who).then_some(&person.picture);
            (std::iter::once(&person.voice).chain(picture))
                .any(|state| state.status == MediaStatus::Starting)
        })
    }
}

impl Huddle {
    pub(crate) fn watch_calls(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(next) => view.session_changed(next, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |_, route, cx| match route {
            Ok(route) => {
                // after this update, where the window says what the pointer
                // is; each in the order the links were opened, so an end
                // right behind its answer finds the call answered
                cx.spawn(async move |view, cx| {
                    let _ = view.update_in(cx, |view, window, cx| {
                        view.opened(&route, window.touch(), cx)
                    });
                })
                .detach();
            }
            Err(refusal) => cx.log_refused("the links opened here", &refusal),
        })
        .detach();
    }

    /// A link opened into the view, by its route: `call/<id>` (a ring's
    /// link, or one shared) answers call `id` when you were asked in, else
    /// stands you at its door; `call/<id>/leave` (a ring's end link: the
    /// person ended the answered call from the system's call screen) leaves
    /// it, and only it. Any other route opens nothing.
    fn opened(&mut self, route: &str, touch: bool, cx: &mut Context<Self>) {
        match route.split('/').collect::<Vec<_>>().as_slice() {
            ["call", id] => self.arrive((*id).to_owned(), touch, cx),
            ["call", id, "leave"] => self.leave_call(id, cx),
            ["place", channel] => {
                let place = Place {
                    channel: (*channel).to_owned(),
                    thread: None,
                };
                self.arrive_at(place, touch, cx);
            }
            ["place", channel, thread] => {
                if let Ok(thread) = thread.parse() {
                    let place = Place {
                        channel: (*channel).to_owned(),
                        thread: Some(thread),
                    };
                    self.arrive_at(place, touch, cx);
                }
            }
            _ => {}
        }
    }

    /// At call `id` by its link: in the call already, nothing; asked in,
    /// answered; not asked, at its door, out of any other call or door and
    /// on the check; over or no such call, said on the check. The call is
    /// read first, so an end link right behind ([`Huddle::leave_call`])
    /// finds the arrival on its way and calls it off.
    fn arrive(&mut self, id: String, touch: bool, cx: &mut Context<Self>) {
        if self.call.as_ref().is_some_and(|call| call.id == id) {
            return;
        }
        let Some(me) = self.session.account else {
            return;
        };
        self.arriving = Some(id.clone());
        let asked = cx
            .host()
            .query(huddle_contract::ask::Call { id: id.clone() });
        cx.land(asked, move |view, call, cx| {
            // called off, or a later link's arrival is the one on its way
            if view.arriving.as_deref() != Some(id.as_str()) {
                return;
            }
            view.arriving = None;
            let call = match call {
                Ok(call) => call,
                Err(refusal) => return view.call_failed(&refusal.message, cx),
            };
            match call {
                None => view.said_on_the_check(words::NO_SUCH_CALL.into(), cx),
                Some(call) if call.ended.is_some() => {
                    view.said_on_the_check(words::CALL_ENDED.into(), cx)
                }
                Some(call) => view.arrive_known(id, call, me, touch, cx),
            }
        })
        .detach();
    }

    fn arrive_known(
        &mut self,
        id: String,
        call: huddle_contract::Call,
        me: u64,
        touch: bool,
        cx: &mut Context<Self>,
    ) {
        self.arriving = Some(id.clone());
        let host = cx.host();
        let asked = id.clone();
        let open = async move {
            let public = host
                .query(huddle_contract::ask::PublicRoom { id: asked.clone() })
                .await?;
            let held = host
                .query(huddle_contract::ask::HeldAt { call: asked })
                .await?;
            Ok::<_, Error>((public.is_some(), held.is_some()))
        };
        cx.land(open, move |view, open, cx| {
            if view.arriving.as_deref() != Some(id.as_str()) {
                return;
            }
            view.arriving = None;
            match open {
                Ok((true, _)) => view.prepare_entry(crate::entry::Intent::Join(id), cx),
                Ok(_) if call.asked(me) => view.answer(id, touch, cx),
                Ok((false, true)) => view.prepare_entry(crate::entry::Intent::Join(id), cx),
                Ok((false, false)) => {
                    if view.screen == Screen::Room {
                        view.leave(cx);
                    }
                    if view.door.as_ref().is_some_and(|door| door.id != id) {
                        view.leave_door(cx);
                    }
                    view.screen = Screen::Check;
                    view.follow_entry(cx);
                    view.list(cx);
                    view.ask_names(vec![call.caller], cx);
                    view.door = Some(AtTheDoor {
                        caller: call.caller,
                        stage: DoorStage::Asking,
                        _heard: follow_door(id.clone(), me, cx),
                        id,
                    });
                    cx.notify();
                }
                Err(error) => view.call_failed(&error.message, cx),
            }
        })
        .detach();
    }

    /// At `place` by its link: the call live there arrived at as its own
    /// link would be; with none, the check, to start one there.
    fn arrive_at(&mut self, place: Place, touch: bool, cx: &mut Context<Self>) {
        if self.session.account.is_none() {
            return;
        }
        let asked = cx.host().query(huddle_contract::ask::InPlace {
            place: place.clone(),
        });
        cx.land(asked, move |view, placed, cx| match placed {
            Ok(Some(placed)) => view.arrive(placed.call, touch, cx),
            Ok(None) => view.prepare_entry(crate::entry::Intent::Place(place), cx),
            Err(refusal) => view.call_failed(&refusal.message, cx),
        })
        .detach();
    }

    /// A call to one person, held in your direct room with them: the room
    /// opened (opening it again does nothing), then the call live there
    /// arrived at, or one started there ringing them.
    fn start_direct(&mut self, account: u64, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        let place = Place {
            channel: chat_contract::dm_channel_id(me, account),
            thread: None,
        };
        let op = chat_contract::Op::CreateDmChannel {
            counterpart: account,
            name: self.name(account),
        };
        let host = cx.host();
        let asked = place.clone();
        let opened = async move {
            let opened = host.ask::<Submit<chat_contract::Contract>>(op).await;
            let placed = host
                .query(huddle_contract::ask::InPlace { place: asked })
                .await;
            (opened, placed)
        };
        cx.spawn(async move |view, cx| {
            let (opened, placed) = opened.await;
            let _ = view.update(cx, |view, cx| {
                if let Some(why) = refused(opened) {
                    return view.call_failed(&why, cx);
                }
                match placed {
                    Ok(Some(placed)) => view.arrive(placed.call, false, cx),
                    Ok(None) => view.start_at(place, vec![account], cx),
                    Err(refusal) => view.call_failed(&refusal.message, cx),
                }
            });
        })
        .detach();
    }

    /// The call's start post at `place`: its link, under the id
    /// `huddle-<call>`, so the room keeps one post and its thread for it.
    fn post_start(&mut self, id: &str, place: Place, cx: &mut Context<Self>) {
        let Some(link) = ducklink::mint(
            &self.session.chain_id,
            huddle_contract::PROGRAM,
            &["call", id],
        ) else {
            return;
        };
        let room = chat_contract::room(&place.channel);
        let at = match place.thread {
            Some(root) => conversations_contract::Address::at(
                room,
                vec![conversations_contract::Part::new(
                    conversations_contract::address::MESSAGE,
                    &root.to_string(),
                )],
            ),
            None => conversations_contract::Address::of(room),
        };
        let op = conversations_contract::Op::Post {
            at,
            message_id: start_post(id),
            blocks: conversations_contract::parse_message(&link),
            in_timeline: false,
        };
        let posted = cx
            .host()
            .ask::<Submit<conversations_contract::Contract>>(op);
        cx.land(posted, |view, posted, cx| {
            if let Some(why) = refused(posted) {
                view.call_failed(&why, cx);
            }
        })
        .detach();
    }

    /// Calls an agent into a call held at a place: the room lent to one
    /// voice call of the speech view, which opens beside this one at the
    /// call's place to pick the agent; its voice speaks on your track.
    pub(crate) fn call_agent(&mut self, cx: &mut Context<Self>) {
        if self.lend.is_some() {
            return;
        }
        match self.agent_hosted {
            Some(true) => {}
            Some(false) => {
                self.say(words::AGENT_NEEDS_UPDATE.into(), About::Press);
                return cx.notify();
            }
            None => return,
        }
        let Some(call) = &self.call else {
            return;
        };
        let Some(place) = call.place.clone() else {
            return;
        };
        let Some(voice) = self.speech.runs_as().map(str::to_owned) else {
            return;
        };
        let id = call.id.clone();
        let host = cx.host();
        let (asked, channel) = (start_post(&id), place.channel.clone());
        let thread = async move {
            if place.thread.is_some() {
                return Ok::<_, Error>(place.thread);
            }
            let row = host
                .query(conversations_contract::ask::MessageById { message_id: asked })
                .await?;
            let room = chat_contract::room(&place.channel).key();
            Ok(row.filter(|row| row.root_key == room).map(|row| row.seq))
        };
        cx.land(thread, move |view, thread, cx| match thread {
            Ok(thread) => {
                let lent = Lent {
                    call: id,
                    channel,
                    thread,
                };
                view.lend_room(voice, lent, cx)
            }
            Err(refusal) => view.agent_failed(&design::sentence(&refusal), cx),
        })
        .detach();
    }

    fn lend_room(&mut self, voice: String, lent: Lent, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        let here = self.call.as_ref().is_some_and(|call| call.id == lent.call);
        if self.lend.is_some() || !here {
            return;
        }
        let route = lent.route();
        let route: Vec<&str> = route.iter().map(String::as_str).collect();
        let Some(link) = ducklink::mint(&self.session.chain_id, &voice, &route) else {
            return;
        };
        let lend = VoiceLend {
            room: lent.call.clone(),
            track: huddle_contract::voice_track(me),
            to: voice,
            hears: vec![huddle_contract::MICROPHONES.to_owned()],
            tracks: vec![huddle_contract::words_track(me)],
        };
        let call = lent.call.clone();
        let task = cx
            .follow::<VoiceLendRoom>(lend, move |view, item, cx| view.heard_lend(&call, item, cx));
        self.lend = Some(Lend {
            call: lent.call,
            stage: LendStage::InSpeech,
            speech: link,
            _lend: task,
        });
        self.show_speech(cx);
        cx.notify();
    }

    pub(crate) fn show_speech(&mut self, cx: &mut Context<Self>) {
        let Some(lend) = &self.lend else {
            return;
        };
        let call = lend.call.clone();
        let opened = cx.host().ask::<LinkPane>(lend.speech.clone());
        cx.land(opened, move |view, opened, cx| {
            if let Err(refusal) = opened {
                view.lend_failed(&call, &design::sentence(&refusal), cx);
            }
        })
        .detach();
    }

    fn heard_lend(&mut self, call: &str, item: Result<VoiceLent, Error>, cx: &mut Context<Self>) {
        let Some(lend) = self.lend.as_mut().filter(|lend| lend.call == call) else {
            return;
        };
        match item {
            Ok(VoiceLent::Claimed) => {
                lend.stage = LendStage::Speaking { since: self.ticks };
                self.came_about(About::Agent);
            }
            Ok(VoiceLent::Ended { reason }) => {
                self.lend = None;
                self.say(words::voice_ended(&reason), About::Agent);
            }
            Err(refusal) => return self.lend_failed(call, &design::sentence(&refusal), cx),
        }
        cx.notify();
    }

    fn lend_failed(&mut self, call: &str, why: &str, cx: &mut Context<Self>) {
        let lent_for_this_call = self.lend.as_ref().is_some_and(|lend| lend.call == call);
        if !lent_for_this_call {
            return;
        }
        self.lend = None;
        self.agent_failed(why, cx);
    }

    fn agent_failed(&mut self, why: &str, cx: &mut Context<Self>) {
        self.say(words::agent_failed(why), About::Agent);
        cx.notify();
    }

    /// Your agent out of the call: the lend dropped, which ends its call.
    pub(crate) fn dismiss_agent(&mut self, cx: &mut Context<Self>) {
        self.lend = None;
        cx.notify();
    }

    /// `note` said on the check, out of the room.
    fn said_on_the_check(&mut self, note: String, cx: &mut Context<Self>) {
        if self.screen == Screen::Room {
            self.leave(cx);
        }
        self.say(note, About::Press);
        cx.notify();
    }

    /// Ask to join: your knock at the door, waiting from now.
    pub(crate) fn ask_to_join(&mut self, cx: &mut Context<Self>) {
        let Some(door) = &mut self.door else { return };
        door.stage = DoorStage::Waiting;
        self.call_note = None;
        let id = door.id.clone();
        let knocked = cx
            .host()
            .ask::<Submit<huddle_contract::Contract>>(Op::Knock { call: id.clone() });
        cx.land(knocked, move |view, knocked, cx| {
            let Some(why) = refused(knocked) else { return };
            if let Some(door) = view.door.as_mut().filter(|door| door.id == id) {
                door.stage = DoorStage::Asking;
            }
            view.call_failed(&why, cx);
        })
        .detach();
        cx.notify();
    }

    /// Away from the door, back to the check: a knock still waiting is
    /// withdrawn.
    pub(crate) fn leave_door(&mut self, cx: &mut Context<Self>) {
        if let Some(door) = self.door.take() {
            if door.stage == DoorStage::Waiting {
                self.send(Op::Leave { call: door.id }, About::Press, cx);
            }
            self.call_note = None;
            cx.notify();
        }
    }

    fn door_moved(
        &mut self,
        id: String,
        me: u64,
        answered: Result<AtDoor, Error>,
        touch: bool,
        cx: &mut Context<Self>,
    ) {
        if self.door.as_ref().is_none_or(|door| door.id != id) {
            return;
        }
        let (call, knocks) = match answered {
            Ok(answered) => answered,
            Err(refusal) => return self.call_failed(&refusal.message, cx),
        };
        match call {
            None | Some(huddle_contract::Call { ended: Some(_), .. }) => {
                self.door = None;
                self.say(words::CALL_ENDED.into(), About::Press);
            }
            Some(call) if call.asked(me) => {
                self.door = None;
                self.answer(id, touch, cx);
            }
            Some(_) => {
                let standing = knocks
                    .into_iter()
                    .flatten()
                    .find(|knocking| knocking.account == me)
                    .map(|knocking| knocking.standing);
                let Some(door) = self
                    .door
                    .as_mut()
                    .filter(|door| door.stage != DoorStage::Asking)
                else {
                    return;
                };
                door.stage = match standing {
                    Some(Standing::TurnedAway) => DoorStage::TurnedAway,
                    Some(Standing::RanOut) => DoorStage::NoAnswer,
                    Some(Standing::Waiting) => DoorStage::Waiting,
                    Some(Standing::Admitted) | None => door.stage,
                };
            }
        }
        cx.notify();
    }

    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        if next == self.session {
            return;
        }
        let prev = std::mem::replace(&mut self.session, next);
        let principal_changed = self.session.account != prev.account
            || self.session.chain_id != prev.chain_id
            || self.session.signer != prev.signer;
        let elsewhere = !prev.connected || self.session.endpoint != prev.endpoint;
        if principal_changed {
            let owned_activity = self.call.is_some()
                || self.door.is_some()
                || self.starting.is_some()
                || self.arriving.is_some()
                || matches!(
                    self.entry.intent,
                    Some(
                        crate::entry::Intent::NewPublic
                            | crate::entry::Intent::Join(_)
                            | crate::entry::Intent::Place(_)
                    )
                );
            self.starting = None;
            self.arriving = None;
            self.entry.intent = None;
            if owned_activity {
                self.screen = Screen::Entry;
                self.monitor = false;
                self.menu = None;
            }
            self.call = None;
            self.lend = None;
            self.door = None;
            self.ringing = Reread::default();
            self.invitable = Loadable::Idle;
            self.read_calls(cx);
        } else if self.session.connected && elsewhere {
            // the call is to name the node the app is on now
            if let Some(call) = &mut self.call {
                call.row_asked = false;
            }
            self.join_row(cx);
            self.read_calls(cx);
        }
        self.follow_entry(cx);
        cx.notify();
    }

    /// The calls ringing you, as the program lists them at the chain's
    /// time.
    pub(crate) fn read_calls(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        cx.stand(
            self,
            |view| &mut view.ringing,
            huddle_contract::ask::Ringing { account },
            |calls| calls,
            |view, cx| {
                let ringing = view.ringing.ready().into_iter().flatten();
                let callers = ringing.map(|listed| listed.call.caller).collect();
                view.ask_names(callers, cx);
            },
        );
    }

    /// The calls ringing you, the one the room is in aside.
    pub(crate) fn rings(&self) -> Vec<&Listed> {
        let Some(ringing) = self.ringing.ready() else {
            return Vec::new();
        };
        let here = self.call.as_ref().map(|call| call.id.as_str());
        ringing
            .iter()
            .filter(|listed| Some(listed.id.as_str()) != here)
            .collect()
    }

    /// Who waits at the room's door, as the program lists them at the
    /// chain's time.
    fn knocked(
        &mut self,
        knocks: Result<Option<Vec<huddle_contract::Knocking>>, Error>,
        cx: &mut Context<Self>,
    ) {
        let knocks = match knocks {
            Ok(knocks) => knocks.unwrap_or_default(),
            Err(refusal) => return cx.log_refused("the door", &refusal),
        };
        let waiting: Vec<u64> = knocks
            .into_iter()
            .filter(|knocking| knocking.standing == Standing::Waiting)
            .map(|knocking| knocking.account)
            .collect();
        self.ask_names(waiting.clone(), cx);
        self.call_note.take_if(|note| match note.about {
            About::Knock(who) => !waiting.contains(&who),
            _ => false,
        });
        if let Some(call) = &mut self.call {
            call.answering.retain(|knocker| waiting.contains(knocker));
            call.waiting = waiting;
            cx.notify();
        }
    }

    /// Let `account`, knocking, in: asked in, their view joins at once.
    pub(crate) fn admit(&mut self, account: u64, cx: &mut Context<Self>) {
        self.answer_knock(account, |call, account| Op::Admit { call, account }, cx);
    }

    /// Turn `account`'s knock away.
    pub(crate) fn turn_away(&mut self, account: u64, cx: &mut Context<Self>) {
        self.answer_knock(account, |call, account| Op::TurnAway { call, account }, cx);
    }

    fn answer_knock(
        &mut self,
        account: u64,
        answer: fn(String, u64) -> Op,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = &mut self.call else { return };
        call.answering.insert(account);
        let op = answer(call.id.clone(), account);
        let sent = cx.host().ask::<Submit<huddle_contract::Contract>>(op);
        cx.land(sent, move |view, sent, cx| {
            let Some(why) = refused(sent) else { return };
            if let Some(call) = &mut view.call {
                call.answering.remove(&account);
            }
            view.failed(&why, About::Knock(account), cx);
        })
        .detach();
        cx.notify();
    }

    /// The call's link (`duck://<chain>/huddle/call/<id>`) onto the
    /// clipboard; Copy link says so until the next press in the room.
    pub(crate) fn copy_link(&mut self, cx: &mut Context<Self>) {
        self.acted();
        let Some(link) = self.call_link() else { return };
        let copied = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copied, |view, copied, cx| {
            match copied {
                Ok(()) => view.copied = true,
                Err(refusal) => view.say(words::call_trouble(&refusal.message), About::Press),
            }
            cx.notify();
        })
        .detach();
    }

    /// The link to the call the room is in, as a ring's notice carries it.
    pub(crate) fn call_link(&self) -> Option<String> {
        let call = self.call.as_ref()?;
        ducklink::mint(
            &self.session.chain_id,
            huddle_contract::PROGRAM,
            &["call", &call.id],
        )
    }

    fn card(&self) -> Option<Vec<String>> {
        let call = self.call.as_ref()?;
        Some(vec!["call".to_owned(), call.id.clone()])
    }

    pub(crate) fn card_up(&self) -> Option<bool> {
        self.cards.up(&self.card()?)
    }

    pub(crate) fn press_card(&mut self, cx: &mut Context<Self>) {
        self.acted();
        let Some(card) = self.card() else { return };
        let ask = view::ProgressAsk::of(
            huddle_contract::Query::LinkProgress,
            huddle_contract::Reply::LinkProgress,
        );
        self.cards.press(card, ask, cx, |view, refused, cx| {
            if let Some(refused) = refused {
                view.say(refused, About::Press);
            }
            cx.notify();
        });
        cx.notify();
    }

    /// Whether Copy link still says the link was copied.
    pub(crate) fn just_copied(&self) -> bool {
        self.copied
    }

    /// What identity calls `account`, or its number until it answers.
    pub(crate) fn name(&self, account: u64) -> String {
        (self.faces.name(account)).map_or_else(|| words::account(account), ToString::to_string)
    }

    /// Asks identity, once, who each of `accounts` is.
    pub(crate) fn ask_names(&mut self, accounts: Vec<u64>, cx: &mut Context<Self>) {
        for account in accounts {
            if !self.asked.insert(account) {
                continue;
            }
            let host = cx.host();
            let read = async move {
                host.query(::identity_contract::ask::Get { number: account })
                    .await
            };
            cx.land(read, |view, account, cx| {
                if let Ok(Some(account)) = account {
                    view.faces.meet(&account);
                    cx.notify();
                }
            })
            .detach();
        }
    }

    /// Everyone you can invite: identity's people, you aside, read anew
    /// whenever the list opens.
    pub(crate) fn read_invitable(&mut self, cx: &mut Context<Self>) {
        let me = self.session.account;
        let host = cx.host();
        let people = async move {
            let mut people = Vec::new();
            let mut after = None;
            loop {
                let (profiles, next) = host
                    .query(::identity_contract::ask::Profiles { after, limit: 100 })
                    .await?;
                people.extend(
                    profiles
                        .into_iter()
                        .filter(|profile| profile.kind == Account::User)
                        .filter(|profile| Some(profile.number) != me),
                );
                let Some(next) = next else { break };
                after = Some(next);
            }
            Ok::<Vec<Profile>, Error>(people)
        };
        cx.load(self, people, |view| &mut view.invitable);
    }

    /// Rings `account`: into the call under way, or a new call with you in
    /// it (its id minted by the host) when the room has none.
    pub(crate) fn invite(&mut self, account: u64, cx: &mut Context<Self>) {
        self.acted();
        self.call_note = None;
        self.ask_names(vec![account], cx);
        if let Some(call) = &self.call {
            let op = Op::Invite {
                call: call.id.clone(),
                accounts: vec![account],
            };
            self.send(op, About::Person(account), cx);
            return;
        }
        self.start_direct(account, cx);
    }

    /// Start a call: a new call with you alone in it, waiting for knocks
    /// at the link Copy link gives.
    pub(crate) fn start_alone(&mut self, cx: &mut Context<Self>) {
        self.call_note = None;
        if self.call.is_none() {
            self.start(Vec::new(), cx);
        }
    }

    /// A new call with you in it, its id minted by the host, ringing
    /// `invited`.
    fn start(&mut self, invited: Vec<u64>, cx: &mut Context<Self>) {
        self.start_with(Start::Ringing(invited), cx);
    }

    pub(crate) fn start_public(&mut self, cx: &mut Context<Self>) {
        self.start_with(Start::Public, cx);
    }

    pub(crate) fn start_at(&mut self, place: Place, invited: Vec<u64>, cx: &mut Context<Self>) {
        self.start_with(Start::At(place, invited), cx);
    }

    fn start_with(&mut self, start: Start, cx: &mut Context<Self>) {
        let place = match &start {
            Start::At(place, _) => Some(place.clone()),
            Start::Ringing(_) | Start::Public => None,
        };
        let request = StartRequest {
            session: self.session.clone(),
            token: std::rc::Rc::new(()),
            place,
        };
        self.starting = Some(request.clone());
        let minted = cx.host().ask::<HostId>("call".into());
        cx.land(minted, move |view, id, cx| {
            view.start_minted(request, start, id, cx);
        })
        .detach();
    }

    pub(crate) fn start_minted(
        &mut self,
        request: StartRequest,
        start: Start,
        id: Result<String, Error>,
        cx: &mut Context<Self>,
    ) {
        if !request.current(self) {
            return;
        }
        let id = match id {
            Ok(id) => id,
            Err(refusal) => {
                self.starting = None;
                return self.call_failed(&refusal.message, cx);
            }
        };
        self.leaves_as_the_view_goes(&id, cx);
        let op = match start {
            Start::Public => Op::StartPublic {
                call: id.clone(),
                title: None,
            },
            Start::Ringing(invited) => Op::Start {
                call: id.clone(),
                invited,
            },
            Start::At(place, invited) => Op::StartIn {
                call: id.clone(),
                place,
                invited,
            },
        };
        let started = cx.host().ask::<Submit<huddle_contract::Contract>>(op);
        cx.land(started, move |view, started, cx| {
            view.start_finished(request, id, started, cx);
        })
        .detach();
    }

    pub(crate) fn start_finished(
        &mut self,
        request: StartRequest,
        id: String,
        started: Result<Submitted, Error>,
        cx: &mut Context<Self>,
    ) {
        let current = request.current(self);
        if current {
            self.starting = None;
        }
        let taken = matches!(
            &started,
            Ok(Submitted::Refused { refusal, .. }) if refusal.code == ::program::code::ALREADY_EXISTS
        );
        match refused(started) {
            None if current => {
                self.enter_call(id.clone(), request.place.clone(), cx);
                self.join_row(cx);
                if let Some(place) = request.place.clone() {
                    self.post_start(&id, place, cx);
                }
            }
            None if request.same_principal(&self.session) => self.out_of(id, cx),
            Some(_)
                if current
                    && taken
                    && let Some(place) = request.place.clone() =>
            {
                self.arrive_at(place, false, cx)
            }
            Some(why) if current => self.call_failed(&why, cx),
            _ => {}
        }
    }

    /// Answers call `id`: in the room at once (on a phone, `touch`, where
    /// the view is; else floated), the microphone on (a phone that rang
    /// wants the call, not a settings page), the Join on its way.
    pub(crate) fn answer(&mut self, id: String, touch: bool, cx: &mut Context<Self>) {
        if self.call.as_ref().is_some_and(|call| call.id == id) {
            return;
        }
        if self.screen == Screen::Entry {
            self.list(cx);
        }
        self.entry.intent = None;
        self.hang_up(cx);
        // at another call's door, your knock there is withdrawn; let in at
        // this one's, it has done its work
        if self.door.as_ref().is_some_and(|door| door.id != id) {
            self.leave_door(cx);
        }
        self.door = None;
        self.call_note = None;
        self.muted = false;
        self.enter_call(id, None, cx);
        self.join_row(cx);
        match self.screen {
            Screen::Room => {}
            Screen::Entry | Screen::Check if touch => self.enter_room(cx),
            Screen::Entry | Screen::Check => self.join(cx),
        }
    }

    /// Says no to call `id`: its ring stops here at once, and for the
    /// program on the next block.
    pub(crate) fn decline(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(ringing) = self.ringing.ready_mut() {
            ringing.retain(|listed| listed.id != id);
        }
        self.send(Op::Decline { call: id }, About::Press, cx);
        cx.notify();
    }

    fn leave_call(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.arriving.as_deref() == Some(id) {
            self.arriving = None;
        }
        let pending_join = matches!(
            self.entry.intent.as_ref(),
            Some(crate::entry::Intent::Join(pending)) if pending == id
        );
        let joined = self.call.as_ref().is_some_and(|call| call.id == id);
        let leaving = pending_join || joined;
        if leaving {
            self.leave(cx);
        }
    }

    /// The host's to send once the view is gone: nothing of it runs as its pane closes.
    fn leaves_as_the_view_goes(&self, id: &str, cx: &mut Context<Self>) {
        let leave = Op::Leave { call: id.into() };
        cx.host()
            .farewell::<huddle_contract::Contract>(Some(&leave));
    }

    /// Out of the call: the pieces leave the frame with it, and the
    /// program hears `Leave`.
    pub(crate) fn hang_up(&mut self, cx: &mut Context<Self>) {
        self.starting = None;
        self.lend = None;
        self.arriving = None;
        self.sharing = false;
        self.sharing_trouble = None;
        if let Some(call) = self.call.take() {
            self.out_of(call.id, cx);
        }
    }

    /// Leaves call `id` for the program. The farewell stands until that landed, and is another
    /// call's by then if you went into one. A Leave the program refuses is of a call you are not in.
    fn out_of(&mut self, id: String, cx: &mut Context<Self>) {
        let left = cx
            .host()
            .ask::<Submit<huddle_contract::Contract>>(Op::Leave { call: id });
        cx.land(left, |view, left, cx| {
            let unsaid = match left {
                Ok(Submitted::Applied { .. } | Submitted::Refused { .. }) => None,
                left => refused(left),
            };
            if let Some(why) = unsaid {
                return view.call_failed(&why, cx);
            }
            let in_none = view.call.is_none() && view.starting.is_none();
            if in_none {
                cx.host().farewell::<huddle_contract::Contract>(None);
            }
        })
        .detach();
    }

    /// Into call `id`: its tracks followed, its door read; the pieces
    /// publish from the next frame.
    pub(crate) fn enter_call(
        &mut self,
        id: String,
        started_at: Option<Place>,
        cx: &mut Context<Self>,
    ) {
        if started_at.is_none() {
            self.read_place(id.clone(), cx);
        }
        let watch = cx.follow::<LiveTracks>(id.clone(), |view, item, cx| match item {
            Ok(Watching::Waiting) => view.join_row(cx),
            Ok(Watching::Announce(announce)) => view.announced(announce, cx),
            Err(refusal) => view.call_over(&refusal, cx),
        });
        self.leaves_as_the_view_goes(&id, cx);
        let door = cx.watch(
            huddle_contract::ask::Knocks { call: id.clone() },
            Self::knocked,
        );
        let mut call = Call::new(id, watch, door);
        call.place = started_at;
        self.call = Some(call);
        self.sharing = false;
        self.sharing_trouble = None;
        self.copied = false;
        let title = words::in_the_room(1);
        cx.host().notify::<HostTitle>(title);
        cx.notify();
    }

    fn read_place(&mut self, id: String, cx: &mut Context<Self>) {
        let held = cx
            .host()
            .query(huddle_contract::ask::HeldAt { call: id.clone() });
        cx.land(held, move |view, held, cx| {
            let Some(call) = view.call.as_mut().filter(|call| call.id == id) else {
                return;
            };
            if let Ok(place) = held {
                call.place = place;
                cx.notify();
            }
        })
        .detach();
    }

    fn heard_words(
        &mut self,
        id: &str,
        who: u64,
        item: Result<Received<Fragment>, Error>,
        cx: &mut Context<Self>,
    ) {
        let call = self.call.as_mut().filter(|call| call.id == id);
        let Some(words) = call.and_then(|call| call.words.get_mut(&who)) else {
            return;
        };
        match item {
            Ok(Received::Opened { .. }) => {
                words.fragments.clear();
                words.group = None;
            }
            Ok(Received::Object { group, value, .. }) => {
                let starts_whole = words.group.is_none_or(|held| group > held);
                if starts_whole {
                    words.fragments.clear();
                    words.group = Some(group);
                }
                let current = words.group == Some(group);
                if current {
                    words.fragments.push(value);
                }
            }
            Ok(Received::Waiting | Received::GroupEnd { .. }) => return,
            Err(refusal) => return cx.log_refused("a voice's transcript", &refusal),
        }
        let speakers: BTreeSet<u64> = words
            .fragments
            .iter()
            .flat_map(|fragment| fragment.who.iter().copied())
            .collect();
        self.ask_names(speakers.into_iter().collect(), cx);
        cx.notify();
    }

    /// Joins the call through the node this app is connected to, unless one
    /// is out: entering it, on the `Waiting` of a track the program has not
    /// granted yet, and once the app is on another node.
    pub(crate) fn join_row(&mut self, cx: &mut Context<Self>) {
        let Some(call) = &mut self.call else { return };
        if std::mem::replace(&mut call.row_asked, true) {
            return;
        }
        let id = call.id.clone();
        let status = cx.host().ask::<ChainStatus>(());
        cx.land(status, move |view, status, cx| {
            let still = view.call.as_ref().is_some_and(|call| call.id == id);
            if still {
                view.join_through(id, status, cx);
            }
        })
        .detach();
    }

    /// Names the node of `status` in the call `id`. One that does not read is
    /// a join that failed: the call would go on naming the node before it.
    fn join_through(
        &mut self,
        id: String,
        status: Result<NodeStatus, Error>,
        cx: &mut Context<Self>,
    ) {
        let node = match node_key(status) {
            Ok(node) => node,
            Err(why) => return self.join_failed(&id, &why, cx),
        };
        let call = id.clone();
        let joined = cx
            .host()
            .ask::<Submit<huddle_contract::Contract>>(Op::JoinThrough { call, node });
        cx.land(joined, move |view, joined, cx| {
            if let Some(why) = refused(joined) {
                view.join_failed(&id, &why, cx);
            }
        })
        .detach();
    }

    fn join_failed(&mut self, id: &str, why: &str, cx: &mut Context<Self>) {
        let Some(call) = self.call.as_mut().filter(|call| call.id == id) else {
            return;
        };
        // the next `Waiting` asks again
        call.row_asked = false;
        self.failed(why, About::Joining, cx);
    }

    /// A track of the call came up or went down: a microphone's brings its
    /// person in or out, a camera's their picture.
    fn announced(&mut self, announce: LiveAnnounce, cx: &mut Context<Self>) {
        let me = self.session.account;
        let Some(call) = &mut self.call else { return };
        let who = announce.by;
        if Some(who) == me {
            return;
        }
        if announce.name == huddle_contract::microphone_track(who) {
            match announce.up {
                true => {
                    call.people.entry(who).or_default();
                }
                false => {
                    call.people.remove(&who);
                }
            }
            call.hand_on();
            let count = call.count();
            if announce.up {
                self.came_about(About::Person(who));
            }
            cx.host().notify::<HostTitle>(words::in_the_room(count));
            self.ask_names(vec![who], cx);
        } else if announce.name == huddle_contract::camera_track(who) {
            match announce.up {
                true => call.cameras.insert(who),
                false => call.cameras.remove(&who),
            };
            if let Some(person) = call.people.get_mut(&who) {
                // a picture placed anew starts over
                person.picture = MediaState::default();
            }
        } else if announce.name == huddle_contract::screen_track(who) {
            match announce.up {
                true => call.screens.insert(who),
                false => call.screens.remove(&who),
            };
        } else if announce.name == huddle_contract::sound_track(who) {
            match announce.up {
                true => call.sounds.insert(who),
                false => call.sounds.remove(&who),
            };
        } else if announce.name == huddle_contract::voice_track(who) {
            match announce.up {
                true => call.voices.insert(who, self.ticks),
                false => call.voices.remove(&who),
            };
        } else if announce.name == huddle_contract::words_track(who) {
            match announce.up {
                true => {
                    let id = call.id.clone();
                    let request = LiveSubscribe {
                        track: LiveTrack {
                            room: id.clone(),
                            name: announce.name.clone(),
                        },
                        from: LiveStart::Latest,
                    };
                    let heard = subscribe(cx, request, move |view: &mut Huddle, item, cx| {
                        view.heard_words(&id, who, item, cx)
                    });
                    let words = Words {
                        fragments: Vec::new(),
                        group: None,
                        _heard: heard,
                    };
                    call.words.insert(who, words);
                }
                false => {
                    call.words.remove(&who);
                }
            }
        }
        cx.notify();
    }

    /// One of your own publishing pieces told how its track stands:
    /// `Waiting` asks for the row, `Up` clears the ask for the next one.
    pub(crate) fn heard_own_track(&mut self, track: &TrackState, cx: &mut Context<Self>) {
        match track {
            TrackState::Waiting => self.join_row(cx),
            TrackState::Up { .. } => {
                if let Some(call) = &mut self.call {
                    call.row_asked = false;
                }
                self.came_about(About::Joining);
            }
            TrackState::None | TrackState::Ended { .. } => {}
        }
    }

    /// A piece of `who`'s told its state: a voice's speaking hands the main
    /// tile on as the one holding it stops.
    pub(crate) fn heard_person(
        &mut self,
        who: u64,
        piece: Piece,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = &mut self.call else { return };
        let Some(person) = call.people.get_mut(&who) else {
            return;
        };
        let was_speaking = person.voice.speaking;
        match piece {
            Piece::Voice => person.voice = state.clone(),
            Piece::Picture => person.picture = state.clone(),
        }
        if piece == Piece::Voice && !was_speaking && state.speaking {
            call.last_spoke = Some(who);
        }
        call.hand_on();
        cx.notify();
    }

    /// Whether the room says it is reconnecting: a track of yours not up.
    fn reconnecting(&self) -> bool {
        let down = |state: &MediaState| {
            matches!(state.track, TrackState::Waiting | TrackState::Ended { .. })
        };
        let camera = self.camera_placed() && down(&self.camera_state);
        self.call.is_some() && (down(&self.mic_state) || camera)
    }

    /// What the room waits on: a track of yours, or someone's.
    fn awaits(&self) -> Option<&'static str> {
        let connecting = self.call.as_ref().is_some_and(Call::connecting);
        match (self.reconnecting(), connecting) {
            (true, _) => Some(words::RECONNECTING),
            (false, true) => Some(words::CONNECTING),
            (false, false) => None,
        }
    }

    /// Whether the room's line waits on a track, and so spins.
    pub(crate) fn waits(&self) -> bool {
        !self.noting() && self.awaits().is_some()
    }

    /// Whether the room's line says the note: there is one, and nothing is
    /// reconnecting, which wins while it holds.
    pub(crate) fn noting(&self) -> bool {
        self.call_note.is_some() && !self.reconnecting()
    }

    /// What the room's line (the network row) says, if anything: a track
    /// it waits on, why the call's last op did not go through, or the
    /// camera sending less picture (the host's words).
    pub(crate) fn network(&self) -> Option<String> {
        if self.noting() {
            return self.note();
        }
        if let Some(awaited) = self.awaits() {
            return Some(awaited.into());
        }
        if let Some(trouble) = &self.sharing_trouble {
            return Some(trouble.clone());
        }
        if let Some(problem) = self.call.as_ref().and_then(Call::speaker_problem) {
            return Some(problem.to_owned());
        }
        let camera = &self.camera_state;
        (self.call.is_some()
            && self.camera_placed()
            && camera.status == MediaStatus::Live
            && !camera.detail.is_empty())
        .then(|| camera.detail.clone())
    }

    /// Who is in the room, you among them.
    pub(crate) fn people_here(&self) -> usize {
        self.call.as_ref().map_or(1, Call::count)
    }

    /// The call's tracks were refused for good: the grant taken back (the
    /// caller ended it, or it was over: nothing to leave), or no live
    /// connection (left, so no one waits on you). Out of the room and back
    /// on the desk, with why.
    fn call_over(&mut self, refusal: &Error, cx: &mut Context<Self>) {
        let note = match refusal.code.as_str() {
            "not_granted" => {
                self.call = None;
                cx.host().farewell::<huddle_contract::Contract>(None);
                words::CALL_ENDED.into()
            }
            _ => words::call_trouble(&refusal.message),
        };
        self.leave(cx);
        self.say(note, About::Press);
    }

    /// An op of the call refused: said.
    fn call_failed(&mut self, why: &str, cx: &mut Context<Self>) {
        self.failed(why, About::Press, cx);
    }

    fn failed(&mut self, why: &str, about: About, cx: &mut Context<Self>) {
        self.say(words::call_trouble(why), about);
        cx.notify();
    }

    fn say(&mut self, words: String, about: About) {
        self.call_note = Some(Note { words, about });
    }

    pub(crate) fn note(&self) -> Option<String> {
        self.call_note.as_ref().map(|note| note.words.clone())
    }

    fn came_about(&mut self, what: About) {
        self.call_note.take_if(|note| note.about == what);
    }

    /// Sends `op`; a refusal is said in the room until what it was for comes
    /// about.
    fn send(&mut self, op: Op, about: About, cx: &mut Context<Self>) {
        let sent = cx.host().ask::<Submit<huddle_contract::Contract>>(op);
        cx.land(sent, move |view, sent, cx| {
            if let Some(why) = refused(sent) {
                view.failed(&why, about, cx);
            }
        })
        .detach();
    }
}

type AtDoor = (
    Option<huddle_contract::Call>,
    Option<Vec<huddle_contract::Knocking>>,
);

fn follow_door(id: String, me: u64, cx: &mut Context<Huddle>) -> Task<()> {
    let asked = id.clone();
    cx.keep(
        move |_, reading| {
            let (host, id) = (reading.host(), asked.clone());
            async move {
                let call = host
                    .query(huddle_contract::ask::Call { id: id.clone() })
                    .await?;
                Ok((
                    call,
                    host.query(huddle_contract::ask::Knocks { call: id })
                        .await?,
                ))
            }
        },
        move |_, answered: Result<AtDoor, Error>, cx| {
            let id = id.clone();
            cx.spawn(async move |view, cx| {
                let _ = view.update_in(cx, |view, window, cx| {
                    view.door_moved(id, me, answered, window.touch(), cx)
                });
            })
            .detach();
        },
    )
}

fn start_post(call: &str) -> String {
    format!("huddle-{call}")
}

/// The key of the node this app is connected to, or why it does not read.
fn node_key(status: Result<NodeStatus, Error>) -> Result<[u8; 32], String> {
    let status = status.map_err(|refusal| refusal.message)?;
    <[u8; 32]>::try_from(status.identity).map_err(|_| words::NO_ANSWER.into())
}

/// Why an op did not go through, or `None` when it did.
fn refused(submitted: Result<Submitted, Error>) -> Option<String> {
    match submitted {
        Ok(Submitted::Applied { .. }) => None,
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Some(refusal.message),
        Ok(Submitted::InDoubt { .. }) => Some(words::NO_ANSWER.into()),
    }
}
