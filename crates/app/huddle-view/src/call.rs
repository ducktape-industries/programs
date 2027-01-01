//! Call membership, private admission, and the starts and arrivals on their way.
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

use huddle_contract::{Listed, Op, Place, Standing, Which};
use identity_role::{PageRequest, Sort};
use view::live::{Received, subscribe};
use view::methods::{
    ChainStatus, Interface, LiveAnnounce, LiveStart, LiveSubscribe, LiveTrack, NodeStatus,
    VoiceLend, VoiceLendRoom, VoiceLent, Watching,
};
use view::prelude::*;
use view::{Ended, Keystroke, Paged};
use voice_agents_trait::Lent;
use voice_agents_trait::words::Fragment;

use crate::closer::Watched;
use crate::entry::{Held, Intent};
use crate::pointing::Pointing;
use crate::spot::{OnThere, Spot};
use crate::words::{self, Device};
use crate::{DoorStage, Huddle, Screen, said};

#[derive(Clone)]
pub(crate) struct StartRequest {
    session: Session,
    token: std::rc::Rc<()>,
    spot: Option<Spot>,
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

/// What is read before the view goes into a call, and that call once it is known: an end link right
/// behind its answer calls it off by it.
pub(crate) struct Arrival {
    call: Option<String>,
    _reading: Task<()>,
}

/// The names a new call and the window it starts in go by.
pub(crate) struct Named {
    pub(crate) call: String,
    pub(crate) window: String,
}

/// Where a call you answer has its room: where the view is, or floated, which the host does at a
/// press alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Room {
    InPlace,
    Floated,
}

/// What a new call is: one ringing people, a public room, or one held at a
/// place, ringing people.
pub(crate) enum Start {
    Ringing(Vec<u64>),
    Public,
    At(Spot, Vec<u64>),
}

/// The calls ringing you, and by call what each is held on, where that is no room.
#[derive(Default, PartialEq)]
pub(crate) struct Rings {
    calls: Vec<Listed>,
    on: BTreeMap<String, String>,
}

/// The voice you called into a call: the room lent to it, where it stands,
/// and the link of Speech's view, drawn in the call: it picks the agent and
/// runs the voice for as long as it is drawn.
pub(crate) struct Lend {
    pub(crate) call: String,
    pub(crate) stage: LendStage,
    pub(crate) speech: String,
    _lend: Task<()>,
}

/// Where the voice you called stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LendStage {
    /// Lent: Speech's view offers the agents, and the one picked takes the room.
    Picking,
    /// The agent's voice took the room, and speaks on your track.
    Called,
}

/// The most people the desktop's stage shows; the rest are a "+N" chip.
pub(crate) const STAGE: usize = 6;
pub(crate) const COPY_LINK: &str = "huddle-copy-link";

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
    /// Everyone whose camera's track is up, in the room or not yet, with
    /// what their picture's piece last told: the room lists tracks in no set
    /// order, so a camera heard before its microphone still shows once its
    /// person is in, and goes on while that microphone is opened anew.
    pub(crate) cameras: BTreeMap<u64, MediaState>,
    pub(crate) screens: BTreeMap<u64, Watched>,
    pub(crate) sounds: BTreeMap<u64, MediaState>,
    pub(crate) key_held_to_talk: Option<Keystroke>,
    waiting: Vec<u64>,
    answering: BTreeSet<u64>,
    /// Whom the call rings now, as the program says it: until they join, decline or their ring runs out.
    rung: Vec<u64>,
    _door: view::Standing,
    _rung: view::Standing,
    tracks: Option<Task<()>>,
    through: bool,
    /// A Join went out for the `Waiting` heard; cleared when a track is up
    /// or the Join is refused, so each `Waiting` sends one.
    row_asked: bool,
    /// Who holds the main tile.
    speaker: Option<u64>,
    /// The last person whose voice turned to speaking: the main tile's
    /// next holder once the one holding it stops.
    last_spoke: Option<u64>,
    pub(crate) spot: Option<Spot>,
    pub(crate) held: Option<Held>,
    pub(crate) voices: BTreeMap<u64, AgentVoice>,
    /// The transcript of each other person's voice, read off their words track.
    pub(crate) words: BTreeMap<u64, Words>,
    pub(crate) pointing: Pointing,
    pub(crate) moved: Option<Moved>,
    lost: BTreeSet<u64>,
    others_joined: Option<Vec<u64>>,
    _roster: view::Standing,
}

/// What last moved in the call, numbered so that each is told once.
pub(crate) struct Moved {
    pub(crate) who: u64,
    pub(crate) what: Move,
    pub(crate) times: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Move {
    Came,
    Left,
    Shares,
    SharesNoMore,
    AgentCame,
    AgentLeft,
}

/// One voice's transcript as its words track carries it: the latest group, which starts whole.
pub(crate) struct Words {
    pub(crate) fragments: Vec<Fragment>,
    group: Option<u64>,
    _heard: Task<()>,
}

/// The voice of the agent someone called into the call.
pub(crate) struct AgentVoice {
    pub(crate) since: u64,
    pub(crate) heard: MediaState,
}

/// One other person in the call.
#[derive(Default)]
pub(crate) struct Person {
    /// What their voice's piece last told: whether they speak, and how its
    /// track stands.
    pub(crate) voice: MediaState,
}

/// You at the door of a call you were not asked into: which, whose, and where you stand, followed
/// while you are there.
pub(crate) struct AtTheDoor {
    pub(crate) id: String,
    pub(crate) caller: u64,
    pub(crate) stage: DoorStage,
    /// Your knock was read there: one gone after was withdrawn from another device.
    knocked: bool,
    _heard: Task<()>,
}

/// What is known of a call as you go into it, before its room has read any of it.
#[derive(Default)]
pub(crate) struct Known {
    pub(crate) spot: Option<Spot>,
    pub(crate) held: Option<Held>,
    pub(crate) joined: Option<Vec<u64>>,
}

impl Known {
    fn of(call: huddle_contract::Call) -> Self {
        Self {
            spot: None,
            held: Some(Held::By(call.caller)),
            joined: Some(call.joined),
        }
    }

    fn started_at(spot: Option<Spot>) -> Self {
        Self {
            spot,
            held: None,
            joined: Some(Vec::new()),
        }
    }
}

/// Which of a person's pieces told.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Voice,
    Picture,
    /// Their shared screen.
    Screen,
    /// Their shared screen's sound.
    Sound,
    /// The voice of the agent they called.
    Agent,
}

impl Call {
    fn speaker_problem(&self) -> Option<&str> {
        let people = self.people.values().map(|person| &person.voice);
        let agents = self.voices.values().map(|voice| &voice.heard);
        (people.chain(self.sounds.values()).chain(agents))
            .find_map(|played| said(&played.speaker_problem))
    }

    fn piece(&mut self, who: u64, piece: Piece) -> Option<&mut MediaState> {
        match piece {
            Piece::Voice => Some(&mut self.people.get_mut(&who)?.voice),
            Piece::Picture => self.cameras.get_mut(&who),
            Piece::Screen => Some(&mut self.screens.get_mut(&who)?.told),
            Piece::Sound => self.sounds.get_mut(&who),
            Piece::Agent => Some(&mut self.voices.get_mut(&who)?.heard),
        }
    }

    fn moves(&mut self, who: u64, what: Move) {
        let times = self.moved.as_ref().map_or(0, |moved| moved.times) + 1;
        self.moved = Some(Moved { who, what, times });
    }

    fn forget_the_list(&mut self) {
        self.tracks = None;
        self.lost
            .extend(std::mem::take(&mut self.people).into_keys());
        self.cameras.clear();
        self.screens.clear();
        self.sounds.clear();
        self.voices.clear();
        self.words.clear();
        self.pointing.forget_the_list();
    }

    pub(crate) fn shown_screen(&self) -> Option<u64> {
        self.screens
            .keys()
            .copied()
            .find(|who| self.people.contains_key(who))
    }

    fn new(id: String, tracks: Task<()>, [door, roster, rung]: [view::Standing; 3]) -> Self {
        Self {
            id,
            people: BTreeMap::new(),
            cameras: BTreeMap::new(),
            screens: BTreeMap::new(),
            sounds: BTreeMap::new(),
            key_held_to_talk: None,
            waiting: Vec::new(),
            answering: BTreeSet::new(),
            rung: Vec::new(),
            _door: door,
            _rung: rung,
            tracks: Some(tracks),
            through: false,
            row_asked: false,
            speaker: None,
            last_spoke: None,
            spot: None,
            held: None,
            voices: BTreeMap::new(),
            words: BTreeMap::new(),
            pointing: Pointing::default(),
            moved: None,
            lost: BTreeSet::new(),
            others_joined: None,
            _roster: roster,
        }
    }

    pub(crate) fn order(&self) -> Vec<u64> {
        let mut others = self.others_joined.clone().unwrap_or_default();
        let heard = self.people.keys().copied();
        let not_yet_read: Vec<u64> = heard.filter(|who| !others.contains(who)).collect();
        others.extend(not_yet_read);
        let holds_it = |who: &u64| Some(*who) == self.speaker;
        if let Some(at) = others.iter().position(holds_it) {
            others[..=at].rotate_right(1);
        }
        others
    }

    pub(crate) fn knocks(&self) -> Vec<u64> {
        let waiting = self.waiting.iter().copied();
        waiting
            .filter(|knocker| !self.answering.contains(knocker))
            .collect()
    }

    pub(crate) fn count_besides(&self, mover: u64) -> usize {
        let others = self.order().into_iter();
        1 + others.filter(|who| *who != mover).count()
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

    pub(crate) fn connecting(&self) -> bool {
        let unopened =
            |person: &Person| matches!(person.voice.track, TrackState::None | TrackState::Waiting);
        self.people.values().any(unopened)
    }
}

impl Huddle {
    pub(crate) fn watch_calls(&mut self, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |view, session, cx| match session {
            Ok(next) => view.session_changed(next, cx),
            Err(refusal) => cx.log_refused("the session", &refusal),
        })
        .detach();
        cx.follow::<WatchKey>((), |view, key, cx| match key {
            Ok(key) => {
                view.key = Some(key);
                cx.notify();
            }
            Err(refusal) => cx.log_refused("this device's key", &refusal),
        })
        .detach();
        cx.follow::<HostRoute>((), |_, route, cx| match route {
            Ok(route) => {
                cx.spawn(async move |view, cx| {
                    let _ = view.update(cx, |view, cx| view.opened(&route, cx));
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
    /// it, and only it; one to where a call is held ([`Spot::linked`]) goes into the call there or
    /// starts one. Any other route opens nothing, which is said where you stand.
    fn opened(&mut self, route: &str, cx: &mut Context<Self>) {
        match route.split('/').collect::<Vec<_>>().as_slice() {
            [""] => {}
            ["call", id] => self.arrive((*id).to_owned(), cx),
            ["call", id, "leave"] => self.leave_call(id, cx),
            to => match Spot::linked(to) {
                Some(spot) => self.arrive_at(spot, cx),
                None => self.tell(design::nothing_opened(route), About::Press, cx),
            },
        }
    }

    /// On the way into `call`, or into the one `reading` finds. That is drawn (`ui::entry`), so
    /// both ends of it are told here and nowhere else.
    fn sets_out(&mut self, call: Option<String>, reading: Task<()>, cx: &mut Context<Self>) {
        self.arriving = Some(Arrival {
            call,
            _reading: reading,
        });
        cx.notify();
    }

    fn comes_to_rest(&mut self, cx: &mut Context<Self>) {
        self.arriving = None;
        cx.notify();
    }

    /// At call `id` by its link: in the call already, nothing; asked in,
    /// answered; not asked, at its door, out of any other call or door and
    /// on the check; over or no such call, said, and joined to nothing. The call is
    /// read first, so an end link right behind ([`Huddle::leave_call`])
    /// finds the arrival on its way and calls it off, as a later link does.
    fn arrive(&mut self, id: String, cx: &mut Context<Self>) {
        if self.call.as_ref().is_some_and(|call| call.id == id) {
            self.comes_to_rest(cx);
            return;
        }
        let Some(me) = self.session.account else {
            return;
        };
        let asked = cx
            .host()
            .query(huddle_contract::ask::Call { id: id.clone() });
        let call = Some(id.clone());
        let reading = cx.land(asked, move |view, call, cx| {
            view.comes_to_rest(cx);
            let call = match call {
                Ok(call) => call,
                Err(refusal) => return view.call_failed(&design::sentence(&refusal), cx),
            };
            match call {
                None => view.no_call_behind(say!(there_is_no_such_call), cx),
                Some(call) if call.ended.is_some() => view.no_call_behind(say!(call_ended), cx),
                Some(call) => view.arrive_known(id, call, me, cx),
            }
        });
        self.sets_out(call, reading, cx);
    }

    fn arrive_known(
        &mut self,
        id: String,
        call: huddle_contract::Call,
        me: u64,
        cx: &mut Context<Self>,
    ) {
        let arriving = Some(id.clone());
        let host = cx.host();
        let asked = id.clone();
        let open = async move {
            let public = host.query(huddle_contract::ask::PublicRoom { id: asked.clone() });
            let held = host.query(huddle_contract::ask::HeldOn { call: asked });
            Ok::<_, Error>((public.await?, held.await?))
        };
        let reading = cx.land(open, move |view, open, cx| {
            view.comes_to_rest(cx);
            match open {
                Ok((Some(room), _)) => {
                    let held = Held::Public(room);
                    view.prepare_entry(Intent::Join { id, held }, cx)
                }
                Ok(_) if call.asked(me) => view.answer(Listed { id, call }, Room::InPlace, cx),
                Ok((None, Some(there))) if there.lets_in => {
                    let held = Held::At(Spot::of(there));
                    view.prepare_entry(Intent::Join { id, held }, cx)
                }
                Ok((None, _)) => {
                    if view.screen == Screen::Room {
                        view.leave(cx);
                    }
                    if view.door.as_ref().is_some_and(|door| door.id != id) {
                        view.leave_door(cx);
                    }
                    view.turns_to_a_check(cx);
                    view.list(cx);
                    view.door = Some(AtTheDoor {
                        caller: call.caller,
                        stage: DoorStage::Asking,
                        knocked: false,
                        _heard: follow_door(id.clone(), me, cx),
                        id,
                    });
                    cx.notify();
                }
                Err(error) => view.call_failed(&design::sentence(&error), cx),
            }
        });
        self.sets_out(arriving, reading, cx);
    }

    /// At `spot` by its link: the call live there arrived at as its own
    /// link would be; with none, the check, to start one there. A later
    /// link is the one the person meant, whichever is read first.
    fn arrive_at(&mut self, spot: Spot, cx: &mut Context<Self>) {
        if self.session.account.is_none() {
            return;
        }
        let asked = spot.read(cx.host());
        let reading = cx.land(asked, move |view, there, cx| {
            view.comes_to_rest(cx);
            match there {
                Ok(Some(OnThere { on: Some(on), .. })) => view.arrive(on.call, cx),
                Ok(Some(OnThere { spot, on: None })) => view.prepare_entry(Intent::At(spot), cx),
                Ok(None) => view.no_call_behind(say!(no_huddle_can_be_held), cx),
                Err(refusal) => view.call_failed(&design::sentence(&refusal), cx),
            }
        });
        self.sets_out(None, reading, cx);
    }

    /// A call to one person, held in your direct room with them: the room
    /// opened (opening it again does nothing), then the call live there
    /// arrived at, or one started there ringing them.
    fn start_direct(&mut self, account: u64, cx: &mut Context<Self>) {
        let Some(me) = self.session.account else {
            return;
        };
        let place = Place {
            channel: rooms_trait::direct::between(me, account),
            thread: None,
        };
        let host = cx.host();
        let asked = place.clone();
        let opened = async move {
            let opened = rooms_trait::act::OpenDirect { with: account };
            let opened = host.act(opened).await;
            let placed = host
                .query(huddle_contract::ask::InPlace { place: asked })
                .await;
            (opened, placed)
        };
        let reading = cx.spawn(async move |view, cx| {
            let (opened, placed) = opened.await;
            let _ = view.update(cx, |view, cx| {
                view.comes_to_rest(cx);
                if let Some(why) = refused(&opened) {
                    return view.call_failed(&why, cx);
                }
                match placed {
                    Ok(Some(placed)) => view.arrive(placed.call, cx),
                    Ok(None) => view.start_at(Spot::Room(place), vec![account], cx),
                    Err(refusal) => view.call_failed(&design::sentence(&refusal), cx),
                }
            });
        });
        self.sets_out(None, reading, cx);
    }

    /// The call's start post at `place`: its link, under the id
    /// `huddle-<call>`, so the room keeps one post and its thread for it. At anything else
    /// nothing is posted: its own screen shows the call.
    fn post_start(&mut self, id: &str, place: Place, cx: &mut Context<Self>) {
        let Some(link) = ducklink::mint(
            &self.session.chain_id,
            huddle_contract::PROGRAM,
            &["call", id],
        ) else {
            return;
        };
        let message_id = start_post(id);
        let host = cx.host();
        cx.spawn(async move |view, cx| {
            let Ok(keeper) = host.seat(rooms_trait::NAME).await else {
                return;
            };
            let room = rooms_trait::room(&keeper, &place.channel);
            let head = messaging_trait::ask::Heads {
                of: messaging_trait::Places::one(messaging_trait::Address::of(room.clone())),
                page: PageRequest::first(1),
            };
            let head = host.query(head).await.ok();
            let head = head.and_then(|heads| heads.items.first()?.read());
            if head.and_then(|head| head.sealed).unwrap_or(false) {
                return;
            }
            let post = messaging_trait::act::Post(messaging_trait::Post {
                at: messaging_trait::Address::in_thread(room, place.thread),
                message_id,
                said: messaging_trait::Said::typed(&link),
                author: None,
            });
            let posted = host.act(post).await;
            let _ = view.update(cx, |view, cx| {
                if let Some(why) = refused(&posted) {
                    view.call_failed(&why, cx);
                }
            });
        })
        .detach();
    }

    pub(crate) fn call_agent(&mut self, cx: &mut Context<Self>) {
        if self.lend.is_some() {
            return;
        }
        let Some(call) = &self.call else {
            return;
        };
        let Some(place) = call.spot.as_ref().and_then(Spot::room).cloned() else {
            return;
        };
        let Some(voice) = self.speech.program().map(str::to_owned) else {
            return;
        };
        let id = call.id.clone();
        let host = cx.host();
        let (asked, channel) = (start_post(&id), place.channel.clone());
        let thread = async move {
            if place.thread.is_some() {
                return Ok::<_, Error>(place.thread);
            }
            let began = messaging_trait::ask::Message {
                message_id: asked,
                reader: None,
            };
            let keeper = host.seat(rooms_trait::NAME).await?;
            let room = messaging_trait::Address::of(rooms_trait::room(&keeper, &place.channel));
            let began = host.query(began).await?.filter(|said| said.at == room);
            Ok(began.map(|said| said.seq))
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
            tracks: vec![voice_agents_trait::words_track(me)],
        };
        let call = lent.call.clone();
        let task = cx
            .follow::<VoiceLendRoom>(lend, move |view, item, cx| view.heard_lend(&call, item, cx));
        self.lend = Some(Lend {
            call: lent.call,
            stage: LendStage::Picking,
            speech: link,
            _lend: task,
        });
        cx.notify();
    }

    fn heard_lend(&mut self, call: &str, item: Result<VoiceLent, Error>, cx: &mut Context<Self>) {
        let Some(lend) = self.lend.as_mut().filter(|lend| lend.call == call) else {
            return;
        };
        match item {
            Ok(VoiceLent::Claimed) => {
                lend.stage = LendStage::Called;
                self.came_about(About::Agent);
            }
            Ok(VoiceLent::Ended { reason }) => self.voice_left(&reason, cx),
            Err(refusal) => self.voice_left(&design::sentence(&refusal), cx),
        }
        cx.notify();
    }

    pub(crate) fn voice_told(&mut self, told: &view::FrameAsked, cx: &mut Context<Self>) {
        if told.kind == voice_agents_trait::VOICE_LEFT {
            let why = String::from_utf8_lossy(&told.body).into_owned();
            self.voice_left(&why, cx);
        }
    }

    pub(crate) fn voice_left(&mut self, why: &str, cx: &mut Context<Self>) {
        let Some(lend) = self.lend.take() else {
            return;
        };
        let said = match lend.stage {
            LendStage::Picking => words::agent_failed(why),
            LendStage::Called => words::voice_ended(why),
        };
        self.say(said, About::Agent);
        cx.notify();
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

    /// A link's call is not there to be joined: `why` is said in the call you are in or on the way
    /// into, which goes on, else where calls are started and found.
    fn no_call_behind(&mut self, why: &str, cx: &mut Context<Self>) {
        if !self.on_a_call() {
            match self.screen {
                Screen::Room => self.leave(cx),
                Screen::Check | Screen::Entry => self.leave_room(cx),
            }
        }
        self.tell(why.to_owned(), About::Press, cx);
    }

    /// Ask to join: your knock at the door, waiting from now.
    pub(crate) fn ask_to_join(&mut self, cx: &mut Context<Self>) {
        let Some(door) = &mut self.door else { return };
        door.stage = DoorStage::Waiting;
        door.knocked = false;
        self.call_note = None;
        let id = door.id.clone();
        let knock = Op::Knock { call: id.clone() };
        submit::<huddle_contract::Contract>(knock, cx, move |view, knocked, cx| {
            let Some(said) = told(&knocked) else { return };
            let Some(door) = view.door.as_mut().filter(|door| door.id == id) else {
                return;
            };
            door.stage = DoorStage::Asking;
            view.tell(said, About::Press, cx);
        });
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

    fn door_moved(
        &mut self,
        id: String,
        me: u64,
        answered: Result<AtDoor, Error>,
        cx: &mut Context<Self>,
    ) {
        if self.door.as_ref().is_none_or(|door| door.id != id) {
            return;
        }
        let (call, standing) = match answered {
            Ok(answered) => answered,
            Err(refusal) => return self.call_failed(&design::sentence(&refusal), cx),
        };
        match call {
            None | Some(huddle_contract::Call { ended: Some(_), .. }) => {
                self.door = None;
                self.say(say!(call_ended).into(), About::Press);
            }
            Some(call) if call.asked(me) => {
                self.door = None;
                self.answer(Listed { id, call }, Room::InPlace, cx);
            }
            Some(_) => {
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
                    None if door.knocked => DoorStage::Asking,
                    Some(Standing::Admitted) | None => door.stage,
                };
                door.knocked = standing.is_some();
            }
        }
        cx.notify();
    }

    /// In a call, or on the way into one: starting it, arriving at it or at its door.
    pub(crate) fn on_a_call(&self) -> bool {
        self.has_call_or_start() || self.door.is_some() || self.arriving.is_some()
    }

    fn session_changed(&mut self, next: Session, cx: &mut Context<Self>) {
        let is_first = !std::mem::replace(&mut self.session_heard, true);
        if is_first {
            cx.notify();
        }
        if next == self.session {
            return;
        }
        let prev = std::mem::replace(&mut self.session, next);
        let principal_changed = self.session.account != prev.account
            || self.session.chain_id != prev.chain_id
            || self.session.signer != prev.signer;
        let elsewhere = !prev.connected || self.session.endpoint != prev.endpoint;
        if principal_changed {
            let owned_activity = self.on_a_call()
                || matches!(
                    self.entry.intent,
                    Some(Intent::NewPublic | Intent::Join { .. } | Intent::At(_))
                );
            self.starting = None;
            self.comes_to_rest(cx);
            self.entry.turns_back();
            self.entry.leaving.clear();
            if owned_activity {
                self.screen = Screen::Entry;
                cx.host().notify::<HostTitle>(say!(huddle).into());
                self.monitor = false;
                self.menu = None;
            }
            self.call = None;
            self.lend = None;
            self.door = None;
            self.ringing = Reread::default();
            self.invitable = None;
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
        cx.reread(
            self,
            |view| &mut view.ringing,
            move |_, reading| ringing(reading.host(), account),
            Self::read_calls,
        );
    }

    pub(crate) fn rings(&self) -> Vec<&Listed> {
        let Some(ringing) = self.ringing.ready() else {
            return Vec::new();
        };
        let here = self.call.as_ref().map(|call| call.id.as_str());
        (ringing.calls.iter())
            .filter(|listed| Some(listed.id.as_str()) != here)
            .filter(|listed| self.name_read(listed.call.caller).is_some())
            .collect()
    }

    /// What a ring says under who calls: what the call is held on, and with how many.
    pub(crate) fn rung_about(&self, ring: &Listed) -> String {
        let ringing = self.ringing.ready();
        let on = ringing.and_then(|ringing| ringing.on.get(&ring.id));
        words::rung_about(on.map(String::as_str), ring.call.people().count())
    }

    /// Who waits at the room's door, as the program lists them at the
    /// chain's time.
    fn knocked(
        &mut self,
        at_door: Result<Vec<huddle_contract::Knocker>, Error>,
        cx: &mut Context<Self>,
    ) {
        let waiting: Vec<u64> = match at_door {
            Ok(knockers) => knockers.into_iter().map(|one| one.account).collect(),
            Err(refusal) => return cx.log_refused("the door", &refusal),
        };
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

    fn who_joined(
        &mut self,
        read: Result<Option<huddle_contract::Call>, Error>,
        cx: &mut Context<Self>,
    ) {
        let joined = match read {
            Ok(call) => call.map(|call| call.joined).unwrap_or_default(),
            Err(refusal) => return cx.log_refused("who is in the call", &refusal),
        };
        let others = self.others_of(joined);
        if let Some(call) = &mut self.call {
            call.others_joined = Some(others);
            self.titles_the_room(cx);
            cx.notify();
        }
    }

    fn who_is_rung(&mut self, read: Result<Vec<u64>, Error>, cx: &mut Context<Self>) {
        let rung = match read {
            Ok(rung) => rung,
            Err(refusal) => return cx.log_refused("whom the call rings", &refusal),
        };
        if let Some(call) = &mut self.call {
            call.rung = rung;
            cx.notify();
        }
    }

    /// Whom the call rings, once every name of theirs is read.
    fn rings_said(&self) -> Option<String> {
        let rung = self.call.as_ref()?.rung.iter();
        let names: Option<Vec<String>> = rung.map(|who| self.name_read(*who)).collect();
        words::rung(&names?)
    }

    /// Whom the call rings, while someone else is in it; with no one there it is said in place of how
    /// others get here ([`said_alone`](Self::said_alone)).
    pub(crate) fn rings_said_beside_others(&self) -> Option<String> {
        self.rings_said().filter(|_| self.people_here() > 1)
    }

    pub(crate) fn others_of(&self, mut joined: Vec<u64>) -> Vec<u64> {
        joined.retain(|who| Some(*who) != self.session.account);
        joined
    }

    pub(crate) fn titles_the_room(&self, cx: &mut Context<Self>) {
        let title = words::in_the_room(self.goes_by().as_deref(), self.people_here());
        cx.host().notify::<HostTitle>(title);
    }

    /// Let `account`, knocking, in: asked in, their view joins at once.
    pub(crate) fn admit(&mut self, account: u64, cx: &mut Context<Self>) {
        let answer = |call, account| Op::Admit { call, account };
        self.answer_knock(account, answer, words::was_let_in, told, cx);
    }

    /// Turn `account`'s knock away.
    pub(crate) fn turn_away(&mut self, account: u64, cx: &mut Context<Self>) {
        let answer = |call, account| Op::TurnAway { call, account };
        self.answer_knock(
            account,
            answer,
            words::was_turned_away,
            told_unless_gone,
            cx,
        );
    }

    fn answer_knock(
        &mut self,
        account: u64,
        answer: fn(String, u64) -> Op,
        done: fn(&str) -> String,
        why_not: fn(&Ended) -> Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = &mut self.call else { return };
        call.answering.insert(account);
        let id = call.id.clone();
        let op = answer(id.clone(), account);
        submit::<huddle_contract::Contract>(op, cx, move |view, sent, cx| {
            let name = view.name(account);
            let Some(call) = view.call.as_mut().filter(|call| call.id == id) else {
                return;
            };
            let Some(said) = why_not(&sent) else {
                view.telling.results.say(done(&name));
                return cx.notify();
            };
            call.answering.remove(&account);
            let about = match stands(&sent) {
                true => About::Press,
                false => About::Knock(account),
            };
            view.tell(said, about, cx);
        });
        cx.notify();
    }

    /// The call's link (`duck://<chain>/huddle/call/<id>`) onto the
    /// clipboard; a mark over Copy link says how that went for a moment.
    pub(crate) fn copy_link(&mut self, cx: &mut Context<Self>) {
        self.acted();
        let Some(link) = self.call_link() else { return };
        design::copies(link, COPY_LINK, |view: &mut Self| &mut view.answers, cx);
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

    /// What identity calls `account`, or its number until it answers.
    pub(crate) fn name(&self, account: u64) -> String {
        (self.accounts.faces().name(account))
            .map_or_else(|| words::account(account), ToString::to_string)
    }

    pub(crate) fn name_read(&self, account: u64) -> Option<String> {
        let read = self.accounts.names().read(account);
        let still_comes = matches!(read, view::accounts::Read::Coming);
        let never_comes = self.accounts.refused().is_some();
        (!still_comes | never_comes).then(|| self.name(account))
    }

    /// `line`, which says `account`'s name, unseen until that name is read or cannot be: nobody is shown
    /// as a number first.
    pub(crate) fn once_named<E: Styled>(&self, line: E, account: u64) -> E {
        match self.name_read(account) {
            Some(_) => line,
            None => line.opacity(0.),
        }
    }

    pub(crate) fn read_invitable(&mut self, cx: &mut Context<Self>) {
        let read = |reading: &Reading, after| {
            let people = reading.host().query(identity_role::ask::Find {
                which: identity_role::Which::Of(Sort::Person),
                page: PageRequest::resume(after, store::LISTED),
            });
            async move {
                let people = people.await?.accounts;
                let known = people.items.iter().filter_map(|known| known.read());
                Ok::<_, Error>((known.collect(), people.next))
            }
        };
        self.invitable = Some(Paged::new(read, |view| view.invitable.as_mut(), cx));
    }

    /// Rings `account`: into the call under way, or a new call with you in
    /// it (its id minted by the host) when the room has none.
    pub(crate) fn invite(&mut self, account: u64, cx: &mut Context<Self>) {
        self.acted();
        self.call_note = None;
        if let Some(said) = words::rung(&[self.name(account)]) {
            self.telling.results.say(said);
        }
        if let Some(call) = &self.call {
            let id = call.id.clone();
            let op = Op::Invite {
                call: id.clone(),
                accounts: vec![account],
            };
            submit::<huddle_contract::Contract>(op, cx, move |view, sent, cx| {
                let Some(why) = refused(&sent) else { return };
                if view.call.as_ref().is_some_and(|call| call.id == id) {
                    view.failed(&why, About::Person(account), cx);
                }
            });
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

    pub(crate) fn start_at(&mut self, spot: Spot, invited: Vec<u64>, cx: &mut Context<Self>) {
        self.start_with(Start::At(spot, invited), cx);
    }

    fn start_with(&mut self, start: Start, cx: &mut Context<Self>) {
        self.comes_to_rest(cx);
        let spot = match &start {
            Start::At(spot, _) => Some(spot.clone()),
            Start::Ringing(_) | Start::Public => None,
        };
        let request = StartRequest {
            session: self.session.clone(),
            token: std::rc::Rc::new(()),
            spot,
        };
        self.starting = Some(request.clone());
        let (call, window) = (cx.host().fresh_id("call"), self.window_name(cx));
        let named = async move {
            Ok(Named {
                call: call.await?,
                window: window.await?,
            })
        };
        cx.land(named, move |view, named, cx| {
            view.start_minted(request, start, named, cx);
        })
        .detach();
    }

    fn window_name(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Future<Output = Result<String, Error>> + 'static + use<> {
        let (host, named) = (cx.host(), self.window.clone());
        async move {
            match named {
                Some(window) => Ok(window),
                None => host.fresh_id("window").await,
            }
        }
    }

    pub(crate) fn start_minted(
        &mut self,
        request: StartRequest,
        start: Start,
        named: Result<Named, Error>,
        cx: &mut Context<Self>,
    ) {
        if !request.current(self) {
            return;
        }
        let Named { call: id, window } = match named {
            Ok(named) => named,
            Err(refusal) => {
                self.discard_start(cx);
                return self.call_failed(&design::sentence(&refusal), cx);
            }
        };
        self.leaves_as_the_view_goes(&id, window, cx);
        let op = match start {
            Start::Public => Op::StartPublic {
                call: id.clone(),
                title: None,
            },
            Start::Ringing(invited) => Op::Start {
                call: id.clone(),
                invited,
            },
            Start::At(spot, invited) => spot.start(id.clone(), invited),
        };
        let host = cx.host().unfelt();
        submit_on::<huddle_contract::Contract>(host, op, cx, move |view, started, cx| {
            view.start_finished(request, id, started, cx);
        });
    }

    fn discard_start(&mut self, cx: &mut Context<Self>) {
        let named = self.call_spot().and_then(Spot::title).is_some();
        self.starting = None;
        if named {
            self.titles_the_room(cx);
        }
    }

    pub(crate) fn start_finished(
        &mut self,
        request: StartRequest,
        id: String,
        started: Ended,
        cx: &mut Context<Self>,
    ) {
        let current = request.current(self);
        match refused(&started) {
            None if current => {
                self.starting = None;
                let known = Known::started_at(request.spot.clone());
                self.enter_call(id.clone(), known, cx);
                self.join_row(cx);
                if let Some(place) = request.spot.as_ref().and_then(Spot::room) {
                    self.post_start(&id, place.clone(), cx);
                }
            }
            None if request.same_principal(&self.session) => self.out_of(id, cx),
            Some(why) if current => {
                self.discard_start(cx);
                let taken = matches!(
                    &started,
                    Ended::Refused(refusal) if refusal.code == ::program::code::ALREADY_EXISTS
                );
                if let Some(spot) = request.spot.filter(|_| taken) {
                    return self.arrive_at(spot, cx);
                }
                if started.did_not_go() {
                    cx.host().failed();
                }
                self.call_failed(&why, cx)
            }
            _ => {}
        }
    }

    pub(crate) fn answer(&mut self, listed: Listed, room: Room, cx: &mut Context<Self>) {
        let Listed { id, call } = listed;
        if self.call.as_ref().is_some_and(|call| call.id == id) {
            return;
        }
        if self.screen == Screen::Entry {
            self.list(cx);
        }
        self.entry.turns_back();
        self.hang_up(cx);
        // at another call's door, your knock there is withdrawn; let in at
        // this one's, it has done its work
        if self.door.as_ref().is_some_and(|door| door.id != id) {
            self.leave_door(cx);
        }
        self.door = None;
        self.call_note = None;
        if std::mem::take(&mut self.muted) {
            self.starts_anew(Device::Microphone);
        }
        self.enter_call(id, Known::of(call), cx);
        self.join_row(cx);
        match (self.screen, room) {
            (Screen::Room, _) => {}
            (Screen::Entry | Screen::Check, Room::InPlace) => self.enter_room(cx),
            (Screen::Entry | Screen::Check, Room::Floated) => self.join(cx),
        }
    }

    /// Says no to call `id`: its ring stops here at once, and for the
    /// program on the next block.
    pub(crate) fn decline(&mut self, id: String, cx: &mut Context<Self>) {
        if let Some(ringing) = self.ringing.ready_mut() {
            ringing.calls.retain(|listed| listed.id != id);
        }
        self.telling.results.say(say!(declined));
        self.send(Op::Decline { call: id }, cx);
        cx.notify();
    }

    fn leave_call(&mut self, id: &str, cx: &mut Context<Self>) {
        let on_the_way = self.arriving.as_ref();
        if on_the_way.is_some_and(|arrival| arrival.call.as_deref() == Some(id)) {
            self.comes_to_rest(cx);
        }
        let pending_join = matches!(
            self.entry.intent.as_ref(),
            Some(Intent::Join { id: pending, .. }) if pending == id
        );
        let joined = self.call.as_ref().is_some_and(|call| call.id == id);
        let leaving = pending_join || joined;
        if leaving {
            self.leave(cx);
        }
    }

    /// The host's to send once the view is gone: nothing of it runs as its pane closes.
    fn leaves_as_the_view_goes(&mut self, id: &str, window: String, cx: &mut Context<Self>) {
        let leave = Op::LeaveFrom {
            call: id.into(),
            window: window.clone(),
        };
        self.window = Some(window);
        cx.host()
            .farewell::<huddle_contract::Contract>(Some(&leave));
    }

    /// Out of the call: the pieces leave the frame with it, and the
    /// program hears `Leave`.
    pub(crate) fn hang_up(&mut self, cx: &mut Context<Self>) {
        self.starting = None;
        self.lend = None;
        self.comes_to_rest(cx);
        self.sharing = false;
        self.sharing_trouble = None;
        if let Some(call) = self.call.take() {
            self.out_of(call.id, cx);
        }
    }

    /// Leaves call `id` for the program. The farewell stands until that landed, and is another
    /// call's by then if you went into one. A Leave the program refuses is of a call you are not in.
    fn out_of(&mut self, id: String, cx: &mut Context<Self>) {
        self.entry.leaving.insert(id.clone());
        self.follow_entry(cx);
        let leave = Op::Leave { call: id.clone() };
        let host = cx.host().unfelt();
        submit_on::<huddle_contract::Contract>(host, leave, cx, move |view, left, cx| {
            let unsaid = match &left {
                Ended::Applied(_) | Ended::Refused(_) => None,
                left => refused(left),
            };
            view.entry.left(&id, unsaid.is_none());
            view.follow_entry(cx);
            cx.notify();
            if let Some(why) = unsaid {
                if left.did_not_go() {
                    cx.host().failed();
                }
                return view.call_failed(&why, cx);
            }
            let in_none = view.call.is_none() && view.starting.is_none();
            if in_none {
                cx.host().farewell::<huddle_contract::Contract>(None);
            }
        });
    }

    /// Into call `id`: its tracks followed, its door read; the pieces
    /// publish from the next frame.
    pub(crate) fn enter_call(&mut self, id: String, known: Known, cx: &mut Context<Self>) {
        if known.spot.is_none() {
            self.read_spot(id.clone(), cx);
        }
        let tracks = follow_tracks(id.clone(), cx);
        let door = cx.watch(
            huddle_contract::ask::AtDoor { call: id.clone() },
            Self::knocked,
        );
        let roster = cx.watch(
            huddle_contract::ask::Call { id: id.clone() },
            Self::who_joined,
        );
        let rung = cx.watch(
            huddle_contract::ask::StillRung { call: id.clone() },
            Self::who_is_rung,
        );
        let mut call = Call::new(id, tracks, [door, roster, rung]);
        call.spot = known.spot;
        call.held = known.held;
        call.others_joined = known.joined.map(|joined| self.others_of(joined));
        self.call = Some(call);
        self.sharing = false;
        self.sharing_trouble = None;
        self.answers.rest();
        self.titles_the_room(cx);
        cx.notify();
    }

    fn read_spot(&mut self, id: String, cx: &mut Context<Self>) {
        let held = cx
            .host()
            .query(huddle_contract::ask::HeldOn { call: id.clone() });
        cx.land(held, move |view, held, cx| {
            let Some(call) = view.call.as_mut().filter(|call| call.id == id) else {
                return;
            };
            if let Ok(there) = held {
                call.spot = there.map(Spot::of);
                view.titles_the_room(cx);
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
        let window = self.window_name(cx);
        let from = async move { Ok((status.await?, window.await?)) };
        cx.land(from, move |view, from, cx| {
            let still = view.call.as_ref().is_some_and(|call| call.id == id);
            if still {
                view.join_from(id, from, cx);
            }
        })
        .detach();
    }

    fn join_from(
        &mut self,
        id: String,
        from: Result<(NodeStatus, String), Error>,
        cx: &mut Context<Self>,
    ) {
        let named = (from.map_err(|refusal| design::sentence(&refusal)))
            .and_then(|(status, window)| Ok((node_key(status)?, window)));
        let (node, window) = match named {
            Ok(named) => named,
            Err(why) => return self.join_failed(&id, &why, cx),
        };
        self.leaves_as_the_view_goes(&id, window.clone(), cx);
        let call = id.clone();
        let join = Op::JoinFrom { call, node, window };
        submit::<huddle_contract::Contract>(join, cx, move |view, joined, cx| {
            if let Ended::Refused(refusal) = &joined {
                return view.kept_out(&id, refusal, cx);
            }
            if let Some(why) = refused(&joined) {
                view.join_failed(&id, &why, cx);
            }
        });
    }

    fn kept_out(&mut self, id: &str, refusal: &Error, cx: &mut Context<Self>) {
        let in_its_room = self.call.as_ref().is_some_and(|call| call.id == id);
        if !in_its_room {
            return;
        }
        self.leave(cx);
        let said = match refusal.code == ::program::code::WRONG_STATE {
            true => say!(call_ended).to_owned(),
            false => words::stands(&refusal.message),
        };
        self.tell(said, About::Press, cx);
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
                    let is_here = call.people.contains_key(&who);
                    let comes_back = call.lost.remove(&who);
                    call.people.entry(who).or_default();
                    if !(is_here | comes_back) {
                        call.moves(who, Move::Came);
                    }
                }
                false => {
                    if call.people.remove(&who).is_some() {
                        call.moves(who, Move::Left);
                    }
                }
            }
            call.hand_on();
            if announce.up {
                self.came_about(About::Person(who));
            }
            self.titles_the_room(cx);
        } else if announce.name == huddle_contract::camera_track(who) {
            match announce.up {
                true => {
                    call.cameras.entry(who).or_default();
                }
                false => {
                    call.cameras.remove(&who);
                }
            }
        } else if announce.name == huddle_contract::screen_track(who) {
            match announce.up {
                true => {
                    if let Entry::Vacant(shared) = call.screens.entry(who) {
                        shared.insert(Watched::default());
                        call.moves(who, Move::Shares);
                    }
                }
                false => {
                    if call.screens.remove(&who).is_some() {
                        call.moves(who, Move::SharesNoMore);
                    }
                    call.pointing.screen_gone(who);
                }
            }
        } else if announce.name == huddle_contract::sound_track(who) {
            match announce.up {
                true => {
                    call.sounds.entry(who).or_default();
                }
                false => {
                    call.sounds.remove(&who);
                }
            }
        } else if announce.name == huddle_contract::voice_track(who) {
            let since = self.ticks;
            let heard = MediaState::default();
            match announce.up {
                true => {
                    call.voices.insert(who, AgentVoice { since, heard });
                    call.moves(who, Move::AgentCame);
                }
                false => {
                    if call.voices.remove(&who).is_some() {
                        call.moves(who, Move::AgentLeft);
                    }
                }
            }
        } else if announce.name == huddle_contract::point_track(who) {
            let id = call.id.clone();
            match announce.up {
                true => self.follow_pointer(id, who, cx),
                false => self.drop_pointer(who),
            }
        } else if announce.name == voice_agents_trait::words_track(who) {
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

    pub(crate) fn heard_own_track(&mut self, track: &TrackState, cx: &mut Context<Self>) {
        match track {
            TrackState::Waiting => self.join_row(cx),
            TrackState::Up { .. } => {
                if let Some(call) = &mut self.call {
                    call.row_asked = false;
                }
                self.came_about(About::Joining);
            }
            TrackState::None | TrackState::Ended { .. } => return,
        }
        if let Some(call) = self.call.as_mut().filter(|call| call.tracks.is_none()) {
            call.tracks = Some(follow_tracks(call.id.clone(), cx));
        }
    }

    pub(crate) fn heard_own_voice(&mut self, track: &TrackState, cx: &mut Context<Self>) {
        if let (TrackState::Up { .. }, Some(call)) = (track, &mut self.call) {
            call.through = true;
        }
        self.heard_own_track(track, cx);
    }

    /// A piece of `who`'s told its state: a voice's speaking hands the main
    /// tile on as the one holding it stops.
    pub(crate) fn heard_piece(
        &mut self,
        who: u64,
        piece: Piece,
        state: &MediaState,
        cx: &mut Context<Self>,
    ) {
        let Some(call) = &mut self.call else { return };
        let Some(held) = call.piece(who, piece) else {
            return;
        };
        let was_speaking = std::mem::replace(held, state.clone()).speaking;
        if piece == Piece::Voice && !was_speaking && state.speaking {
            call.last_spoke = Some(who);
        }
        call.hand_on();
        cx.notify();
    }

    pub(crate) fn away(&self) -> bool {
        let through = |call: &Call| call.through && self.out(call);
        self.call.as_ref().is_some_and(through)
    }

    fn out(&self, call: &Call) -> bool {
        call.tracks.is_none() || down(&self.mic_state)
    }

    fn awaits(&self) -> Option<&'static str> {
        let call = self.call.as_ref()?;
        if self.away() {
            return Some(say!(reconnecting));
        }
        if matches!(self.mic_state.track, TrackState::Ended { .. }) {
            return Some(say!(call_cant_be_reached_through));
        }
        let camera = self.camera_placed() && down(&self.camera_state);
        (self.out(call) || camera || call.connecting()).then_some(say!(connecting))
    }

    /// Whether the room's line waits on a track, and so spins.
    pub(crate) fn waits(&self) -> bool {
        !self.noting() && self.awaits().is_some()
    }

    pub(crate) fn noting(&self) -> bool {
        let out = self.call.as_ref().is_some_and(|call| self.out(call));
        (self.call_note.as_ref()).is_some_and(|note| !out || note.about == About::Joining)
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
        1 + self.call.as_ref().map_or(0, |call| call.order().len())
    }

    pub(crate) fn call_spot(&self) -> Option<&Spot> {
        match &self.call {
            Some(call) => call.spot.as_ref(),
            None => self.starting.as_ref()?.spot.as_ref(),
        }
    }

    pub(crate) fn has_call_or_start(&self) -> bool {
        self.call.is_some() || self.starting.is_some()
    }

    pub(crate) fn is_starting_a_call(&self) -> bool {
        self.call.is_none() && self.starting.is_some()
    }

    pub(crate) fn hears_the_call(&self) -> bool {
        let hears = |call: &Call| call.through && !self.out(call);
        self.call.as_ref().is_some_and(hears)
    }

    pub(crate) fn is_not_connected(&self, who: u64) -> bool {
        let is_heard = |call: &Call| call.people.contains_key(&who);
        self.hears_the_call() & !self.call.as_ref().is_some_and(is_heard)
    }

    pub(crate) fn said_alone(&self) -> Option<String> {
        let is_known = match &self.call {
            Some(call) => call.others_joined.is_some(),
            None => !self.is_starting_a_call(),
        };
        let how_others_get_here = || words::solo(self.call.is_some()).to_owned();
        is_known.then(|| self.rings_said().unwrap_or_else(how_others_get_here))
    }

    fn list_ended(&mut self, refusal: &Error, cx: &mut Context<Self>) {
        if refusal.code == "not_granted" {
            let left = self.call.take();
            cx.host().farewell::<huddle_contract::Contract>(None);
            self.leave(cx);
            if let Some(left) = left {
                self.say_why_you_are_out(left.id, cx);
            }
            return;
        }
        cx.log_refused("the room's track list", refusal);
        if let Some(call) = &mut self.call {
            call.forget_the_list();
        }
        self.titles_the_room(cx);
        cx.notify();
    }

    fn say_why_you_are_out(&mut self, id: String, cx: &mut Context<Self>) {
        let asked = cx.host().query(huddle_contract::ask::Call { id });
        cx.land(asked, |view, call, cx| {
            if view.on_a_call() {
                return;
            }
            let ended = match call {
                Ok(call) => call.is_none_or(|call| call.over()),
                Err(_) => false,
            };
            let said = match ended {
                true => say!(call_ended),
                false => say!(you_are_no_longer_in),
            };
            view.tell(said.into(), About::Press, cx);
        })
        .detach();
    }

    /// An op of the call refused: said.
    fn call_failed(&mut self, why: &str, cx: &mut Context<Self>) {
        self.failed(why, About::Press, cx);
    }

    fn failed(&mut self, why: &str, about: About, cx: &mut Context<Self>) {
        self.tell(words::call_trouble(why), about, cx);
    }

    fn tell(&mut self, said: String, about: About, cx: &mut Context<Self>) {
        self.say(said, about);
        cx.notify();
    }

    fn say(&mut self, words: String, about: About) {
        self.call_note = Some(Note { words, about });
    }

    pub(crate) fn note(&self) -> Option<String> {
        self.call_note.as_ref().map(|note| note.words.clone())
    }

    /// The note's words, where it goes once they were read: why you are not in the call yet stays
    /// until you are.
    pub(crate) fn note_to_read(&self) -> Option<String> {
        let note = self.call_note.as_ref();
        note.filter(|note| note.about != About::Joining)
            .map(|note| note.words.clone())
    }

    fn came_about(&mut self, what: About) {
        self.call_note.take_if(|note| note.about == what);
    }

    /// Sends `op`; a refusal is said until the next press.
    fn send(&mut self, op: Op, cx: &mut Context<Self>) {
        submit::<huddle_contract::Contract>(op, cx, |view, sent, cx| {
            if let Some(said) = told(&sent) {
                view.tell(said, About::Press, cx);
            }
        });
    }
}

fn follow_tracks(id: String, cx: &mut Context<Huddle>) -> Task<()> {
    cx.follow::<LiveTracks>(id, |view, item, cx| match item {
        Ok(Watching::Waiting) => view.join_row(cx),
        Ok(Watching::Announce(announce)) => view.announced(announce, cx),
        Err(refusal) => view.list_ended(&refusal, cx),
    })
}

fn down(piece: &MediaState) -> bool {
    matches!(piece.track, TrackState::Waiting | TrackState::Ended { .. })
}

type AtDoor = (Option<huddle_contract::Call>, Option<Standing>);

pub(crate) async fn calls_of(host: Host, account: u64, which: Which) -> Result<Vec<Listed>, Error> {
    host.query_all(|page| huddle_contract::ask::CallsOf {
        account,
        which,
        page,
    })
    .await
}

async fn ringing(host: Host, account: u64) -> Result<Rings, Error> {
    let calls = calls_of(host.clone(), account, Which::Ringing).await?;
    let mut on = BTreeMap::new();
    for ring in &calls {
        let held = huddle_contract::ask::HeldOn {
            call: ring.id.clone(),
        };
        let spot = host.query(held).await?.map(Spot::of);
        let named = spot.as_ref().and_then(Spot::title).map(str::to_owned);
        on.extend(named.map(|named| (ring.id.clone(), named)));
    }
    Ok(Rings { calls, on })
}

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
                    host.query(huddle_contract::ask::KnockOf {
                        call: id,
                        account: me,
                    })
                    .await?,
                ))
            }
        },
        move |_, answered: Result<AtDoor, Error>, cx| {
            let id = id.clone();
            cx.spawn(async move |view, cx| {
                let _ = view.update(cx, |view, cx| view.door_moved(id, me, answered, cx));
            })
            .detach();
        },
    )
}

fn start_post(call: &str) -> String {
    format!("huddle-{call}")
}

/// The key of the node this app is connected to, or why it does not read.
fn node_key(status: NodeStatus) -> Result<[u8; 32], String> {
    <[u8; 32]>::try_from(status.identity).map_err(|_| say!(no_answer_came_back).into())
}

/// Sends `op` at once, so ops and the farewell leave in the order they were asked, and lands how it
/// ended once nothing can change it. Detached: what was sent is not taken back by leaving.
fn submit<P: Interface>(
    op: P::Op,
    cx: &mut Context<Huddle>,
    landed: impl FnOnce(&mut Huddle, Ended, &mut Context<Huddle>) + 'static,
) {
    submit_on::<P>(cx.host(), op, cx, landed)
}

fn submit_on<P: Interface>(
    host: Host,
    op: P::Op,
    cx: &mut Context<Huddle>,
    landed: impl FnOnce(&mut Huddle, Ended, &mut Context<Huddle>) + 'static,
) {
    let sent = host.ask::<Submit<P>>(op);
    cx.spawn(async move |view, cx| {
        let ended = host.ended(P::NAME, sent.await).await;
        let _ = view.update(cx, |view, cx| landed(view, ended, cx));
    })
    .detach();
}

/// Why an op did not go through, or `None` when it did.
fn refused(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Applied(_) => None,
        Ended::Refused(refusal) | Ended::Unsent(refusal) => Some(design::sentence(refusal)),
        Ended::Lost => Some(say!(network_didnt_take_it_in).into()),
        Ended::Unknown => Some(say!(no_answer_came_back).into()),
    }
}

fn told(ended: &Ended) -> Option<String> {
    let why = refused(ended)?;
    Some(match stands(ended) {
        true => words::stands(&why),
        false => words::call_trouble(&why),
    })
}

fn told_unless_gone(ended: &Ended) -> Option<String> {
    let is_gone = match ended {
        Ended::Refused(refusal) => refusal.code == ::program::code::NOT_FOUND,
        Ended::Applied(_) | Ended::Unsent(_) | Ended::Lost | Ended::Unknown => false,
    };
    told(ended).filter(|_| !is_gone)
}

fn stands(ended: &Ended) -> bool {
    let Ended::Refused(refusal) = ended else {
        return false;
    };
    let how_it_stands = [::program::code::WRONG_STATE, ::program::code::NOT_FOUND];
    how_it_stands.contains(&refusal.code.as_str())
}
