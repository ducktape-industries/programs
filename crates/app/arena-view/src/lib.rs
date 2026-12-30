//! One court subscription per participant, or a practice the view runs whole
//! from its own inputs and frames. A visitor only watches the public room
//! status; opening the view never changes presence.

#[macro_use(say)]
extern crate view as _;

mod controls;
mod paint;
mod screen;
#[cfg(test)]
mod tests;

use arena_contract::game::{Control, Round, Victory};
use arena_contract::practice::{self, Practice};
use arena_contract::{CADENCE, COURT, Contract as Arena, Court, Lobby, RELAYS, ROOM, RUSH};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use view::accounts::{Accounts, Names, Principal};
use view::design::{Said, Told};
use view::methods::{KeyState, WatchKey};
use view::nobody::Nobody;
use view::prelude::*;
use view::{AnimationFrame, AnimationFrameRequest};

#[derive(Default, Serialize, Deserialize)]
pub struct Pulse {
    #[serde(skip)]
    ui: Ui,
}

#[derive(Default)]
struct Ui {
    seat: Option<Session>,
    key: Option<KeyState>,
    whose: view::Whose,
    accounts: Accounts,
    lobby: Reread<Lobby>,
    opening: Option<Task<()>>,
    stage: Stage,
    warning: Option<String>,
    scores: Told,
    outcomes: Told,
    keys: controls::Keys,
    field: paint::Field,
    frame: Option<AnimationFrameRequest>,
    visits: view::Visits,
}

#[derive(Default)]
enum Stage {
    #[default]
    Lobby,
    Public {
        _watch: Task<()>,
        play: Option<Box<Play>>,
    },
    Practice(Box<Solo>),
}

fn pilot_name(id: u64, me: u64, names: &Names) -> String {
    if id == me {
        return say!(you).into();
    }
    if me == practice::PLAYER {
        match id {
            1 => return say!(runner).into(),
            2 => return say!(hunter).into(),
            3 => return say!(guard).into(),
            _ => {}
        }
    }
    names.member(&Principal::Account(id))
}

impl Stage {
    fn court(&self) -> Option<(&Round, u64)> {
        match self {
            Stage::Lobby => None,
            Stage::Public { play, .. } => play.as_ref().map(|play| (&play.picture, play.me)),
            Stage::Practice(solo) => Some((&solo.practice.round, practice::PLAYER)),
        }
    }

    fn result(&self) -> Option<Victory> {
        match self {
            Self::Practice(solo) => solo.practice.round.rush.champion,
            _ => None,
        }
    }

    fn standing(&self) -> Option<(&Round, u64)> {
        match self {
            Stage::Lobby => None,
            Stage::Public { play, .. } => {
                let play = play.as_ref()?;
                Some((&play.received, play.me))
            }
            Stage::Practice(_) => self.court(),
        }
    }

    fn play(&mut self) -> Option<&mut Play> {
        match self {
            Stage::Public { play, .. } => play.as_deref_mut(),
            _ => None,
        }
    }
}

struct Solo {
    start: Option<u64>,
    practice: Practice,
}

impl Solo {
    fn sample(&mut self, at: u64) {
        let start = *self.start.get_or_insert(at);
        let ticks = at.saturating_sub(start) / CADENCE.tick_micros;
        self.practice.advance(ticks);
    }
}

struct Play {
    me: u64,
    tick: u64,
    at: u64,
    picture: Round,
    received: Round,
    controls: BTreeMap<u64, Pending>,
    echoed: BTreeMap<Vec<u8>, u64>,
    next: u64,
}

struct Pending {
    control: Control,
    receipt: Option<Queued>,
    _sending: Task<()>,
}

fn apply(round: &mut Round, key: &[u8], value: Option<&[u8]>) -> Option<()> {
    match key {
        COURT => round.game = abi::decode(value?).ok()?,
        RUSH => round.rush = abi::decode(value?).ok()?,
        RELAYS => round.relays = abi::decode(value?).ok()?,
        _ => {}
    }
    Some(())
}

impl Play {
    fn new(me: u64, tick: u64, at: u64, game: Round) -> Self {
        Self {
            me,
            tick,
            at,
            picture: game.clone(),
            received: game,
            controls: BTreeMap::new(),
            echoed: BTreeMap::new(),
            next: 0,
        }
    }

    fn correct(&mut self) {
        self.controls.retain(|_, input| {
            let Some(receipt) = &input.receipt else {
                return true;
            };
            self.echoed
                .get(&receipt.key)
                .is_none_or(|seq| *seq < receipt.seq)
        });
        self.picture.clone_from(&self.received);
        for pending in self.controls.values() {
            self.picture.predict(self.me, pending.control);
        }
    }

    fn sample(&mut self, at: u64) {
        let ticks = at.saturating_sub(self.at) / CADENCE.tick_micros;
        self.picture.project(self.tick.saturating_add(ticks));
    }
}

impl View for Pulse {
    const NAME: &'static str = crate::sentences::pulse_arena.english();
    const GROUP: &'static str = crate::sentences::more.english();
    const DESCRIPTION: &'static str = crate::sentences::what_it_is.english();
    const PACK: Option<&'static view::sentence::Pack> = Some(&crate::sentences::PACK);
    const ICON: &'static str = "icons/crosshair.svg";
    const TINT: Tint = Tint::Lime;
    const SHORTCUTS: &'static [view::Shortcut] = controls::SHORTCUTS;
    const CAPABILITIES: &'static [Capability] = &[
        Capability::Chain,
        Capability::Host,
        Capability::Program,
        Capability::Op,
        Capability::Session,
    ];

    fn attach(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        cx.follow::<HostSession>((), |v, answer, cx| match answer {
            Ok(seat) => v.seated(seat, cx),
            Err(e) => v.fail(e.to_string(), cx),
        })
        .detach();
        cx.follow::<WatchKey>((), |v, key, cx| match key {
            Ok(key) => {
                v.ui.key = Some(key);
                cx.notify();
            }
            Err(refused) => cx.log_refused("this device's key", &refused),
        })
        .detach();
        cx.follow::<HostVisible>((), |v, visible, cx| {
            if !matches!(visible, Ok(true)) {
                v.leave(cx);
            }
        })
        .detach();
        self.ui.accounts = Accounts::follow(cx, |v| &mut v.ui.accounts);
        cx.observe_self(Self::animate).detach();
        self.ui.visits = view::Visits::follow(
            cx,
            self.where_it_stands(),
            |v| &mut v.ui.visits,
            |v, _, cx| v.returned(cx),
        );
    }
}

impl Pulse {
    fn seated(&mut self, seat: Session, cx: &mut Context<Self>) {
        let is_same = self.ui.seat.as_ref().is_some_and(|held| {
            (seat.connected, seat.account, &seat.chain_id, &seat.signer)
                == (held.connected, held.account, &held.chain_id, &held.signer)
        });
        let is_connected = seat.connected;
        if self.ui.whose.changes(&seat) {
            self.ui.accounts = Accounts::follow(cx, |v| &mut v.ui.accounts);
            self.ui.opening = None;
            self.ui.warning = None;
        }
        self.ui.seat = Some(seat);
        if is_same {
            return;
        }
        self.close_public(cx);
        self.ui.lobby = Reread::default();
        if is_connected {
            self.read_lobby(cx);
        }
    }

    fn read_lobby(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |v| &mut v.ui.lobby,
            |_, reading| reading.host().query(arena_contract::ask::Lobby),
            Self::read_lobby,
            Self::lobby_landed,
        );
    }

    fn lobby_refused(&self) -> Option<&Error> {
        let lobby = &self.ui.lobby;
        lobby.refused().or(lobby.failed())
    }

    fn lobby_landed(&mut self, cx: &mut Context<Self>) {
        let read = self.ui.lobby.ready();
        let is_ready = read.is_some_and(|lobby| lobby.court == Court::Ready);
        let may_stay = is_ready && self.lobby_refused().is_none();
        let plays_in_public = matches!(self.ui.stage, Stage::Public { .. });
        if plays_in_public && !may_stay {
            self.close_public(cx);
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if self.ui.opening.is_some() {
            return;
        }
        let host = cx.host();
        let open = async move {
            let answer = host.ask::<Submit<Arena>>(arena_contract::Op::Open).await;
            design::ended(&host.ended(arena_contract::PROGRAM, answer).await)
        };
        self.ui.opening = Some(cx.hear(open, |v, problem, cx| {
            let lets_go = |v: &mut Self, cx: &mut Context<Self>| {
                v.ui.opening = None;
                cx.notify();
            };
            if problem.is_none() {
                v.ui.opening = Some(cx.once_read_anew(lets_go));
                return;
            }
            v.ui.warning = problem;
            lets_go(v, cx);
        }));
    }

    fn stands(&mut self, cx: &mut Context<Self>) {
        self.ui.visits.settle(self.where_it_stands(), cx);
    }

    fn where_it_stands(&self) -> view::Stands {
        match self.ui.stage {
            Stage::Lobby => view::Stands::root(),
            Stage::Public { .. } => view::Stands::page(1, "public"),
            Stage::Practice(_) => view::Stands::page(1, "solo"),
        }
    }

    fn show_lobby(&mut self, cx: &mut Context<Self>) {
        self.ui.stage = Stage::Lobby;
        self.ui.keys = controls::Keys::default();
        self.ui.warning = None;
        self.stands(cx);
        cx.notify();
    }

    fn returned(&mut self, cx: &mut Context<Self>) {
        self.ui.visits.returned();
        self.show_lobby(cx);
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        self.ui.visits.replaces();
        self.show_lobby(cx);
    }

    fn close_public(&mut self, cx: &mut Context<Self>) {
        match self.ui.stage {
            Stage::Public { .. } => self.leave(cx),
            Stage::Lobby | Stage::Practice(_) => cx.notify(),
        }
    }

    fn fail(&mut self, message: String, cx: &mut Context<Self>) {
        self.close_public(cx);
        self.ui.warning = Some(message);
    }

    fn participate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let in_lobby = matches!(self.ui.stage, Stage::Lobby);
        let seat = self.ui.seat.as_ref();
        let seated = seat.is_some_and(|seat| seat.connected && seat.account.is_some());
        let available = seated && in_lobby;
        if !available {
            return;
        }
        self.ui.warning = None;
        if self.lobby_refused().is_some() {
            self.ui.lobby = Reread::default();
            self.read_lobby(cx);
            return cx.notify();
        }
        let Some(lobby) = self.ui.lobby.ready() else {
            return;
        };
        let failed = lobby.failure.is_some();
        match lobby.court {
            Court::Closed => self.open(cx),
            Court::Opening | Court::Recovering if failed => self.open(cx),
            Court::Opening | Court::Recovering => return,
            Court::Ready => {
                window.focus("arena");
                let watch = cx.follow::<SessionWatch>(ROOM.into(), |v, item, cx| match item {
                    Ok(data) => v.receive(data, cx),
                    Err(e) => v.fail(e.to_string(), cx),
                });
                self.ui.stage = Stage::Public {
                    _watch: watch,
                    play: None,
                };
                self.stands(cx);
            }
        }
        cx.notify();
    }

    fn practice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &mut self.ui.stage {
            Stage::Lobby => {
                self.ui.stage = Stage::Practice(Box::new(Solo {
                    start: None,
                    practice: Practice::default(),
                }));
                self.stands(cx);
            }
            Stage::Practice(solo) if solo.practice.round.rush.champion.is_some() => {
                solo.practice.rematch();
                solo.start = None;
            }
            _ => return,
        }
        window.focus("arena");
        self.ui.keys = controls::Keys::default();
        self.ui.warning = None;
        cx.notify();
    }

    fn receive(&mut self, item: SessionItem, cx: &mut Context<Self>) {
        let Some(me) = self.ui.seat.as_ref().and_then(|seat| seat.account) else {
            return;
        };
        let Stage::Public { play, .. } = &mut self.ui.stage else {
            return;
        };
        match item {
            SessionItem::Reopening => {
                *play = None;
                self.ui.keys = controls::Keys::default();
                self.ui.warning = Some(say!(reconnecting).into());
            }
            SessionItem::Rejected { reason } => {
                self.ui.warning = Some(reason);
            }
            SessionItem::Reset {
                tick,
                state,
                at_micros,
            } => {
                let mut round = Round::default();
                for entry in state {
                    if apply(&mut round, &entry.key, Some(&entry.value)).is_none() {
                        return self.fail(say!(cannot_read_new_court).into(), cx);
                    }
                }
                *play = Some(Box::new(Play::new(me, tick, at_micros, round)));
                self.ui.keys = controls::Keys::default();
                self.ui.warning = None;
            }
            SessionItem::Tick {
                tick,
                inputs,
                writes,
                at_micros,
            } => {
                let Some(play) = play else {
                    return;
                };
                for input in inputs.into_iter().filter(|input| input.account == me) {
                    match input.event {
                        SessionEvent::Joined => {
                            play.controls.clear();
                            self.ui.keys = controls::Keys::default();
                        }
                        SessionEvent::Sent { key, seq, .. } => {
                            let latest = play.echoed.entry(key).or_default();
                            *latest = (*latest).max(seq);
                        }
                        SessionEvent::Left => {}
                    }
                }
                for change in writes {
                    if apply(&mut play.received, &change.key, change.value.as_deref()).is_none() {
                        return self.fail(say!(cannot_read_court_update).into(), cx);
                    }
                }
                play.tick = tick;
                play.at = at_micros;
                play.correct();
                self.ui.warning = None;
            }
        }
        cx.notify();
    }

    fn send(&mut self, control: Control, window: &Window, cx: &mut Context<Self>) {
        let at = window.event_at().map(|at| at.as_micros() as u64);
        let play = match &mut self.ui.stage {
            Stage::Practice(solo) => {
                if !solo.practice.started {
                    solo.start = at;
                } else if let Some(at) = at {
                    solo.sample(at);
                }
                solo.practice.steer(control);
                return cx.notify();
            }
            Stage::Public {
                play: Some(play), ..
            } => play,
            _ => return,
        };
        let token = play.next;
        play.next += 1;
        let answer = cx.host().ask::<SessionSendInput>(SessionSend {
            room: ROOM.into(),
            body: control.body(),
        });
        let sending = cx.land(answer, move |v, result, cx| {
            let Some(play) = v.ui.stage.play() else {
                return;
            };
            let Some(input) = play.controls.get_mut(&token) else {
                return;
            };
            match result {
                Ok(queued) => {
                    let seen = play
                        .echoed
                        .get(&queued.key)
                        .is_some_and(|n| *n >= queued.seq);
                    input.receipt = Some(queued);
                    if seen {
                        play.correct();
                        cx.notify();
                    }
                }
                Err(e) => {
                    play.controls.remove(&token);
                    play.correct();
                    v.ui.warning = Some(design::sentence(&e));
                    cx.notify();
                }
            }
        });
        play.controls.insert(
            token,
            Pending {
                control,
                receipt: None,
                _sending: sending,
            },
        );
        if let Some(at) = at {
            play.sample(at);
        }
        play.picture.predict(play.me, control);
        cx.notify();
    }

    fn animate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ui.frame.is_some() {
            return;
        }
        let running = match &self.ui.stage {
            Stage::Lobby => false,
            Stage::Public { play, .. } => play
                .as_ref()
                .is_some_and(|play| paint::animated(&play.picture)),
            Stage::Practice(solo) => {
                solo.practice.started && solo.practice.round.rush.champion.is_none()
            }
        };
        if !running {
            return;
        }
        let sample = cx.listener(|v: &mut Pulse, frame: &AnimationFrame, _, cx| {
            v.ui.frame = None;
            let at = frame.at.as_micros() as u64;
            match &mut v.ui.stage {
                Stage::Public {
                    play: Some(play), ..
                } => play.sample(at),
                Stage::Practice(solo) => solo.sample(at),
                _ => return,
            }
            cx.notify();
        });
        self.ui.frame = Some(window.request_animation_frame(sample));
    }
}

export_view!(Pulse);

view::sentences!();
