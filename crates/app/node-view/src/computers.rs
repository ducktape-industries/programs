//! The reader's own computers: the line that adds one, what each may do and for whom, those that ask
//! to be the reader's, and taking one out (README).
use computers_view::door;
use identity_role::{
    ComputerInvite, Key, Kind, Known, Nature, PageRequest, Reference, Standing, Which, act, ask,
    is_a_passkey,
};
use meeting_view::{Meeting, Meets, Way};
use schedule_view::Reader;
use view::Ended;
use view::accounts::Found;
use view::block_clock::BlockClock;
use view::methods::{
    CreateInvite, DeviceInvite, HaloAt, Invite, InviteCreate, InviteDevice, refusal,
};
use view::prelude::*;
use vote_view::Undone;

use crate::hosting::{Computer, Computers, Does, Says};
use crate::limits::Entry;
use crate::whom::{Picking, Whom};
use crate::{Nodes, Pick};

const FULL_NODE_DAYS: u64 = 3;

#[derive(Default)]
pub(crate) struct Owned {
    pub(crate) read: Reread<Read>,
    /// The keys of the reader's account that sign only once they were checked.
    guards: Reread<Vec<Key>>,
    pub(crate) line: Line,
    pub(crate) meeting: Meeting,
    pub(crate) came: Option<Vec<u8>>,
    pub(crate) asked: Option<Asked>,
    pub(crate) unfolds_the_others: bool,
    /// The programs whose switch was pressed since the page was opened.
    pressed_since: Vec<String>,
    taken_back: Vec<u64>,
    pub(crate) picking: Option<Picking>,
    pub(crate) people: Found,
    sending: Sending,
    pub(crate) pressed: Option<Pressed>,
    pub(crate) refused: Option<Refused>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) computers: Computers,
    pub(crate) agents: Vec<Named>,
    names: Vec<(Vec<u8>, String)>,
    days: Vec<(Vec<u8>, String)>,
    here: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Named {
    pub(crate) account: u64,
    pub(crate) name: String,
}

/// The line a person pastes on the computer to add. It holds a secret, so it is never kept with the
/// view's state, and stands until a computer comes or it runs out, so opening the page again makes no other
/// before that.
#[derive(Default)]
pub(crate) enum Line {
    #[default]
    None,
    /// Not made until it is known whether a server leads its computer here.
    Waits,
    NeedsServer(Invite),
    Preparing {
        way: Way,
        node: Option<Invite>,
        again: Option<String>,
        _read: Task<()>,
    },
    Ready(Prepared),
    Making {
        full: bool,
        /// Why it could not be made before, while a person has it tried again.
        again: Option<String>,
        _made: Task<()>,
    },
    Made {
        full: bool,
        asks: bool,
        /// It brings in only a computer on a network of its own with one of this network.
        nearby: bool,
        /// The invite in it, by which identity says whether it still brings a computer in.
        key: Vec<u8>,
        line: String,
        notes: Vec<String>,
        before: Option<Vec<Vec<u8>>>,
    },
    Refused {
        step: InviteStep,
        why: String,
    },
    /// A full node's line, which this app has no way to make.
    Elsewhere,
    /// A line that has to say where a computer of the network is, as only an app can, since no server leads there.
    InTheApp,
}

/// What stands in place of a computer's page until it is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Whom a program there answers, as it is being changed.
    Who {
        program: String,
        then: Whom,
    },
    /// How much of it the network may use.
    Limits(Vec<Entry>),
    Remove,
}

/// What a computer of the reader's is to the network beside what it runs for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Seat {
    Lends,
    /// It keeps a copy of the network and has no vote.
    Follows,
    Votes {
        others: usize,
    },
}

/// A row of a computer's page that takes a press, and says under itself why the network refused it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    /// Everyone in the network may use every program on it.
    Everyone,
    Program(String),
    /// Somebody who reads its logs.
    LogReader(u64),
    LogAsk(u64),
    /// The programs whose log it keeps none of yet.
    Unlogged,
}

/// What the reader asked of a computer, one thing at a time: nothing else there takes a press until
/// what it changed is read.
#[derive(Default)]
enum Sending {
    #[default]
    None,
    Asked {
        _ends: Task<()>,
        _goes_out: Task<()>,
    },
    /// Done, and what stands there now is being read.
    Landing { _shows: Task<()> },
}

/// A switch as it was pressed: it reads so from when the reader has nothing left to approve until what
/// the press changed is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Pressed {
    key: Vec<u8>,
    switch: Switch,
    is_on: bool,
}

/// What the reader asked of a computer and the network refused, by a switch or by another press.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refused {
    pub(crate) key: Vec<u8>,
    pub(crate) switch: Option<Switch>,
    pub(crate) why: String,
}

type Done = Result<(), Undone>;

impl Line {
    pub(crate) fn is_full(&self) -> bool {
        match self {
            Line::None | Line::Waits | Line::InTheApp => false,
            Line::Ready(prepared) => prepared.node.is_some(),
            Line::Elsewhere
            | Line::NeedsServer(_)
            | Line::Refused {
                step: InviteStep::Validator,
                ..
            } => true,
            Line::Preparing { node, .. }
            | Line::Refused {
                step: InviteStep::Computer(node),
                ..
            } => node.is_some(),
            Line::Making { full, .. } | Line::Made { full, .. } => *full,
        }
    }
}

impl Owned {
    pub(crate) fn leaves_the_question(&mut self) {
        self.asked = None;
        self.picking = None;
        self.refused = None;
    }

    pub(crate) fn leaves_the_page(&mut self) {
        self.leaves_the_question();
        self.came = None;
        self.unfolds_the_others = false;
        self.rows_stand_anew();
    }

    /// A row stays where its switch was pressed until its page is left or opened again, so the finger that
    /// turned a program off comes on no other's switch.
    pub(crate) fn keeps_the_row_of(&self, program: &str) -> bool {
        self.pressed_since.iter().any(|pressed| pressed == program)
    }

    pub(crate) fn taken_back(&self) -> &[u64] {
        &self.taken_back
    }

    pub(crate) fn rows_stand_anew(&mut self) {
        self.pressed_since.clear();
        self.taken_back.clear();
    }

    pub(crate) fn is_busy(&self) -> bool {
        !matches!(self.sending, Sending::None)
    }
}

impl Read {
    pub(crate) fn name(&self, key: &[u8]) -> String {
        let named = self.names.iter().find(|(named, _)| named == key);
        named.map_or_else(|| short(key), |(_, name)| name.clone())
    }

    pub(crate) fn shares_its_name(&self, key: &[u8]) -> bool {
        let name = self.name(key);
        let keys = self.keys();
        let mut others = keys.iter().filter(|other| *other != key);
        others.any(|other| self.name(other) == name)
    }

    pub(crate) fn day(&self, key: &[u8]) -> Option<&str> {
        let day = self.days.iter().find(|(came, _)| came == key);
        day.map(|(_, day)| day.as_str())
    }

    pub(crate) fn is_here(&self, key: &[u8]) -> bool {
        self.here.as_deref() == Some(key)
    }

    /// The key the reader's computer is listed by here that `key` is of, its node's too.
    pub(crate) fn own(&self, key: &[u8]) -> Option<Vec<u8>> {
        if self.computers.holds(key) {
            return Some(key.to_vec());
        }
        let mut mine = self.computers.mine.iter();
        let own = mine.find(|computer| computer.node.as_deref() == Some(key))?;
        Some(own.key.clone())
    }

    pub(crate) fn node_beside(&self, key: &[u8]) -> Option<&[u8]> {
        self.computers.of(key)?.node.as_deref()
    }

    pub(crate) fn this_computer(&self) -> Option<&[u8]> {
        let here = self.here.as_deref()?;
        self.keys().iter().any(|key| key == here).then_some(here)
    }

    pub(crate) fn keys(&self) -> Vec<Vec<u8>> {
        let mine = self.computers.mine.iter().map(|computer| &computer.key);
        let asking = self.computers.asking.iter().map(|node| &node.key);
        mine.chain(asking).cloned().collect()
    }
}

pub(crate) fn short(key: &[u8]) -> String {
    design::short_hex(&abi::hex(key))
}

/// Whether an account is an agent that acts, which one does once a program runs it.
fn works(known: &Known) -> bool {
    let acts = Nature::Agent {
        standing: Standing::Active,
    };
    let is_run = matches!(
        known.kind(),
        Some(Kind::Program {
            script: Some(_),
            ..
        })
    );
    is_run & (known.nature() == Some(acts))
}

async fn read(host: Host, reader: Reader, account: u64) -> Result<Read, Error> {
    let computers = crate::hosting::computers(host.clone(), reader);
    let managed = host.query_all(|page| ask::Find {
        which: Which::ManagedBy(account),
        page,
    });
    let (computers, managed) = futures::try_join!(computers, managed)?;
    let managed = managed.iter().filter_map(|known| known.read());
    let agents = managed.filter(works).map(|agent| Named {
        account: agent.number,
        name: agent.name,
    });
    let mut read = Read {
        computers,
        agents: agents.collect(),
        ..Read::default()
    };
    let keys = read.keys();
    if keys.is_empty() {
        return Ok(read);
    }
    let door = door(host.clone(), HaloAt::Computer);
    let (named, door, clock) = futures::join!(names(&host, &keys), door, BlockClock::read(&host));
    read.names = named?;
    let asking = read.computers.asking.iter();
    let called = asking.filter_map(|asking| Some((asking.key.clone(), asking.name.clone()?)));
    read.names.extend(called);
    read.here = door.ok().and_then(|door| door.halo().map(<[u8]>::to_vec));
    if let Ok(clock) = clock {
        let mine = read.computers.mine.iter();
        let mine = mine.map(|computer| (&computer.key, computer.since));
        let asking = read.computers.asking.iter();
        let asking = asking.map(|node| (&node.key, node.since));
        let days = mine.chain(asking);
        let days = days.map(|(key, since)| (key.clone(), design::day(clock.came(since))));
        read.days = days.collect();
    }
    Ok(read)
}

async fn names(host: &Host, keys: &[Vec<u8>]) -> Result<Vec<(Vec<u8>, String)>, Error> {
    let are = keys.iter().cloned().map(Reference::Key).collect();
    let known = host.query(ask::Who { are }).await?;
    let known = keys.iter().zip(known);
    let names = known.filter_map(|(key, known)| Some((key.clone(), known?.read()?.name)));
    Ok(names.collect())
}

/// A failed computer invite keeps any signature the validator already gave.
pub(crate) enum InviteStep {
    Validator,
    Computer(Option<Invite>),
}

/// What is in hand before the press that asks identity for a computer invite.
pub(crate) struct Prepared {
    way: Way,
    device: Option<DeviceInvite>,
    node: Option<Invite>,
    nearby: bool,
}

impl Prepared {
    pub(crate) fn asks(&self) -> bool {
        self.device.is_none()
    }

    fn kept(self, ended: Ended, before: Option<Vec<Vec<u8>>>) -> Line {
        if ended.is_declined() {
            return Line::Ready(self);
        }
        let full = self.node.is_some();
        let asks = self.asks();
        let refused = |why| Line::Refused {
            step: InviteStep::Computer(self.node.clone()),
            why,
        };
        let Ended::Applied(output) = &ended else {
            return refused(design::ended(&ended).unwrap_or_default());
        };
        let kept: ComputerInvite = match abi::decode(output) {
            Ok(kept) => kept,
            Err(fault) => return refused(fault.sentence),
        };
        let own = self
            .device
            .map(|device| format!("{} '{}'", kept.join, device.text));
        let Some(mut line) = own.or(kept.line) else {
            return refused(say!(network_answered_with_no_line).to_owned());
        };
        let mut notes = Vec::new();
        if let Some(node) = self.node {
            line = format!("{line} '{}'", node.invite);
            notes = node.notes.iter().map(design::sentence).collect();
        }
        Line::Made {
            full,
            asks,
            nearby: self.nearby,
            key: kept.key,
            line,
            notes,
            before,
        }
    }
}

fn prepared(way: Way, node: Option<Invite>, result: Result<DeviceInvite, Error>) -> Line {
    let device = match result {
        Ok(device) => Some(device),
        Err(error) if error.code == refusal::INVITE_UNSUPPORTED => None,
        Err(error) => {
            return Line::Refused {
                step: InviteStep::Computer(node),
                why: design::sentence(&error),
            };
        }
    };
    let nearby = device
        .as_ref()
        .is_some_and(|made| meeting_view::says_where(&made.text));
    if way.names_no_server() & !nearby {
        return match device {
            None => Line::InTheApp,
            Some(_) => Line::Refused {
                step: InviteStep::Computer(node),
                why: meeting_view::ui::says_no_where(None),
            },
        };
    }
    Line::Ready(Prepared {
        way,
        device,
        node,
        nearby,
    })
}

impl Meets for Nodes {
    fn meeting(&mut self) -> &mut Meeting {
        &mut self.owned.meeting
    }

    fn way_was_read(&mut self, cx: &mut Context<Self>) {
        let current = self.owned.meeting.way();
        let node = match &self.owned.line {
            Line::Waits => None,
            Line::InTheApp if !current.names_no_server() => None,
            Line::NeedsServer(node) if !current.names_no_server() => Some(node.clone()),
            Line::Preparing { way, node, .. } | Line::Ready(Prepared { way, node, .. })
                if *way != current =>
            {
                node.clone()
            }
            _ => return,
        };
        self.prepare_device(node, cx);
    }
}

impl Nodes {
    pub(crate) fn read_computers(&mut self, cx: &mut Context<Self>) {
        let reader = self.reader.clone();
        let Some(account) = reader.account else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.owned.read,
            move |_, reading| read(reading.host(), reader, account),
            Self::read_computers,
            Self::computers_landed,
        );
    }

    pub(crate) fn read_guards(&mut self, cx: &mut Context<Self>) {
        self.owned.guards = Reread::default();
        let Some(account) = self.reader.account else {
            return;
        };
        let page = PageRequest::default();
        cx.stand(
            self,
            |view| &mut view.owned.guards,
            ask::Guards { account, page },
            |guards| guards.items,
            |_, _| {},
        );
    }

    /// Whether only another device signs an invite for the reader. The line is in the answer to the op, which goes
    /// to the device that signs it, so this one would ask there and never have a line to show.
    pub(crate) fn signs_elsewhere(&self) -> bool {
        let guards = self.owned.guards.ready().map(Vec::as_slice);
        let guards = guards.unwrap_or_default();
        let is_here = |guard: &Key| {
            let is_a_passkey = is_a_passkey(guard.scheme, guard.label.as_deref());
            self.guard.signs_with(&guard.key, is_a_passkey)
        };
        !guards.is_empty() && !guards.iter().any(is_here)
    }

    fn computers_landed(&mut self, cx: &mut Context<Self>) {
        let Some(read) = self.owned.read.ready() else {
            return;
        };
        let keys = read.keys();
        if let Line::Made { before, asks, .. } = &mut self.owned.line {
            let before = before.get_or_insert_with(|| keys.clone());
            let mut new = keys.iter().filter(|key| !before.contains(key));
            let came = new.find(|key| *asks || read.computers.of(key).is_some());
            let came = came.cloned();
            if let Some(came) = came {
                self.owned.line = Line::None;
                let waits_for_it = self.opened && self.pick == Pick::Adding;
                if waits_for_it {
                    self.visits.replaces();
                    self.choose(Pick::Computer(came.clone()), cx);
                    self.owned.came = Some(came);
                }
            }
        }
        self.opens_as_led(cx);
        self.pane_moved(cx);
        self.visits.replaces();
        self.name_the_page(cx);
        cx.notify();
    }

    pub(crate) fn owned(&self) -> Option<&Read> {
        self.owned.read.ready()
    }

    pub(crate) fn add_computer(&mut self, cx: &mut Context<Self>) {
        self.choose(Pick::Adding, cx);
        match self.owned.line {
            Line::Made { full: false, .. } => self.asks_whether_the_line_works(cx),
            Line::Making { .. } | Line::Preparing { .. } => {}
            _ => self.starts_a_line(cx),
        }
    }

    fn starts_a_line(&mut self, cx: &mut Context<Self>) {
        self.owned.line = Line::Waits;
        meeting_view::read(self, cx);
    }

    fn asks_whether_the_line_works(&mut self, cx: &mut Context<Self>) {
        let Line::Made { key, .. } = &self.owned.line else {
            return;
        };
        let (key, asked) = (key.clone(), ask::NodeInvite { key: key.clone() });
        let works = cx.host().query(asked);
        let works = cx.hear(works, move |view, works, cx| {
            let same_line = matches!(&view.owned.line, Line::Made { key: of, .. } if *of == key);
            if let (Ok(None), true) = (works, same_line) {
                view.starts_a_line(cx);
            }
        });
        works.detach();
    }

    pub(crate) fn try_line_again(&mut self, cx: &mut Context<Self>) {
        match &self.owned.line {
            Line::Refused {
                step: InviteStep::Validator,
                ..
            } => self.invite_full_node(cx),
            Line::Refused {
                step: InviteStep::Computer(node),
                ..
            } => self.prepare_device(node.clone(), cx),
            _ => {}
        }
    }

    fn trying_again(&self) -> Option<String> {
        match &self.owned.line {
            Line::Refused { why, .. } => Some(why.clone()),
            Line::Making { again, .. } | Line::Preparing { again, .. } => again.clone(),
            _ => None,
        }
    }

    pub(crate) fn invite_full_node(&mut self, cx: &mut Context<Self>) {
        self.answers.rest();
        let create = CreateInvite {
            ttl_days: FULL_NODE_DAYS,
        };
        let making = cx.host().ask::<InviteCreate>(create);
        let made = cx.hear(making, |view, made, cx| {
            view.owned.line = match made {
                Ok(node) => return view.prepare_device(Some(node), cx),
                Err(error) if view::host::is_declined(&error) => return view.starts_a_line(cx),
                Err(error) if error.code == refusal::INVITE_UNSUPPORTED => Line::Elsewhere,
                Err(error) => Line::Refused {
                    step: InviteStep::Validator,
                    why: design::sentence(&error),
                },
            };
            cx.notify();
        });
        self.owned.line = Line::Making {
            full: true,
            again: self.trying_again(),
            _made: made,
        };
        cx.notify();
    }

    fn prepare_device(&mut self, node: Option<Invite>, cx: &mut Context<Self>) {
        self.answers.rest();
        let way = self.owned.meeting.way();
        if let (Some(signed), true) = (&node, way.names_no_server()) {
            self.owned.line = Line::NeedsServer(signed.clone());
            cx.notify();
            return;
        }
        let invite = cx.host().ask::<InviteDevice>(());
        let read = cx.hear(invite, |view, result, cx| {
            let Line::Preparing { way, node, .. } = std::mem::take(&mut view.owned.line) else {
                return;
            };
            view.owned.line = prepared(way, node, result);
            cx.notify();
        });
        self.owned.line = Line::Preparing {
            way,
            node,
            again: self.trying_again(),
            _read: read,
        };
        cx.notify();
    }

    pub(crate) fn make_line(&mut self, cx: &mut Context<Self>) {
        let Some(identity) = self.seats.identity.program().map(str::to_owned) else {
            return;
        };
        let prepared = match std::mem::take(&mut self.owned.line) {
            Line::Ready(prepared) => prepared,
            other => {
                self.owned.line = other;
                return;
            }
        };
        let full = prepared.node.is_some();
        let key = prepared.device.as_ref().map(|made| made.key.clone());
        let host = cx.host();
        let sent = host.send_to(&identity, act::InviteNode { key, owner: None });
        let ends = async move { host.ended(&identity, sent.await).await };
        let made = cx.hear(ends, move |view, ended, cx| {
            view.owned.line = prepared.kept(ended, view.owned().map(Read::keys));
            view.way_was_read(cx);
            cx.notify();
        });
        self.owned.line = Line::Making {
            full,
            again: None,
            _made: made,
        };
        cx.notify();
    }

    fn lets_go(&mut self, cx: &mut Context<Self>) {
        self.owned.sending = Sending::None;
        self.owned.pressed = None;
        self.look_at_the_ask(cx);
        cx.notify();
    }

    pub(crate) fn sends<W>(
        &mut self,
        key: Vec<u8>,
        pressed: Option<(Switch, bool)>,
        work: impl FnOnce(Host) -> W,
        cx: &mut Context<Self>,
    ) where
        W: Future<Output = Done> + 'static,
    {
        self.sends_then(key, pressed, work, |_, _, _| (), cx);
    }

    fn sends_then<W>(
        &mut self,
        key: Vec<u8>,
        pressed: Option<(Switch, bool)>,
        work: impl FnOnce(Host) -> W,
        then: impl FnOnce(&mut Self, &[u8], &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) where
        W: Future<Output = Done> + 'static,
    {
        if self.owned.is_busy() {
            return;
        }
        self.owned.refused = None;
        let switch = pressed.as_ref().map(|(switch, _)| switch.clone());
        match &switch {
            Some(Switch::Program(program)) => self.owned.pressed_since.push(program.clone()),
            Some(Switch::LogReader(account)) => self.owned.taken_back.push(*account),
            Some(Switch::Everyone | Switch::Unlogged | Switch::LogAsk(_)) | None => {}
        }
        let pressed = pressed.map(|(switch, is_on)| Pressed {
            key: key.clone(),
            switch,
            is_on,
        });
        let (host, goes_out) = cx.host().under_way();
        let goes = pressed.clone();
        let goes_out = cx.hear(goes_out, move |view, is_out, cx| {
            view.owned.pressed = goes.filter(|_| is_out);
            cx.notify();
        });
        let ends = cx.hear(work(host), move |view, done, cx| {
            match done {
                Ok(()) => {
                    let shows = cx.once_read_anew(Self::lets_go);
                    view.owned.sending = Sending::Landing { _shows: shows };
                    view.owned.pressed = pressed;
                    view.owned.asked = None;
                    view.owned.picking = None;
                    then(view, &key, cx);
                    cx.haptic(Haptic::Done);
                }
                Err(undone) => {
                    view.lets_go(cx);
                    let why = undone.why;
                    let refused = Refused { key, switch, why };
                    view.owned.refused = (!undone.is_declined).then_some(refused);
                }
            }
            cx.notify();
        });
        self.owned.sending = Sending::Asked {
            _ends: ends,
            _goes_out: goes_out,
        };
        cx.notify();
    }

    /// The reader's computer of that key as it was read, and how they have the network agree to something.
    fn on(&self, key: &[u8]) -> Option<(Computer, Says)> {
        let read = self.owned()?;
        let computer = read.computers.of(key)?;
        Some((computer.clone(), read.computers.says))
    }

    pub(crate) fn does_on(&self, key: &[u8], program: &str) -> Option<(Computer, Does, Says)> {
        let (computer, says) = self.on(key)?;
        let does = computer.does(program)?.clone();
        Some((computer, does, says))
    }

    pub(crate) fn switch(&mut self, key: Vec<u8>, program: String, cx: &mut Context<Self>) {
        let Some((computer, does, says)) = self.does_on(&key, &program) else {
            return;
        };
        let switch = Switch::Program(program);
        match does.slot().map(|slot| slot.id) {
            Some(slot) => {
                let off = move |host| crate::hosting::switch_off(host, slot);
                self.sends(key, Some((switch, false)), off, cx);
            }
            None => {
                let on = move |host| crate::hosting::switch_on(host, computer, does, says);
                self.sends(key, Some((switch, true)), on, cx);
            }
        }
    }

    pub(crate) fn switch_for_everyone(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some((computer, says)) = self.on(&key) else {
            return;
        };
        let open = !computer.is_open;
        let opens = move |host| crate::hosting::open_to_everyone(host, computer, open, says);
        self.sends(key, Some((Switch::Everyone, open)), opens, cx);
    }

    /// Asks the network for the work that names no computer, for what answers everyone there already.
    pub(crate) fn ask_for_work(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let Some((computer, says)) = self.on(&key) else {
            return;
        };
        let Some(unsent) = computer.unsent else {
            return;
        };
        let stays = computer.is_open.then_some((Switch::Everyone, true));
        let asks =
            move |host| crate::hosting::ask_for_work(host, computer.key, unsent.programs, says);
        self.sends(key, stays, asks, cx);
    }

    /// The reader lets a program that stands on their computer do what it asks for there.
    pub(crate) fn lets(&mut self, key: Vec<u8>, program: String, cx: &mut Context<Self>) {
        let Some((computer, does, says)) = self.does_on(&key, &program) else {
            return;
        };
        let lets = move |host| crate::hosting::lets(host, computer.key, does, says);
        self.sends(key, Some((Switch::Program(program), true)), lets, cx);
    }

    pub(crate) fn keep_logs(&mut self, key: &[u8], cx: &mut Context<Self>) {
        let Some((computer, _)) = self.on(key) else {
            return;
        };
        let keeps = move |host| crate::hosting::keep_logs(host, computer);
        self.sends(key.to_vec(), Some((Switch::Unlogged, true)), keeps, cx);
    }

    pub(crate) fn read_no_more(&mut self, key: &[u8], account: u64, cx: &mut Context<Self>) {
        let node = key.to_vec();
        let ends = move |host| crate::hosting::read_no_more(host, node, account);
        let row = Switch::LogReader(account);
        self.sends(key.to_vec(), Some((row, false)), ends, cx);
    }

    pub(crate) fn answer_log(
        &mut self,
        ask: u64,
        lets: Option<halo_contract::LogSeen>,
        cx: &mut Context<Self>,
    ) {
        let Some(review) = self.review.as_ref().filter(|review| review.ask.ask == ask) else {
            return;
        };
        let key = review.node.clone();
        let allowed = lets.is_some();
        let changed = allowed && review.proof() != lets.as_ref();
        let closed = changed || review.allowed.is_some();
        if closed {
            return;
        }
        let node = key.clone();
        let send = move |host| crate::hosting::answer_log(host, node, ask, lets);
        let pressed = Some((Switch::LogAsk(ask), allowed));
        self.sends_then(
            key,
            pressed,
            send,
            move |view, key, _| {
                let here = |review: &&mut crate::preview::Review| {
                    review.node == key && review.ask.ask == ask
                };
                if let Some(review) = view.review.as_mut().filter(here) {
                    review.answered(allowed);
                }
            },
            cx,
        );
    }

    pub(crate) fn account_name(&self, account: u64) -> String {
        let agents = self.owned().map(|read| read.agents.as_slice());
        let mut agents = agents.unwrap_or_default().iter();
        match agents.find(|agent| agent.account == account) {
            Some(agent) => agent.name.clone(),
            None => {
                let who = view::accounts::Principal::Account(account);
                self.accounts.names().member(&who)
            }
        }
    }

    pub(crate) fn ask_to_remove(&mut self, cx: &mut Context<Self>) {
        self.owned.refused = None;
        self.owned.asked = Some(Asked::Remove);
        cx.notify();
    }

    pub(crate) fn fold_the_others(&mut self, cx: &mut Context<Self>) {
        self.owned.unfolds_the_others = !self.owned.unfolds_the_others;
        cx.notify();
    }

    pub(crate) fn take_computer(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let node = key.clone();
        let take = move |host| crate::hosting::take(host, node);
        self.sends(key, None, take, cx);
    }

    pub(crate) fn turn_away(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let node = key.clone();
        let away = move |host| crate::hosting::turn_away(host, node);
        self.sends_then(key, None, away, Self::left, cx);
    }

    pub(crate) fn take_out(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let node = key.clone();
        let out = move |host| crate::hosting::take_out(host, node);
        self.sends_then(key, None, out, Self::left, cx);
    }

    /// A computer the reader took off the network or turned away leaves no page behind.
    fn left(&mut self, key: &[u8], cx: &mut Context<Self>) {
        let read = self.owned();
        let is_shown = self.picks(|shown| {
            let own = read.and_then(|read| read.own(shown));
            (shown == key) | (own.as_deref() == Some(key))
        });
        if is_shown {
            self.close_page();
            self.pick = Pick::Network;
            self.pane_moved(cx);
            self.visits.replaces();
            self.name_the_page(cx);
        }
    }

    /// None until the members are read.
    pub(crate) fn seat(&self, computer: &Computer) -> Option<Seat> {
        let members = self.nodes.ready()?;
        let keys = [Some(&computer.key), computer.node.as_ref()];
        let member = members
            .iter()
            .find(|member| keys.contains(&Some(&member.key)));
        Some(match member {
            Some(member) if member.validator => Seat::Votes {
                others: self.validators()? - 1,
            },
            Some(_) => Seat::Follows,
            None if computer.node.is_some() => Seat::Follows,
            None => Seat::Lends,
        })
    }

    pub(crate) fn reads_on(&self, key: &[u8], switch: &Switch, is_on: bool) -> bool {
        let pressed = self.owned.pressed.as_ref();
        let is_this = |pressed: &&Pressed| pressed.key == key && pressed.switch == *switch;
        pressed
            .filter(is_this)
            .map_or(is_on, |pressed| pressed.is_on)
    }
}
