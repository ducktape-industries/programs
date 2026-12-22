//! Call membership, private admission and owned asynchronous starts.
use std::collections::{BTreeMap, BTreeSet};

use huddle_contract::{Listed, Op, Place, Standing};
use identity_contract::{Contract as Identity, Kind as Account, Profile};
use speech_contract::words::Fragment;
use view::live::{Received, subscribe};
use view::methods::{
    ClipboardWrite, LinkPane, LiveAnnounce, LiveStart, LiveSubscribe, LiveTrack, Submitted,
    VoiceLend, VoiceLendRoom, VoiceLent, Watching,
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

/// How long the main tile stays with whoever took it before the next one
/// to start speaking takes it, in the view's seconds.
const SPEAKER_HOLD: u64 = 2;

/// How long a person's track may stay `Starting` before the room says it
/// is reconnecting, in the view's seconds.
const SLOW_START: u64 = 2;

/// How long the room says why an op of the call did not go through, in the
/// view's seconds: the call goes on, and the line is the network's again.
pub(crate) const NOTE_SECONDS: u64 = 5;

/// The most people the desktop's stage shows; the rest are a "+N" chip.
pub(crate) const STAGE: usize = 6;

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
    /// Who waits at the call's door, as the program last listed them.
    pub(crate) knocks: Vec<u64>,
    /// The room's track list, followed while in the call.
    _watch: Task<()>,
    /// A Join went out for the `Waiting` heard; cleared when a track is up
    /// or the Join is refused, so each `Waiting` sends one.
    row_asked: bool,
    /// Who holds the main tile, and since when.
    speaker: Option<(u64, u64)>,
    /// The last person whose voice turned to speaking: the main tile's
    /// next holder once the hold is out.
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
    /// When one of their pieces began waiting for its first objects, by
    /// the view's seconds; `None` while none waits.
    starting_since: Option<u64>,
}

/// You at the door of a call you were not asked into: which, whose, and where you stand.
pub(crate) struct AtTheDoor {
    pub(crate) id: String,
    pub(crate) caller: u64,
    pub(crate) stage: DoorStage,
}

/// Which of a person's pieces told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Voice,
    Picture,
}

impl Person {
    /// Starts or stops the clock of a piece waiting: a piece placed anew
    /// waits (the host tells a state only when it moves off `Starting`),
    /// and a picture is drawn only while their `camera` is up.
    fn clock(&mut self, now: u64, camera: bool) {
        let starting = self.voice.status == MediaStatus::Starting
            || (camera && self.picture.status == MediaStatus::Starting);
        self.starting_since = match (starting, self.starting_since) {
            (true, None) => Some(now),
            (true, since) => since,
            (false, _) => None,
        };
    }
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

    fn new(id: String, watch: Task<()>) -> Self {
        Self {
            id,
            people: BTreeMap::new(),
            cameras: BTreeSet::new(),
            screens: BTreeSet::new(),
            sounds: BTreeSet::new(),
            knocks: Vec::new(),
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
            .map(|(account, _)| account)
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

    /// Who is in the call, you among them.
    pub(crate) fn count(&self) -> usize {
        self.people.len() + 1
    }

    /// The main tile handed on, at `now`: to the last person whose voice
    /// turned to speaking, once its holder has had it [`SPEAKER_HOLD`]
    /// (at once when its holder left). No one speaking since, it stays.
    fn hand_on(&mut self, now: u64) {
        let held = self.speaker.is_some_and(|(account, since)| {
            self.people.contains_key(&account) && now < since + SPEAKER_HOLD
        });
        if held {
            return;
        }
        if let Some(last) = self.last_spoke.filter(|n| self.people.contains_key(n))
            && self.speaker.map(|(account, _)| account) != Some(last)
        {
            self.speaker = Some((last, now));
        }
    }

    /// Whether a person's track has waited longer than [`SLOW_START`].
    pub(crate) fn slow(&self, now: u64) -> bool {
        self.people.values().any(|person| {
            person
                .starting_since
                .is_some_and(|since| now >= since + SLOW_START)
        })
    }
}

impl Huddle {
    /// Follows what calls need for as long as the view runs: the session
    /// (who you are), the program's blocks (the calls ringing you) and the
    /// links opened into the view ([`Huddle::opened`]).
    pub(crate) fn watch_calls(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(next) => view.session_changed(next, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        let listing = huddle_contract::ask::PublicRooms {
            page: store::PageRequest::default(),
        };
        let ringing = huddle_contract::ask::Ringing { account: 0 };
        let knocks = huddle_contract::ask::Knocks {
            call: String::new(),
        };
        cx.follow_reads::<huddle_contract::Contract>(
            &[&listing, &ringing, &knocks],
            |view, change, cx| match change {
                Ok(change) => {
                    let listing = huddle_contract::ask::PublicRooms {
                        page: store::PageRequest::default(),
                    };
                    let refresh_entry = view.screen == Screen::Entry && touches(&change, &listing);
                    if refresh_entry {
                        view.read_public(true, cx);
                        view.read_active(cx);
                    }
                    let Some(account) = view.session.account else {
                        return;
                    };
                    let knocks_at = |id: &str| huddle_contract::ask::Knocks {
                        call: id.to_owned(),
                    };
                    let ringing = huddle_contract::ask::Ringing { account };
                    if touches(&change, &ringing) {
                        view.read_calls(cx);
                    }
                    if let Some(call) = &view.call
                        && touches(&change, &knocks_at(&call.id))
                    {
                        view.read_knocks(cx);
                    }
                    if let Some(door) = &view.door
                        && touches(&change, &knocks_at(&door.id))
                    {
                        view.check_door(cx);
                    }
                }
                Err(refusal) => cx.log_refused("huddle's blocks", &refusal),
            },
        )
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
                    view.list(cx);
                    view.ask_names(vec![call.caller], cx);
                    view.door = Some(AtTheDoor {
                        id,
                        caller: call.caller,
                        stage: DoorStage::Asking,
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
                self.say(words::AGENT_NEEDS_UPDATE.into());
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
            Ok(thread) => view.lend_room(id, channel, thread, cx),
            Err(refusal) => view.agent_failed(&design::sentence(&refusal), cx),
        })
        .detach();
    }

    fn lend_room(
        &mut self,
        id: String,
        channel: String,
        thread: Option<u64>,
        cx: &mut Context<Self>,
    ) {
        let Some(me) = self.session.account else {
            return;
        };
        let here = self.call.as_ref().is_some_and(|call| call.id == id);
        if self.lend.is_some() || !here {
            return;
        }
        let mut route = vec!["huddle".to_owned(), id.clone(), channel];
        route.extend(thread.map(|thread| thread.to_string()));
        let route: Vec<&str> = route.iter().map(String::as_str).collect();
        let Some(link) = ducklink::mint(&self.session.chain_id, speech_contract::PROGRAM, &route)
        else {
            return;
        };
        let lend = VoiceLend {
            room: id.clone(),
            track: huddle_contract::voice_track(me),
            to: speech_contract::PROGRAM.to_owned(),
            hears: vec![huddle_contract::MICROPHONES.to_owned()],
            tracks: vec![huddle_contract::words_track(me)],
        };
        let lent = id.clone();
        let task = cx
            .follow::<VoiceLendRoom>(lend, move |view, item, cx| view.heard_lend(&lent, item, cx));
        self.lend = Some(Lend {
            call: id,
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
            Ok(VoiceLent::Claimed) => lend.stage = LendStage::Speaking { since: self.ticks },
            Ok(VoiceLent::Ended { reason }) => {
                self.lend = None;
                self.say(words::voice_ended(&reason));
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
        self.say(words::agent_failed(why));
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
        self.say(note);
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
                self.send(Op::Leave { call: door.id }, cx);
            }
            self.call_note = None;
            cx.notify();
        }
    }

    /// A block wrote the door's call: let in, you join (as a phone or a
    /// desktop does); once you asked, turned away or run out, the door
    /// says so; the call gone, the check does.
    fn check_door(&mut self, cx: &mut Context<Self>) {
        let (Some(door), Some(me)) = (&self.door, self.session.account) else {
            return;
        };
        let id = door.id.clone();
        let host = cx.host();
        let read = id.clone();
        let asked = async move {
            let call = host
                .query(huddle_contract::ask::Call { id: read.clone() })
                .await?;
            let knocks = host
                .query(huddle_contract::ask::Knocks { call: read })
                .await?;
            Ok::<_, Error>((call, knocks))
        };
        cx.spawn(async move |view, cx| {
            let answered = asked.await;
            let _ = view.update_in(cx, |view, window, cx| {
                // away from this door, or at another, since it was read
                if view.door.as_ref().is_none_or(|door| door.id != id) {
                    return;
                }
                let (call, knocks) = match answered {
                    Ok(answered) => answered,
                    Err(refusal) => return view.call_failed(&refusal.message, cx),
                };
                match call {
                    None | Some(huddle_contract::Call { ended: Some(_), .. }) => {
                        view.door = None;
                        view.say(words::CALL_ENDED.into());
                    }
                    Some(call) if call.asked(me) => {
                        view.door = None;
                        view.answer(id, window.touch(), cx);
                    }
                    Some(_) => {
                        let standing = knocks
                            .into_iter()
                            .flatten()
                            .find(|knocking| knocking.account == me)
                            .map(|knocking| knocking.standing);
                        // not asked yet on this visit: a knock from before
                        // is not this one's answer
                        let Some(door) = view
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
            });
        })
        .detach();
    }

    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        if next == self.session {
            return;
        }
        let prev = std::mem::replace(&mut self.session, next);
        self.read_public(true, cx);
        self.read_active(cx);
        let principal_changed = self.session.account != prev.account
            || self.session.chain_id != prev.chain_id
            || self.session.signer != prev.signer;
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
            self.entry.rooms.clear();
            self.entry.active.clear();
            self.invitable = Loadable::Idle;
            self.read_calls(cx);
        } else if self.session.connected && !prev.connected {
            // a reconnect hears `Waiting` again, and Joins again on it
            if let Some(call) = &mut self.call {
                call.row_asked = false;
            }
            self.read_calls(cx);
        }
        cx.notify();
    }

    /// The calls ringing you, as the program lists them at the chain's
    /// time.
    pub(crate) fn read_calls(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.session.account else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.ringing,
            |_, cx| cx.host().query(huddle_contract::ask::Ringing { account }),
            Self::read_calls,
            Self::ringing_landed,
        );
    }

    fn ringing_landed(&mut self, cx: &mut Context<Self>) {
        if let Some(refusal) = self.ringing.refused().or(self.ringing.failed()) {
            cx.log_refused("the calls ringing you", refusal);
        }
        if let Some(calls) = self.ringing.ready() {
            let callers = calls.iter().map(|listed| listed.call.caller).collect();
            self.ask_names(callers, cx);
        }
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

    pub(crate) fn call_tick(&mut self, cx: &mut Context<Self>) {
        let now = self.ticks;
        if let Some(call) = &mut self.call {
            call.hand_on(now);
        }
        if self.screen == Screen::Room && now >= self.noted + NOTE_SECONDS {
            self.call_note = None;
        }
        if self.copied.is_some_and(|at| now >= at + NOTE_SECONDS) {
            self.copied = None;
            cx.notify();
        }
    }

    /// Who waits at the room's door, as the program lists them at the
    /// chain's time.
    pub(crate) fn read_knocks(&mut self, cx: &mut Context<Self>) {
        let Some(call) = &self.call else { return };
        let id = call.id.clone();
        let knocks = cx
            .host()
            .query(huddle_contract::ask::Knocks { call: id.clone() });
        cx.land(knocks, move |view, knocks, cx| {
            let waiting: Vec<u64> = match knocks {
                Ok(Some(knocks)) => knocks
                    .into_iter()
                    .filter(|knocking| knocking.standing == Standing::Waiting)
                    .map(|knocking| knocking.account)
                    .collect(),
                Ok(None) => Vec::new(),
                Err(refusal) => return cx.log_refused("the door", &refusal),
            };
            view.ask_names(waiting.clone(), cx);
            if let Some(call) = view.call.as_mut().filter(|call| call.id == id) {
                call.knocks = waiting;
                cx.notify();
            }
        })
        .detach();
    }

    /// Let `account`, knocking, in: asked in, their view joins at once.
    pub(crate) fn admit(&mut self, account: u64, cx: &mut Context<Self>) {
        self.answer_knock(account, |call, account| Op::Admit { call, account }, cx);
    }

    /// Turn `account`'s knock away.
    pub(crate) fn turn_away(&mut self, account: u64, cx: &mut Context<Self>) {
        self.answer_knock(account, |call, account| Op::TurnAway { call, account }, cx);
    }

    /// `answer` sent for `account`'s knock, which leaves the door at once;
    /// a refusal brings it back with the next read.
    fn answer_knock(
        &mut self,
        account: u64,
        answer: fn(String, u64) -> Op,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = &mut self.call else { return };
        call.knocks.retain(|knocker| *knocker != account);
        let op = answer(call.id.clone(), account);
        self.send(op, cx);
        cx.notify();
    }

    /// The call's link (`duck://<chain>/huddle/call/<id>`) onto the
    /// clipboard; Copy link says so for [`NOTE_SECONDS`].
    pub(crate) fn copy_link(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.call_link() else { return };
        let copied = cx.host().ask::<ClipboardWrite>(link);
        cx.land(copied, |view, copied, cx| {
            match copied {
                Ok(()) => view.copied = Some(view.ticks),
                Err(refusal) => view.say(words::call_trouble(&refusal.message)),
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

    /// Whether Copy link still says the link was copied.
    pub(crate) fn just_copied(&self) -> bool {
        self.copied.is_some()
    }

    /// What identity calls `account`, or its number until it answers.
    pub(crate) fn name(&self, account: u64) -> String {
        self.names
            .get(&account)
            .cloned()
            .unwrap_or_else(|| words::account(account))
    }

    /// Asks identity for each of `accounts` not named yet.
    pub(crate) fn ask_names(&mut self, accounts: Vec<u64>, cx: &mut Context<Self>) {
        for account in accounts {
            if self.names.contains_key(&account) {
                continue;
            }
            // asked once: the number stands in until the answer lands
            self.names.insert(account, words::account(account));
            let profile = cx
                .host()
                .ask::<Query<Identity>>(::identity_contract::Query::Profile { number: account });
            cx.land(profile, move |view, profile, cx| {
                if let Ok(::identity_contract::Reply::Profile(Some(profile))) = profile {
                    view.names.insert(account, profile.name);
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
        self.call_note = None;
        self.ask_names(vec![account], cx);
        if let Some(call) = &self.call {
            let op = Op::Invite {
                call: call.id.clone(),
                accounts: vec![account],
            };
            self.send(op, cx);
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
                if let Some(place) = request.place.clone() {
                    self.post_start(&id, place, cx);
                }
            }
            None if request.same_principal(&self.session) => self.send(Op::Leave { call: id }, cx),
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
        self.send(Op::Decline { call: id }, cx);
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

    /// Out of the call: the pieces leave the frame with it, and the
    /// program hears `Leave`.
    pub(crate) fn hang_up(&mut self, cx: &mut Context<Self>) {
        self.starting = None;
        self.lend = None;
        self.arriving = None;
        self.sharing = false;
        self.sharing_trouble = None;
        if let Some(call) = self.call.take() {
            self.send(Op::Leave { call: call.id }, cx);
        }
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
        let mut call = Call::new(id, watch);
        call.place = started_at;
        self.call = Some(call);
        self.sharing = false;
        self.sharing_trouble = None;
        self.copied = None;
        self.read_knocks(cx);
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
        let unnamed: Vec<u64> = speakers
            .into_iter()
            .filter(|account| !self.names.contains_key(account))
            .collect();
        if !unnamed.is_empty() {
            self.ask_names(unnamed, cx);
        }
        cx.notify();
    }

    /// The program has not granted a track of the call yet: Join, unless
    /// one is out for this `Waiting`.
    pub(crate) fn join_row(&mut self, cx: &mut Context<Self>) {
        let Some(call) = &mut self.call else { return };
        if std::mem::replace(&mut call.row_asked, true) {
            return;
        }
        let id = call.id.clone();
        let joined = cx
            .host()
            .ask::<Submit<huddle_contract::Contract>>(Op::Join { call: id.clone() });
        cx.land(joined, move |view, joined, cx| {
            let Some(why) = refused(joined) else { return };
            let Some(call) = view.call.as_mut().filter(|call| call.id == id) else {
                return;
            };
            // the next `Waiting` asks again
            call.row_asked = false;
            view.call_failed(&why, cx);
        })
        .detach();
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
                    let camera = call.cameras.contains(&who);
                    call.people
                        .entry(who)
                        .or_default()
                        .clock(self.ticks, camera);
                }
                false => {
                    call.people.remove(&who);
                }
            }
            call.hand_on(self.ticks);
            let count = call.count();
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
                person.clock(self.ticks, announce.up);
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
            }
            TrackState::None | TrackState::Ended { .. } => {}
        }
    }

    /// A piece of `who`'s told its state: a voice's speaking hands the main
    /// tile on; a piece waiting for its first objects starts the clock the
    /// network row reads.
    pub(crate) fn heard_person(
        &mut self,
        who: u64,
        piece: Piece,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let now = self.ticks;
        let Some(call) = &mut self.call else { return };
        let camera = call.cameras.contains(&who);
        let Some(person) = call.people.get_mut(&who) else {
            return;
        };
        let was_speaking = person.voice.speaking;
        match piece {
            Piece::Voice => person.voice = state.clone(),
            Piece::Picture => person.picture = state.clone(),
        }
        person.clock(now, camera);
        if piece == Piece::Voice && !was_speaking && state.speaking {
            call.last_spoke = Some(who);
        }
        call.hand_on(now);
        cx.notify();
    }

    /// Whether the room says it is reconnecting: a track of yours not up,
    /// or someone's slow to come through.
    pub(crate) fn reconnecting(&self) -> bool {
        let Some(call) = &self.call else { return false };
        let down = |state: &MediaState| {
            matches!(state.track, TrackState::Waiting | TrackState::Ended { .. })
        };
        down(&self.mic_state)
            || (self.camera_placed() && down(&self.camera_state))
            || call.slow(self.ticks)
    }

    /// Whether the room's line says the note: there is one, and nothing is
    /// reconnecting, which wins while it holds.
    pub(crate) fn noting(&self) -> bool {
        self.call_note.is_some() && !self.reconnecting()
    }

    /// What the room's line (the network row) says, if anything:
    /// reconnecting, why the call's last op did not go through, or the
    /// camera sending less picture (the host's words).
    pub(crate) fn network(&self) -> Option<String> {
        if self.noting() {
            return self.call_note.clone();
        }
        if self.reconnecting() {
            return Some(words::RECONNECTING.into());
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
                words::CALL_ENDED.into()
            }
            _ => words::call_trouble(&refusal.message),
        };
        self.leave(cx);
        self.say(note);
    }

    /// An op of the call refused: said.
    fn call_failed(&mut self, why: &str, cx: &mut Context<Self>) {
        self.say(words::call_trouble(why));
        cx.notify();
    }

    /// `note` said from now.
    fn say(&mut self, note: String) {
        self.call_note = Some(note);
        self.noted = self.ticks;
    }

    /// Sends `op`; a refusal is said in the room.
    fn send(&mut self, op: Op, cx: &mut Context<Self>) {
        let sent = cx.host().ask::<Submit<huddle_contract::Contract>>(op);
        cx.land(sent, |view, sent, cx| {
            if let Some(why) = refused(sent) {
                view.call_failed(&why, cx);
            }
        })
        .detach();
    }
}

/// Whether a block (`None`: the first word, everything) wrote what
/// `query` reads.
fn touches<Q: ::program::Reads>(change: &Option<view::methods::Change>, query: &Q) -> bool {
    change
        .as_ref()
        .is_none_or(|change| change.touches::<huddle_contract::Contract, _>(query))
}

fn start_post(call: &str) -> String {
    format!("huddle-{call}")
}

/// Why an op did not go through, or `None` when it did.
fn refused(submitted: Result<Submitted, Error>) -> Option<String> {
    match submitted {
        Ok(Submitted::Applied { .. }) => None,
        Ok(Submitted::Refused { refusal, .. }) | Err(refusal) => Some(refusal.message),
        Ok(Submitted::InDoubt { .. }) => Some(words::NO_ANSWER.into()),
    }
}
