//! The reader's own computers: the line that adds one, what each may do and for whom, those that ask
//! to be the reader's, and taking one out (README).
use hosting_view::{Answers, Asks, Computer, Computers, Does, May, Stands, Whom};
use identity_contract::{
    Being, ComputerInvite, Contract as Identity, Op, Reference, Standing, ask,
};
use meeting_view::{Meeting, Meets};
use schedule_view::Reader;
use view::Ended;
use view::accounts::Found;
use view::block_clock::BlockClock;
use view::methods::{CreateInvite, HaloAt, InviteCreate, InviteDevice, refusal};
use view::prelude::*;
use vote_view::Undone;

use crate::limits::Entry;
use crate::whom::Picking;
use crate::{Nodes, Pick};

const FULL_NODE_DAYS: u64 = 7;

#[derive(Default)]
pub(crate) struct Owned {
    pub(crate) read: Reread<Read>,
    pub(crate) line: Line,
    pub(crate) meeting: Meeting,
    pub(crate) came: Option<Vec<u8>>,
    pub(crate) asked: Option<Asked>,
    pub(crate) unfolds_the_others: bool,
    pub(crate) unfolds_what_asks: bool,
    /// The programs let or not by a press since the page opened, each with whether it stood among
    /// those let: its row stays there until the page is left.
    stood: Vec<(String, bool)>,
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
/// view's state, and stands until a computer comes, so opening the page again makes no other.
#[derive(Default)]
pub(crate) enum Line {
    #[default]
    None,
    /// Not made until it is known whether a server leads its computer here.
    Waits {
        full: bool,
    },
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
        line: String,
        notes: Vec<String>,
        before: Option<Vec<Vec<u8>>>,
    },
    Refused {
        full: bool,
        why: String,
    },
    /// A full node's line, which this app has no way to make, and why in the app's own words.
    Elsewhere {
        why: String,
    },
    /// A line that has to say where a computer of the network is, as only an app can, since no server leads there.
    InTheApp,
}

/// What stands in place of a computer's page until it is answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Whom one of the things it does answers, as it is being changed.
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

/// A switch of a computer's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Switch {
    /// One thing the computer may do.
    Program(String),
    /// Whether the network may run programs there too.
    NetworkPlaces,
    /// What a program with no switch of its own is let do there.
    Lets(String),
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
    switch: Option<Switch>,
    pub(crate) why: String,
}

impl Refused {
    pub(crate) fn is_of_what_is_allowed(&self) -> bool {
        matches!(self.switch, Some(Switch::NetworkPlaces | Switch::Lets(_)))
    }
}

type Done = Result<(), Undone>;

impl Line {
    pub(crate) fn is_full(&self) -> bool {
        match self {
            Line::None | Line::InTheApp => false,
            Line::Elsewhere { .. } => true,
            Line::Waits { full }
            | Line::Making { full, .. }
            | Line::Made { full, .. }
            | Line::Refused { full, .. } => *full,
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
        self.unfolds_what_asks = false;
    }

    /// Whoever comes back to the page finds each program where its yes puts it.
    pub(crate) fn rows_stand_anew(&mut self) {
        self.stood.clear();
    }

    pub(crate) fn is_busy(&self) -> bool {
        !matches!(self.sending, Sending::None)
    }

    /// Whether the row of `app` stands among the programs that are let, not in the fold under them.
    pub(crate) fn stands_among_the_let(&self, app: &May) -> bool {
        let stood = self.stood.iter().find(|(stood, _)| *stood == app.program);
        stood.map_or(app.is_let(), |(_, was_let)| *was_let)
    }

    fn keeps_its_place(&mut self, app: &May) {
        let stands = self.stands_among_the_let(app);
        self.stood.retain(|(stood, _)| *stood != app.program);
        self.stood.push((app.program.clone(), stands));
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

    /// The name of the reader's computer that `key` is of, its node's too, where no other of theirs
    /// goes by it.
    pub(crate) fn told_by_name(&self, key: &[u8]) -> Option<String> {
        let own = self.own(key)?;
        let is_named = self.names.iter().any(|(named, _)| *named == own);
        (is_named & !self.shares_its_name(&own)).then(|| self.name(&own))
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

    fn agents(&self) -> Vec<u64> {
        self.agents.iter().map(|agent| agent.account).collect()
    }

    /// Whether any agent works for the reader: their own, or a team that manages itself, which works on
    /// their computers because they lend them to it.
    pub(crate) fn has_agents(&self) -> bool {
        !(self.agents.is_empty() && self.computers.lent.is_empty())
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

async fn read(host: Host, account: u64) -> Result<Read, Error> {
    let computers = hosting_view::computers(host.clone(), account);
    let managed = host.query_all(|page| ask::Managed { by: account, page });
    let (computers, managed) = futures::try_join!(computers, managed)?;
    let acts = |being| {
        matches!(
            being,
            Some(Being::Agent {
                standing: Standing::Active
            })
        )
    };
    let agents = managed.into_iter().filter(|account| {
        let kind = account.kind();
        acts(kind.being())
            && matches!(
                kind,
                identity_contract::Kind::Program {
                    script: Some(_),
                    ..
                }
            )
    });
    let agents = agents.map(|account| Named {
        account: account.number,
        name: account.card.name,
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
    read.names = names(&host, &keys).await?;
    let asking = read.computers.asking.iter();
    let called = asking.filter_map(|asking| Some((asking.key.clone(), asking.name.clone()?)));
    read.names.extend(called);
    let door = hosting_view::door(host.clone(), HaloAt::Computer).await;
    read.here = door.ok().and_then(|door| door.halo().map(<[u8]>::to_vec));
    if let Ok(clock) = BlockClock::read(&host).await {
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
    let references = keys.iter().cloned().map(Reference::Key).collect();
    let accounts = host.query(ask::Resolve { references }).await?;
    let mut names = Vec::new();
    for (key, account) in keys.iter().zip(accounts) {
        let Some(number) = account else {
            continue;
        };
        if let Some(account) = host.query(ask::Get { number }).await? {
            names.push((key.clone(), account.card.name));
        }
    }
    Ok(names)
}

/// A line a computer joins by. Where this app can make no invite, as in a browser, the network makes
/// the whole line: everyone can read that one, so whichever computer runs it asks first.
struct Invite {
    line: String,
    asks: bool,
    nearby: bool,
}

/// An invite brings somebody in where a server leads here or it says where a computer is. The network's own line, of an
/// app that makes no invite, never says that.
async fn invite(host: &Host, names_no_server: bool) -> Result<Invite, Unmade> {
    let (key, text) = match host.ask::<InviteDevice>(()).await {
        Ok(made) => (Some(made.key), Some(made.text)),
        Err(refused) if refused.code == refusal::INVITE_UNSUPPORTED => (None, None),
        Err(refused) => return Err(Unmade::Refused(design::sentence(&refused))),
    };
    let nearby = text.as_deref().is_some_and(meeting_view::says_where);
    let brings_nobody = names_no_server & !nearby;
    if brings_nobody {
        let why = text.map(|_| meeting_view::ui::says_no_where(None));
        return Err(why.map_or(Unmade::InTheApp, Unmade::Refused));
    }
    let kept = kept(host, key).await.map_err(Unmade::Refused)?;
    let asks = text.is_none();
    let own = text.map(|text| format!("{} '{text}'", kept.join));
    let line = own.or(kept.line).ok_or_else(|| {
        let why = say!(network_answered_with_no_line);
        Unmade::Refused(why.to_owned())
    })?;
    Ok(Invite { line, asks, nearby })
}

async fn kept(host: &Host, key: Option<Vec<u8>>) -> Result<ComputerInvite, String> {
    let mine = Op::InviteNode { key, owner: None };
    let answer = host.ask::<Submit<Identity>>(mine).await;
    let ended = host.ended(identity_contract::PROGRAM, answer).await;
    let Ended::Applied(output) = &ended else {
        return Err(design::ended(&ended).unwrap_or_default());
    };
    abi::decode(output).map_err(|fault| fault.sentence)
}

struct Made {
    invite: Invite,
    notes: Vec<String>,
}

enum Unmade {
    Refused(String),
    Elsewhere(String),
    InTheApp,
}

/// An app that is not beside a validator's node makes no node's invite, however often it is asked.
fn no_node_invite(refused: Error) -> Unmade {
    let why = design::sentence(&refused);
    match refused.code == refusal::INVITE_UNSUPPORTED {
        true => Unmade::Elsewhere(why),
        false => Unmade::Refused(why),
    }
}

async fn line(host: Host, full: bool, names_no_server: bool) -> Result<Made, Unmade> {
    if !full {
        return Ok(Made {
            invite: invite(&host, names_no_server).await?,
            notes: Vec::new(),
        });
    }
    let node = host.ask::<InviteCreate>(CreateInvite {
        ttl_days: FULL_NODE_DAYS,
    });
    let node = node.await.map_err(no_node_invite)?;
    let notes = node.notes.iter().map(design::sentence).collect();
    let mut invite = invite(&host, names_no_server).await?;
    invite.line = format!("{} '{}'", invite.line, node.invite);
    Ok(Made { invite, notes })
}

impl Meets for Nodes {
    fn meeting(&mut self) -> &mut Meeting {
        &mut self.owned.meeting
    }

    fn results(&mut self) -> &mut design::Results {
        &mut self.storages.results
    }

    fn reader(&self) -> Option<u64> {
        self.storages.reader
    }

    fn way_was_read(&mut self, cx: &mut Context<Self>) {
        let names_a_server = !self.owned.meeting.names_no_server();
        match self.owned.line {
            Line::Waits { full } => self.make_line(full, cx),
            Line::InTheApp if names_a_server => self.make_line(false, cx),
            _ => {}
        }
    }
}

impl Nodes {
    pub(crate) fn reader(&self) -> Reader {
        Reader {
            account: self.storages.reader,
            signer: self.voting.signer.clone().unwrap_or_default(),
        }
    }

    pub(crate) fn read_computers(&mut self, cx: &mut Context<Self>) {
        let Some(account) = self.storages.reader else {
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.owned.read,
            move |_, reading| read(reading.host(), account),
            Self::read_computers,
            Self::computers_landed,
        );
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

    pub(crate) fn add_computer(&mut self, full: bool, cx: &mut Context<Self>) {
        self.choose(Pick::Adding, cx);
        let stands = match &self.owned.line {
            Line::Making { full: made, .. } | Line::Made { full: made, .. } => *made == full,
            Line::None
            | Line::Waits { .. }
            | Line::Refused { .. }
            | Line::Elsewhere { .. }
            | Line::InTheApp => false,
        };
        if !stands {
            self.owned.line = Line::Waits { full };
            meeting_view::read(self, cx);
        }
    }

    pub(crate) fn make_line(&mut self, full: bool, cx: &mut Context<Self>) {
        self.answers.rest();
        let again = match &self.owned.line {
            Line::Refused { why, .. } => Some(why.clone()),
            Line::None
            | Line::Waits { .. }
            | Line::Making { .. }
            | Line::Made { .. }
            | Line::Elsewhere { .. }
            | Line::InTheApp => None,
        };
        let names_no_server = self.owned.meeting.names_no_server();
        let making = line(cx.host(), full, names_no_server);
        let made = cx.hear(making, move |view, made, cx| {
            let before = view.owned().map(Read::keys);
            view.owned.line = match made {
                Ok(Made { invite, notes }) => Line::Made {
                    full,
                    asks: invite.asks,
                    nearby: invite.nearby,
                    line: invite.line,
                    notes,
                    before,
                },
                Err(Unmade::Refused(why)) => Line::Refused { full, why },
                Err(Unmade::Elsewhere(why)) => Line::Elsewhere { why },
                Err(Unmade::InTheApp) => Line::InTheApp,
            };
            cx.notify();
        });
        self.owned.line = Line::Making {
            full,
            again,
            _made: made,
        };
        cx.notify();
    }

    fn lets_go(&mut self, cx: &mut Context<Self>) {
        self.owned.sending = Sending::None;
        self.owned.pressed = None;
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
        then: fn(&mut Self, &[u8], &mut Context<Self>),
        cx: &mut Context<Self>,
    ) where
        W: Future<Output = Done> + 'static,
    {
        if self.owned.is_busy() {
            return;
        }
        self.owned.refused = None;
        let switch = pressed.as_ref().map(|(switch, _)| switch.clone());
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

    pub(crate) fn switch(&mut self, key: Vec<u8>, program: String, cx: &mut Context<Self>) {
        let Some(read) = self.owned() else {
            return;
        };
        let Some(computer) = read.computers.of(&key).cloned() else {
            return;
        };
        let Some(does) = computer.does(&program).cloned() else {
            return;
        };
        let switch = Switch::Program(program);
        match does.stands {
            Stands::On { slot, .. } => {
                let off = move |host| hosting_view::switch_off(host, slot);
                self.sends(key, Some((switch, false)), off, cx);
            }
            Stands::Off => {
                let Some(owner) = self.storages.reader else {
                    return;
                };
                let (agents, passes_alone) = (read.agents(), self.voting.passes_alone());
                let node = key.clone();
                let on = move |host| {
                    hosting_view::switch_on(host, owner, node, does, agents, passes_alone)
                };
                self.sends(key, Some((switch, true)), on, cx);
            }
        }
    }

    /// Whom `does` answers once the reader switches it on, as `switch` then has it.
    pub(crate) fn would_answer(&self, does: &Does) -> Answers {
        let agents = self.owned().map(Read::agents).unwrap_or_default();
        does.would_answer(self.voting.passes_alone(), agents)
    }

    pub(crate) fn let_network_place(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let computer = self.owned().and_then(|read| read.computers.of(&key));
        let Some(computer) = computer else {
            return;
        };
        let may = !computer.network_places;
        let node = key.clone();
        let sets = move |host| hosting_view::let_network_place(host, node, may);
        self.sends(key, Some((Switch::NetworkPlaces, may)), sets, cx);
    }

    pub(crate) fn lets_or_takes_back(&mut self, key: Vec<u8>, app: May, cx: &mut Context<Self>) {
        let switch = Switch::Lets(app.program.clone());
        if !self.owned.is_busy() {
            self.owned.keeps_its_place(&app);
        }
        match app.is_let() {
            true => {
                let said = [app.may, app.waits].concat();
                let node = key.clone();
                let back = move |host| hosting_view::takes_back(host, node, app.program, said);
                self.sends(key, Some((switch, false)), back, cx);
            }
            false => self.lets(key, switch, app.asks, cx),
        }
    }

    /// The reader lets the program behind `switch` do what it asks for on that computer.
    pub(crate) fn lets(
        &mut self,
        key: Vec<u8>,
        switch: Switch,
        asks: Asks,
        cx: &mut Context<Self>,
    ) {
        let (Switch::Program(program) | Switch::Lets(program)) = switch.clone() else {
            return;
        };
        let (node, passes_alone) = (key.clone(), self.voting.passes_alone());
        let lets = move |host| hosting_view::lets(host, node, program, asks, passes_alone);
        self.sends(key, Some((switch, true)), lets, cx);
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

    pub(crate) fn fold_what_asks(&mut self, cx: &mut Context<Self>) {
        self.owned.unfolds_what_asks = !self.owned.unfolds_what_asks;
        cx.notify();
    }

    pub(crate) fn take_computer(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let node = key.clone();
        let take = move |host| hosting_view::take(host, node);
        self.sends(key, None, take, cx);
    }

    pub(crate) fn turn_away(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let node = key.clone();
        let away = move |host| hosting_view::turn_away(host, node);
        self.sends_then(key, None, away, Self::left, cx);
    }

    pub(crate) fn take_out(&mut self, key: Vec<u8>, cx: &mut Context<Self>) {
        let node = key.clone();
        let out = move |host| hosting_view::take_out(host, node);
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
