//! What this node's pack offers beside what the network runs: which apps update together, which wait
//! for another's update, which stay behind because they do not fit what the network then runs, and
//! what is left to send for the rest to land at one block (README).
use std::collections::{BTreeMap, BTreeSet};

use hosting_view::Row;
use program::schema::{CALLS_SECTION, SECTION, judge};
use program::{requires, since};
use programs_contract::{Change, NOTICE, Op, Scheduled};
use schedule_view::{Reader, Undone, VOTE_FLOOR, Way, Whose};
use serde::{Deserialize, Serialize};
use valset_contract::Motion;
use view::block_clock::BlockClock;
use view::methods::catalog::{CORE, Offered};
use view::methods::{BlobBody, BlobSection, NewBlob, PutBlobs, SectionAsk};
use view::prelude::*;

use crate::by_vote::{ByVote, Goes};
use crate::core_row::{self, Core, Newest};
use crate::shelf::Roster;
use crate::{names, nodes, old_page, web_app};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Runs {
    pub code: String,
    pub params: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landing {
    pub app: String,
    pub code: String,
    pub at: u64,
    pub by: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gathering {
    pub app: String,
    pub code: String,
    pub at: u64,
    pub op: Vec<u8>,
    pub voters: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cancelling {
    pub app: String,
    pub at: u64,
    pub voters: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    pub height: u64,
    pub clock: BlockClock,
    pub offered: Vec<Offered>,
    pub names_in_the_pack: BTreeMap<String, String>,
    pub runs: BTreeMap<String, Runs>,
    pub roles: Vec<(String, String)>,
    pub landing: Vec<Landing>,
    pub gathering: Vec<Gathering>,
    pub cancelling: Vec<Cancelling>,
    pub needed: u64,
    pub voices: Vec<Vec<u8>>,
    pub bulks: bool,
    /// The protocol version in force.
    pub protocol: u64,
    pub by_vote: Vec<ByVote>,
    pub newest: Option<Newest>,
    pub core: Option<Core>,
    pub brought: Option<BTreeSet<String>>,
    /// Why what is scheduled and voted could not be read; nothing is changed while it is not known.
    pub unread: Option<Error>,
}

/// What the page offers beside what runs.
pub struct Offers {
    pub apps: Vec<Offered>,
    pub newest: Option<Newest>,
    pub brought: Option<BTreeSet<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    NotOffered,
    OtherwiseNamed,
    Same,
    Differs,
    Gathering { votes: u64, needed: u64 },
    Lands(u64),
    Moving,
    Elsewhere,
    Unread,
}

pub type Unfit = BTreeMap<String, Vec<String>>;

/// What a press asked for: one app in its own pane, or everything that waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    App(String),
    All(Vec<String>),
}

impl Default for Asked {
    fn default() -> Self {
        Self::All(Vec::new())
    }
}

impl Asked {
    pub fn ids(&self) -> &[String] {
        match self {
            Self::App(id) => std::slice::from_ref(id),
            Self::All(ids) => ids,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub asked: Asked,
    pub apps: Vec<(String, Whose)>,
    /// What goes only once another app's update has landed, with that app.
    pub later: BTreeMap<String, String>,
    /// What does not fit, with why. It holds back nothing else.
    pub unfit: Unfit,
    pub over: BTreeMap<String, String>,
    /// The binaries the network must hold before a vote names them.
    pub brings: Vec<String>,
    pub allows: BTreeMap<String, Row>,
}

impl Checked {
    pub fn covers(&self, id: &str) -> bool {
        self.takes(id) || self.unfit.contains_key(id)
    }

    /// Whether it goes, now or once what it waits for has landed.
    pub fn takes(&self, id: &str) -> bool {
        self.apps.iter().any(|(app, _)| app == id) || self.later.contains_key(id)
    }

    fn rests_on(&self, id: &str) -> bool {
        self.takes(id) || self.later.values().any(|first| first == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Nothing,
    NotYours(Vec<String>),
    NeedsBulk(usize),
    Votes(u64),
    Voted(Vec<String>),
    /// The apps programs lands together at `at`, and what goes up beside them by a vote of its own.
    Send {
        steps: Vec<(Op, Way)>,
        at: Option<u64>,
        beside: Vec<(String, valset_contract::Op)>,
    },
}

impl Next {
    pub fn sends(&self) -> Vec<&str> {
        let Next::Send { steps, beside, .. } = self else {
            return Vec::new();
        };
        let apps = steps.iter().filter_map(|(op, _)| app_of(op));
        let beside = beside.iter().map(|(id, _)| id.as_str());
        apps.chain(beside).collect()
    }
}

fn all_by_the_vote_one_needs(changes: Vec<&mut Whose>) {
    let needs_the_vote = changes.iter().any(|whose| **whose == Whose::By(Way::Vote));
    if !needs_the_vote {
        return;
    }
    for whose in changes {
        if matches!(whose, Whose::By(_)) {
            *whose = Whose::By(Way::Vote);
        }
    }
}

fn goes_beside(old_page: Whose, others: &[Whose]) -> Option<Whose> {
    let by_the_vote = others.contains(&Whose::By(Way::Vote));
    match old_page {
        Whose::By(_) if by_the_vote => Some(Whose::By(Way::Vote)),
        Whose::By(Way::Held) => Some(old_page),
        _ if others.is_empty() => Some(old_page),
        _ => None,
    }
}

pub fn app_of(op: &Op) -> Option<&str> {
    match op {
        Op::ScheduleOver { scheduled, .. } => Some(scheduled.change.program()),
        Op::Cancel { program, .. } => Some(program),
        _ => None,
    }
}

fn overruled(landing: &Landing, whose: Whose) -> bool {
    whose == Whose::By(Way::Vote) && landing.by.is_some()
}

impl Pack {
    pub fn unplanned(roster: Roster, offers: Offers, refusal: Error) -> Self {
        let Roster {
            height,
            runs,
            renames,
            roles,
        } = roster;
        let mut offered = old_page::replaced(offers.apps, &runs);
        offered.retain(|app| ![web_app::ID, core_row::ID].contains(&app.id.as_str()));
        let (offered, names_in_the_pack) = names::as_run_here(offered, &runs, &renames);
        Self {
            height,
            offered,
            names_in_the_pack,
            runs,
            roles,
            brought: offers.brought,
            unread: Some(refusal),
            ..Self::default()
        }
    }

    pub fn offer(&self, id: &str) -> Option<&Offered> {
        self.offered.iter().find(|app| app.id == id)
    }

    pub fn runs_otherwise_named(&self, id: &str) -> Option<&Offered> {
        let mut names = self.names_in_the_pack.iter();
        let (here, _) = names.find(|(_, in_the_pack)| *in_the_pack == id)?;
        self.offer(here)
    }

    pub fn as_the_node_offers(&self) -> Vec<Offered> {
        let offered = self.offered.iter().cloned();
        let named_back = |app: Offered| match self.names_in_the_pack.get(&app.id) {
            Some(in_the_pack) => Offered {
                id: in_the_pack.clone(),
                ..app
            },
            None => app,
        };
        offered.map(named_back).collect()
    }

    fn title<'a>(&'a self, id: &'a str) -> &'a str {
        self.offer(id).map_or(id, |offer| offer.title.as_str())
    }

    fn offers(&self, app: &str, code: &str) -> bool {
        self.offer(app).is_some_and(|offer| offer.code == code)
    }

    pub fn code(&self, id: &str) -> Option<&str> {
        self.code_once_landed(id, |_| true)
    }

    fn replaced(&self, id: &str, whose: Whose) -> Option<&str> {
        self.code_once_landed(id, |landing| !overruled(landing, whose))
    }

    fn code_once_landed(&self, id: &str, stays: impl Fn(&Landing) -> bool) -> Option<&str> {
        let landing = self
            .landing
            .iter()
            .filter(|landing| landing.app == id && stays(landing))
            .max_by_key(|landing| landing.at)
            .map(|landing| landing.code.as_str());
        landing.or_else(|| self.runs.get(id).map(|runs| runs.code.as_str()))
    }

    pub fn by_vote(&self, id: &str) -> Option<&ByVote> {
        self.by_vote.iter().find(|item| item.id == id)
    }

    fn goes_after(&self, id: &str) -> Option<&str> {
        self.by_vote(id)?.after.as_deref()
    }

    fn stands_alone(&self, id: &str) -> bool {
        self.by_vote(id).is_some() || id == old_page::ID
    }

    pub fn differs(&self, app: &Offered) -> bool {
        let is_left = self.is_only_the_nodes(&app.id) || self.waits_for_its_name(&app.id);
        !is_left
            && match self.by_vote(&app.id) {
                Some(item) => item.goes.is_some(),
                None => self.code(&app.id) != Some(app.code.as_str()),
            }
    }

    fn votes_for(&self, app: &Offered, at: u64) -> Option<&Gathering> {
        let op = abi::encode(&self.op(app, at, Way::Vote)?);
        self.gathering.iter().find(|gathering| gathering.op == op)
    }

    pub fn votes_at(&self, id: &str, at: u64) -> Option<u64> {
        let gathering = self.votes_for(self.offer(id)?, at)?;
        Some(gathering.voters.len() as u64)
    }

    pub fn ballot_votes(&self, id: &str) -> Option<u64> {
        let ballot = self.by_vote(id)?.leading()?;
        Some(ballot.voters.len() as u64)
    }

    fn gathers(&self, app: &Offered) -> Option<&Gathering> {
        self.gathering
            .iter()
            .filter(|gathering| gathering.app == app.id)
            .filter(|gathering| gathering.at > self.height)
            .filter_map(|gathering| self.votes_for(app, gathering.at))
            .max_by_key(|gathering| (gathering.voters.len(), gathering.at))
    }

    fn voters(&self, app: &Offered) -> Option<&[Vec<u8>]> {
        match self.by_vote(&app.id) {
            Some(item) => item.leading().map(|ballot| ballot.voters.as_slice()),
            None => self
                .gathers(app)
                .map(|gathering| gathering.voters.as_slice()),
        }
    }

    pub fn stands(&self, id: &str) -> Stands {
        let Some(app) = self.offer(id) else {
            return Stands::NotOffered;
        };
        if self.is_only_the_nodes(id) {
            return Stands::Same;
        }
        if self.waits_for_its_name(id) {
            return Stands::OtherwiseNamed;
        }
        if self.unread.is_some() {
            let is_another = self.runs.contains_key(id) && self.differs(app);
            return match is_another {
                true => Stands::Unread,
                false => Stands::Same,
            };
        }
        let lands = self
            .landing
            .iter()
            .find(|landing| landing.app == id && landing.code == app.code);
        if let Some(landing) = lands {
            return Stands::Lands(landing.at);
        }
        if !self.differs(app) {
            return self.settled(id);
        }
        match self.voters(app) {
            Some(voters) => Stands::Gathering {
                votes: voters.len() as u64,
                needed: self.needed,
            },
            None => Stands::Differs,
        }
    }

    fn settled(&self, id: &str) -> Stands {
        let core = self.core.as_ref().filter(|_| id == core_row::ID);
        match core.map(|core| &core.stands) {
            Some(core_row::Stands::Moving) => Stands::Moving,
            Some(core_row::Stands::Elsewhere) => Stands::Elsewhere,
            Some(core_row::Stands::Unread(_)) => Stands::Unread,
            Some(
                core_row::Stands::Newest | core_row::Stands::Unbegun | core_row::Stands::Waits,
            )
            | None => Stands::Same,
        }
    }

    pub fn has_rules_to_begin(&self, id: &str) -> bool {
        let core = self.core.as_ref().filter(|_| id == core_row::ID);
        core.is_some_and(|core| core.stands == core_row::Stands::Unbegun)
    }

    pub fn is_moving(&self, id: &str) -> bool {
        let stands = self.stands(id);
        matches!(stands, Stands::Lands(_) | Stands::Gathering { .. })
    }

    fn ours(&self) -> impl Iterator<Item = &Landing> {
        let ours = move |landing: &&Landing| {
            let is_offered = self.offers(&landing.app, &landing.code);
            is_offered && !self.is_only_the_nodes(&landing.app)
        };
        self.landing.iter().filter(ours)
    }

    pub fn is_brought(&self, app: &str) -> bool {
        let brought = self.brought.as_ref();
        brought.is_some_and(|brought| brought.contains(app))
    }

    fn waits_for_its_name(&self, app: &str) -> bool {
        self.names_in_the_pack.contains_key(app) && !self.is_brought(app)
    }

    fn is_only_the_nodes(&self, app: &str) -> bool {
        let follows_others = self.brought.is_some() && self.is_an_update(app);
        follows_others && self.by_vote(app).is_none() && !self.is_brought(app)
    }

    fn is_an_update(&self, app: &str) -> bool {
        self.runs.contains_key(app) && app != old_page::ID
    }

    fn needs(&self, id: &str) -> &[String] {
        self.offer(id).map_or(&[], |app| &app.needs)
    }

    fn is_left_without(&self, landing: &Landing, set: &BTreeSet<&str>) -> bool {
        let mut needs = self.needs(&landing.app).iter();
        needs.any(|need| set.contains(need.as_str()) && !self.runs.contains_key(need))
    }

    fn was_added_only_for(&self, landing: &Landing, set: &BTreeSet<&str>) -> bool {
        let needing = self.ours().filter(|other| other.app != landing.app);
        let needing = needing.filter(|other| self.needs(&other.app).contains(&landing.app));
        let needing: Vec<&Landing> = needing.collect();
        let is_new = !self.runs.contains_key(&landing.app);
        let goes_back = |other: &&Landing| set.contains(other.app.as_str());
        is_new && !needing.is_empty() && needing.iter().all(goes_back)
    }

    fn was_judged_with(&self, landing: &Landing, set: &BTreeSet<&str>) -> bool {
        let lands_by_then = |other: &Landing| {
            let goes_back = set.contains(other.app.as_str());
            goes_back && self.is_an_update(&other.app) && other.at <= landing.at
        };
        self.is_an_update(&landing.app) && self.ours().any(lands_by_then)
    }

    pub fn goes_back_with(&self, id: &str) -> BTreeSet<&str> {
        let pressed = self.ours().filter(|landing| landing.app == id);
        let mut set: BTreeSet<&str> = pressed.map(|landing| landing.app.as_str()).collect();
        loop {
            let cannot_stay = |landing: &&Landing| {
                let goes = [
                    self.was_judged_with(landing, &set),
                    self.is_left_without(landing, &set),
                    self.was_added_only_for(landing, &set),
                ];
                goes.contains(&true) && !set.contains(landing.app.as_str())
            };
            let more: Vec<&Landing> = self.ours().filter(cannot_stay).collect();
            if more.is_empty() {
                return set;
            }
            set.extend(more.into_iter().map(|landing| landing.app.as_str()));
        }
    }

    pub fn lands_at(&self, id: &str) -> Option<u64> {
        let landing = self.landing.iter().filter(|landing| landing.app == id);
        landing.map(|landing| landing.at).max()
    }

    fn votes_end_at(&self, app: &Offered) -> Option<u64> {
        self.gathers(app).map(|gathering| gathering.at)
    }

    pub fn moves_at(&self, id: &str) -> Option<u64> {
        let votes_end = self.offer(id).and_then(|app| self.votes_end_at(app));
        self.lands_at(id).or(votes_end)
    }

    fn moves_with(&self, id: &str) -> BTreeSet<&str> {
        let at = self.moves_at(id);
        let beside = |app: &&Offered| at.is_some() && self.votes_end_at(app) == at;
        let beside = self.offered.iter().filter(beside);
        let own = self.offer(id).filter(|_| self.is_moving(id));
        let mut set = self.goes_back_with(id);
        set.extend(beside.chain(own).map(|app| app.id.as_str()));
        set
    }

    pub fn listed_with(&self, id: &str, checked: Option<&Checked>) -> Vec<&Offered> {
        let moves = self.moves_with(id);
        let is_checked = |app: &Offered| checked.is_some_and(|checked| checked.rests_on(&app.id));
        let offered = self.offered.iter();
        offered
            .filter(|app| moves.contains(app.id.as_str()) || is_checked(app))
            .collect()
    }

    pub fn is_ahead(&self, block: u64) -> bool {
        block > self.height
    }

    pub fn next_block(&self) -> Option<u64> {
        let landing = self.landing.iter().map(|landing| landing.at);
        let gathering = self.gathering.iter().map(|gathering| gathering.at);
        let core = self.core.as_ref().and_then(|core| core.begins);
        landing
            .chain(gathering)
            .chain(core)
            .filter(|at| self.is_ahead(*at))
            .min()
    }

    fn last_landing(&self) -> u64 {
        let updates_or_adds = self.ours().filter(|landing| landing.app != old_page::ID);
        let landing = updates_or_adds.map(|landing| landing.at);
        landing.max().unwrap_or(self.height)
    }

    fn level_votes(&self, apps: &[&Offered]) -> Option<u64> {
        let earliest = self.last_landing().max(self.height + VOTE_FLOOR + 1);
        let voters = |app: &Offered, at: u64| {
            let gathering = self.votes_for(app, at)?;
            Some(gathering.voters.iter().collect::<BTreeSet<_>>())
        };
        let level = |at: u64| {
            let mut each = apps.iter().map(|app| voters(app, at));
            let first = each.next()??;
            let same = each.all(|other| other.as_ref() == Some(&first));
            same.then_some((first.len(), at))
        };
        let blocks: BTreeSet<u64> = self
            .gathering
            .iter()
            .map(|gathering| gathering.at)
            .filter(|at| *at >= earliest)
            .collect();
        blocks.into_iter().filter_map(level).max().map(|(_, at)| at)
    }

    fn fresh_block(&self, apps: &[&Offered], way: Way) -> u64 {
        let mut at = self.first_landing(way).max(self.last_landing());
        while apps.iter().any(|app| self.votes_for(app, at).is_some()) {
            at += 1;
        }
        at
    }

    pub fn cast(&self, apps: &[&str]) -> Option<u64> {
        let is_one = |gathering: &&Gathering| apps.contains(&gathering.app.as_str());
        self.gathering
            .iter()
            .filter(is_one)
            .filter(|gathering| self.offers(&gathering.app, &gathering.code))
            .map(|gathering| gathering.at)
            .filter(|at| *at > self.height)
            .max()
    }

    fn first_landing(&self, way: Way) -> u64 {
        let approvals = match way {
            Way::Vote => self.needed,
            Way::Held => 1,
        };
        self.height + NOTICE * (approvals + 1)
    }

    pub fn change(&self, app: &Offered) -> Option<Change> {
        if old_page::is(app) {
            return Some(Change::RemoveView(app.id.clone()));
        }
        let Some(runs) = self.runs.get(&app.id) else {
            return schedule_view::adds(app, &self.roles);
        };
        if app.view {
            return schedule_view::adds(app, &self.roles);
        }
        let entry = programs_contract::Entry {
            program: app.id.clone(),
            code: schedule_view::code_of(&app.code)?,
            params: runs.params.clone(),
        };
        let unfilled = schedule_view::takes(app, &self.roles);
        if unfilled.is_empty() {
            return Some(Change::Set(entry));
        }
        let roles = self
            .roles
            .iter()
            .filter(|(_, program)| *program == app.id)
            .map(|(role, _)| role.clone())
            .chain(unfilled)
            .collect();
        Some(Change::Publish { entry, roles })
    }

    /// Whether the network runs another code of `id` than the one offered, scheduled or not.
    fn runs_another(&self, id: &str) -> bool {
        let runs = self.runs.get(id);
        let offered = self.offer(id).filter(|_| !self.is_only_the_nodes(id));
        runs.zip(offered)
            .is_some_and(|(runs, offered)| runs.code != offered.code)
    }

    fn names_something_new(&self, app: &Offered) -> bool {
        let fills_a_new_role = matches!(self.change(app), Some(Change::Publish { .. }));
        !self.runs.contains_key(&app.id) || fills_a_new_role
    }

    fn op(&self, app: &Offered, at: u64, way: Way) -> Option<Op> {
        Some(Op::ScheduleOver {
            scheduled: Scheduled {
                height: at,
                change: self.change(app)?,
            },
            expected: self
                .replaced(&app.id, Whose::By(way))
                .and_then(schedule_view::code_of),
        })
    }

    fn beside(&self, set: &[(String, Whose)]) -> BTreeMap<String, String> {
        let stays = |landing: &&Landing| {
            let in_set = set.iter().find(|(id, _)| *id == landing.app);
            in_set.is_none_or(|(_, whose)| {
                let ours = self.offers(&landing.app, &landing.code);
                !ours && !overruled(landing, *whose)
            })
        };
        let mut others: Vec<&Landing> = self.landing.iter().filter(stays).collect();
        others.sort_by_key(|landing| landing.at);
        let runs = self
            .runs
            .iter()
            .filter(|(id, _)| self.by_vote(id).is_none())
            .map(|(id, runs)| (id.clone(), runs.code.clone()));
        let landing = others
            .into_iter()
            .map(|landing| (landing.app.clone(), landing.code.clone()));
        runs.chain(landing).collect()
    }

    fn still_waits(&self, id: &str, first: &str) -> bool {
        match self.by_vote(id) {
            Some(_) => self.goes_after(id) == Some(first),
            None => self.runs_another(first),
        }
    }

    pub fn still_judged(&self, checked: &Checked) -> bool {
        let mut later = checked.later.iter();
        let still_wait = later.all(|(id, first)| self.still_waits(id, first));
        still_wait && self.beside(&checked.apps) == checked.over
    }

    fn have_my_votes(&self, voters: &[Vec<u8>]) -> bool {
        self.voices.iter().all(|voice| voters.contains(voice))
    }

    pub fn voted(&self, app: &Offered) -> bool {
        self.voters(app)
            .is_some_and(|voters| self.have_my_votes(voters))
    }

    pub fn ways(&self, checked: &Checked) -> Vec<(&Offered, Whose)> {
        checked
            .apps
            .iter()
            .filter_map(|(id, whose)| self.offer(id).map(|app| (app, *whose)))
            .filter(|(app, _)| self.differs(app))
            .collect()
    }

    fn goes_apart<'a>(&self, left: Vec<(&'a Offered, Whose)>) -> Vec<(&'a Offered, Whose)> {
        let has_my_vote =
            |(app, whose): &(&Offered, Whose)| *whose == Whose::By(Way::Vote) && self.voted(app);
        let left = left.into_iter();
        let (removal, others): (Vec<_>, Vec<_>) = left.partition(|(app, _)| old_page::is(app));
        let only_it_lacks_my_vote =
            others.iter().all(has_my_vote) && !removal.iter().all(has_my_vote);
        match others.is_empty() || only_it_lacks_my_vote {
            true => removal,
            false => others,
        }
    }

    pub fn next(&self, checked: &Checked) -> Next {
        let (by_vote, left): (Vec<_>, Vec<_>) = self
            .ways(checked)
            .into_iter()
            .partition(|(app, _)| self.by_vote(&app.id).is_some());
        let is_ours = |whose: &Whose| matches!(whose, Whose::By(_));
        let (ours, not_ours): (Vec<_>, Vec<_>) =
            by_vote.into_iter().partition(|(_, whose)| is_ours(whose));
        let ours: Vec<&Offered> = ours.into_iter().map(|(app, _)| app).collect();
        let ids = |apps: &[(&Offered, Whose)]| apps.iter().map(|(app, _)| app.id.clone()).collect();
        let left = match self.bulks {
            true => left,
            false => self.goes_apart(left),
        };
        let Some(&(_, first)) = left.first() else {
            return match (ours.is_empty(), not_ours.is_empty()) {
                (false, _) => self.votes_alone(&ours),
                (true, false) => Next::NotYours(ids(&not_ours)),
                (true, true) => Next::Nothing,
            };
        };
        let others: Vec<_> = left
            .iter()
            .filter(|(_, whose)| !is_ours(whose))
            .copied()
            .collect();
        if !others.is_empty() {
            return Next::NotYours(ids(&others));
        }
        let goes_as_one = self.bulks || left.len() == 1;
        if !goes_as_one {
            return Next::NeedsBulk(left.len());
        }
        let apps: Vec<&Offered> = left.iter().map(|(app, _)| *app).collect();
        let others: Vec<&Offered> = apps
            .iter()
            .filter(|app| !old_page::is(app))
            .copied()
            .collect();
        let set_the_block = match others.is_empty() {
            true => &apps,
            false => &others,
        };
        let (way, level) = match first {
            Whose::By(Way::Held) => (Way::Held, None),
            _ => (Way::Vote, self.level_votes(set_the_block)),
        };
        let at = level.unwrap_or_else(|| self.fresh_block(set_the_block, way));
        let has_my_vote = |app: &Offered| {
            let gathering = self.votes_for(app, at);
            let is_in = gathering.is_some_and(|gathering| self.have_my_votes(&gathering.voters));
            way == Way::Vote && is_in
        };
        let steps: Vec<(Op, Way)> = apps
            .into_iter()
            .filter(|app| !has_my_vote(app))
            .filter_map(|app| self.op(app, at, way).map(|op| (op, way)))
            .collect();
        if steps.is_empty() {
            return match self.votes_alone(&ours) {
                Next::Voted(_) => Next::Votes(at),
                next => next,
            };
        }
        Next::Send {
            steps,
            at: Some(at),
            beside: match self.bulks {
                true => self.votes_beside(&ours),
                false => Vec::new(),
            },
        }
    }

    fn votes_beside(&self, apps: &[&Offered]) -> Vec<(String, valset_contract::Op)> {
        let counted = self.first_landing(Way::Vote);
        apps.iter()
            .filter(|app| !self.voted(app))
            .filter_map(|app| {
                let vote = self.by_vote(&app.id)?.vote(counted)?;
                Some((app.id.clone(), vote))
            })
            .collect()
    }

    fn votes_alone(&self, apps: &[&Offered]) -> Next {
        let mut beside = self.votes_beside(apps);
        if !self.bulks {
            beside.truncate(1);
        }
        match beside.is_empty() {
            true => Next::Voted(apps.iter().map(|app| app.id.clone()).collect()),
            false => Next::Send {
                steps: Vec::new(),
                at: None,
                beside,
            },
        }
    }

    /// Whether sending this moves a network that cannot hear what its computers run, so one left on
    /// an older version stops following it. Only the pane of the core says so before the press.
    fn leaves_computers_behind(&self, checked: &Checked, sends: &[&str]) -> bool {
        let was_told = matches!(checked.asked, Asked::App(_));
        let core = self.by_vote(core_row::ID);
        let is_the_first_jump =
            core.is_some_and(|core| matches!(core.goes, Some(Goes::Version { .. })));
        is_the_first_jump && !was_told && sends.contains(&core_row::ID)
    }

    pub fn is_all_that_was_asked(&self, checked: &Checked) -> bool {
        let joined = |(id, _): &(String, Whose)| !checked.asked.ids().contains(id);
        let next = self.next(checked);
        let sends = next.sends();
        let says_more = [
            checked.apps.iter().any(joined),
            !checked.later.is_empty(),
            !checked.unfit.is_empty(),
            self.leaves_computers_behind(checked, &sends),
            self.asks_with(checked).is_some(),
        ];
        !sends.is_empty() && !says_more.contains(&true)
    }

    pub fn asks_with<'a>(&self, checked: &'a Checked) -> Option<&'a BTreeMap<String, Row>> {
        let next = self.next(checked);
        let sends = next.sends();
        let sends_one = checked
            .allows
            .keys()
            .any(|app| sends.contains(&app.as_str()));
        sends_one.then_some(&checked.allows)
    }

    pub fn whole(&self, steps: &[(Op, Way)]) -> updates_contract::Op {
        let changes = steps.iter().filter_map(|(op, _)| match op {
            Op::ScheduleOver { scheduled, .. } => Some(updates_contract::Named {
                height: scheduled.height,
                program: scheduled.change.lands()?.to_owned(),
                code: scheduled.change.code()?,
            }),
            Op::Cancel { height, program } => {
                let cancelled =
                    |landing: &&Landing| landing.app == *program && landing.at == *height;
                let landing = self.landing.iter().find(cancelled)?;
                Some(updates_contract::Named {
                    height: *height,
                    program: program.clone(),
                    code: schedule_view::code_of(&landing.code)?,
                })
            }
            _ => None,
        });
        updates_contract::Op::Whole {
            changes: changes.collect(),
        }
    }

    pub fn new_codes(&self, apps: &[(String, Whose)]) -> Vec<(String, String)> {
        apps.iter()
            .filter_map(|(id, _)| self.offer(id))
            .filter(|offer| !offer.view)
            .map(|offer| (offer.id.clone(), offer.code.clone()))
            .collect()
    }

    pub fn why(&self, app: &str, why: &str) -> String {
        format!("{}: {why}", self.title(app))
    }

    pub fn why_undone(&self, steps: &[&str], undone: Undone) -> Vec<String> {
        let named = |(at, why): (usize, String)| Some(self.why(steps.get(at)?, &why));
        let untaken = undone.untaken.into_iter().filter_map(named);
        [undone.why].into_iter().chain(untaken).collect()
    }

    fn cancels(&self, landing: &Landing) -> Option<&Cancelling> {
        self.cancelling
            .iter()
            .find(|cancelling| cancelling.app == landing.app && cancelling.at == landing.at)
    }

    fn cancelling(&self, id: &str) -> Option<&Cancelling> {
        let mut its = self.ours().filter(|landing| landing.app == id);
        its.find_map(|landing| self.cancels(landing))
    }

    pub fn votes_to_take_back(&self, id: &str) -> Option<u64> {
        let cancelling = self.cancelling(id)?;
        Some(cancelling.voters.len() as u64)
    }

    pub fn have_voted_to_take_back(&self, id: &str) -> bool {
        let has_mine = |cancelling: &Cancelling| self.have_my_votes(&cancelling.voters);
        let has_mine = self.cancelling(id).is_some_and(has_mine);
        has_mine && !self.voices.is_empty()
    }

    fn passes_with_mine(&self, voters: &[Vec<u8>]) -> bool {
        let mine = self.voices.iter().filter(|voice| !voters.contains(voice));
        (voters.len() + mine.count()) as u64 >= self.needed
    }

    pub fn take_back(&self, reader: &Reader, id: &str) -> Vec<(Op, Way)> {
        let (mut held, mut counted, mut passing) = (Vec::new(), Vec::new(), Vec::new());
        let set = self.goes_back_with(id);
        let ours = self.ours();
        let mut goes_back: Vec<&Landing> = ours
            .filter(|landing| set.contains(landing.app.as_str()))
            .collect();
        goes_back.sort_by_key(|landing| landing.app == id);
        for landing in goes_back {
            let mine = landing.by.is_some() && landing.by == reader.account;
            let voters: &[Vec<u8>] = self
                .cancels(landing)
                .map_or(&[], |cancelling| &cancelling.voters);
            let applies_with = match mine {
                true => &mut held,
                false if self.have_my_votes(voters) => continue,
                false if self.passes_with_mine(voters) => &mut passing,
                false => &mut counted,
            };
            applies_with.push(landing);
        }
        let holds_the_last = held.iter().any(|landing| landing.app == id);
        let mut frames = vec![(counted, Way::Vote), (passing, Way::Vote)];
        let at = match holds_the_last {
            true => frames.len(),
            false => 0,
        };
        frames.insert(at, (held, Way::Held));
        let sends = frames.into_iter().find(|(cancels, _)| !cancels.is_empty());
        let Some((cancels, way)) = sends else {
            return Vec::new();
        };
        let at_once = match self.bulks {
            true => cancels.len(),
            false => 1,
        };
        let cancel = |landing: &Landing| Op::Cancel {
            height: landing.at,
            program: landing.app.clone(),
        };
        cancels
            .into_iter()
            .take(at_once)
            .map(|landing| (cancel(landing), way))
            .collect()
    }

    fn filled_by(&self, role: &str, set: &Set) -> Option<String> {
        let filled = self
            .roles
            .iter()
            .find(|(name, _)| name == role)
            .map(|(_, program)| program.clone());
        filled.or_else(|| {
            set.keys()
                .map(|at| &self.offered[*at])
                .find(|app| app.roles.iter().any(|named| named == role))
                .map(|app| app.id.clone())
        })
    }

    fn code_beside(&self, id: &str, set: &Set) -> Option<&str> {
        let updated = set
            .keys()
            .map(|at| &self.offered[*at])
            .find(|app| app.id == id)
            .map(|app| app.code.as_str());
        updated.or_else(|| self.code(id))
    }

    fn lacks(&self, need: &Offered) -> bool {
        schedule_view::lacks(need, self.code(&need.id).is_some(), &self.roles)
    }

    fn joining(&self, set: &Set, found: &[Found], unfit: &Unfit) -> BTreeSet<usize> {
        let needed = |app: &Offered| {
            self.lacks(app)
                && set
                    .keys()
                    .any(|at| self.offered[*at].needs.contains(&app.id))
        };
        let called = |app: &Offered| {
            self.differs(app)
                && found
                    .iter()
                    .any(|found| found.callee.as_ref() == Some(&app.id))
        };
        self.offered
            .iter()
            .enumerate()
            .filter(|(at, app)| !set.contains_key(at) && !unfit.contains_key(&app.id))
            .filter(|(_, app)| needed(app) || called(app))
            .map(|(at, _)| at)
            .collect()
    }

    pub async fn whose(&self, host: &Host, reader: &Reader, app: &Offered) -> Result<Whose, Error> {
        if let Some(refusal) = &self.unread {
            return Err(refusal.clone());
        }
        let voice = !self.voices.is_empty();
        if self.by_vote(&app.id).is_some() {
            return Ok(match voice {
                true => Whose::By(Way::Vote),
                false => Whose::NotYours,
            });
        }
        let publishes = matches!(self.change(app), Some(Change::Publish { .. }));
        schedule_view::whose(host, reader, voice, &app.id, publishes).await
    }
}

type Set = BTreeMap<usize, Whose>;

pub async fn check(
    host: &Host,
    reader: &Reader,
    pack: &Pack,
    asked: Asked,
) -> Result<Checked, Error> {
    let mut judge = Judge {
        pack,
        reader,
        codes: Codes {
            host,
            put: BTreeSet::new(),
            read: BTreeMap::new(),
        },
        unfit: Unfit::new(),
    };
    let waits = |id: &String| Some((id.clone(), pack.goes_after(id)?.to_owned()));
    let mut later: BTreeMap<String, String> = asked.ids().iter().filter_map(waits).collect();
    let now = asked.ids().iter();
    let now = now.filter(|id| !later.contains_key(*id));
    let first = later.values().filter(|id| pack.runs_another(id));
    let now: Vec<String> = now.chain(first).cloned().collect();
    let mut goes = judge.fitting(&now).await?;
    let new: Vec<usize> = goes
        .keys()
        .filter(|at| pack.names_something_new(&pack.offered[**at]))
        .copied()
        .collect();
    let programs_goes_first = !new.is_empty() && pack.runs_another(programs_contract::PROGRAM);
    if programs_goes_first {
        let alone = now.iter().filter(|id| pack.stands_alone(id)).cloned();
        let programs = programs_contract::PROGRAM.to_owned();
        let first: Vec<String> = alone.chain([programs]).collect();
        let first = judge.fitting(&first).await?;
        if judge.unfit.contains_key(programs_contract::PROGRAM) {
            for at in new {
                judge.waits_for_ever(&pack.offered[at].id, programs_contract::PROGRAM);
            }
            goes = judge.fitting(&now).await?;
        } else {
            let after = goes.keys().filter(|at| !first.contains_key(*at));
            let after = after.map(|at| pack.offered[*at].id.clone());
            let after = after.filter(|id| !pack.stands_alone(id));
            later.extend(after.map(|app| (app, programs_contract::PROGRAM.to_owned())));
            goes = first;
        }
    }
    later.retain(|app, first| {
        let goes_first = !judge.unfit.contains_key(&*first);
        if !goes_first {
            judge.waits_for_ever(app, first);
        }
        !judge.unfit.contains_key(app)
    });
    let apps: Vec<(String, Whose)> = goes
        .into_iter()
        .map(|(at, whose)| (pack.offered[at].id.clone(), whose))
        .collect();
    let brings = apps
        .iter()
        .filter(|(id, whose)| *whose == Whose::By(Way::Vote) && !pack.is_brought(id))
        .filter_map(|(id, _)| pack.by_vote(id))
        .flat_map(ByVote::binaries)
        .collect();
    Ok(Checked {
        asked,
        over: pack.beside(&apps),
        allows: nodes::lacking(host, pack.new_codes(&apps)).await?,
        apps,
        later,
        unfit: judge.unfit,
        brings,
    })
}

struct Judge<'a> {
    pack: &'a Pack,
    reader: &'a Reader,
    codes: Codes<'a>,
    unfit: Unfit,
}

struct Together {
    apps: Set,
    found: Vec<Found>,
}

const NEEDS_THE_CORE: &str =
    "it needs newer Network software than this network runs, so update that first";

struct Found {
    app: String,
    callee: Option<String>,
    why: String,
}

impl Judge<'_> {
    /// What of `asked` fits, with what it cannot go without. An app that does not fit is left out
    /// with everything that needs it, and the rest is judged again without it.
    async fn fitting(&mut self, asked: &[String]) -> Result<Set, Error> {
        loop {
            let together = self.together(asked).await?;
            if together.found.is_empty() {
                return Ok(together.apps);
            }
            for found in together.found {
                self.unfit.entry(found.app).or_default().push(found.why);
            }
        }
    }

    fn waits_for_ever(&mut self, app: &str, first: &str) {
        let title = |id: &str| self.pack.title(id).to_owned();
        let why = format!(
            "{}: it goes after {}, which does not fit",
            title(app),
            title(first)
        );
        self.unfit.entry(app.to_owned()).or_default().push(why);
    }

    async fn together(&mut self, asked: &[String]) -> Result<Together, Error> {
        let pack = self.pack;
        let mut set = Set::new();
        let mut joining: BTreeSet<usize> = pack
            .offered
            .iter()
            .enumerate()
            .filter(|(_, app)| asked.contains(&app.id) && pack.differs(app))
            .filter(|(_, app)| !self.unfit.contains_key(&app.id))
            .map(|(at, _)| at)
            .collect();
        let mut found = Vec::new();
        while !joining.is_empty() {
            self.codes.put(pack, &joining).await?;
            for at in joining {
                let whose = pack.whose(self.codes.host, self.reader, &pack.offered[at]);
                set.insert(at, whose.await?);
            }
            let changes = set.iter_mut();
            let changes = changes.filter(|(at, _)| !pack.stands_alone(&pack.offered[**at].id));
            all_by_the_vote_one_needs(changes.map(|(_, whose)| whose).collect());
            found = judged(&mut self.codes, pack, &set, &self.unfit).await;
            joining = pack.joining(&set, &found, &self.unfit);
        }
        let old_page = set.iter().find(|(at, _)| old_page::is(&pack.offered[**at]));
        if let Some((at, whose)) = old_page.map(|(at, whose)| (*at, *whose)) {
            let others = set.iter();
            let others = others.filter(|(at, _)| !pack.stands_alone(&pack.offered[**at].id));
            let others: Vec<Whose> = others.map(|(_, whose)| *whose).collect();
            let goes = goes_beside(whose, &others);
            set.remove(&at);
            set.extend(goes.map(|whose| (at, whose)));
        }
        Ok(Together { apps: set, found })
    }
}

pub fn code_to_put(app: &Offered) -> NewBlob {
    let kind = match web_app::is(app) {
        true => web_app::KIND,
        false => programs_contract::CODE_KIND,
    };
    offered(kind, app.code.clone(), app.code_len)
}

pub fn core_to_put(binary: String) -> NewBlob {
    offered(CORE, binary, 0)
}

fn offered(kind: &str, blob: String, len: u64) -> NewBlob {
    NewBlob {
        kind: kind.to_owned(),
        body: BlobBody::Offered { blob, len },
    }
}

struct Codes<'a> {
    host: &'a Host,
    put: BTreeSet<usize>,
    read: BTreeMap<(String, &'static str), judge::Read>,
}

impl Codes<'_> {
    async fn put(&mut self, pack: &Pack, apps: &BTreeSet<usize>) -> Result<(), Error> {
        let is_the_packs = |at: &usize| {
            let app = &pack.offered[*at];
            !app.code.is_empty() && !pack.is_brought(&app.id)
        };
        let unput = apps.difference(&self.put).copied().filter(is_the_packs);
        let unput: BTreeSet<usize> = unput.collect();
        if unput.is_empty() {
            return Ok(());
        }
        let blobs = unput.iter().map(|at| code_to_put(&pack.offered[*at]));
        let blobs = blobs.collect();
        self.host.put(PutBlobs { blobs }).await?;
        self.put.extend(unput);
        Ok(())
    }

    async fn section(&mut self, code: &str, name: &'static str) -> judge::Read {
        let key = (code.to_owned(), name);
        if let Some(read) = self.read.get(&key) {
            return read.clone();
        }
        let asked = SectionAsk {
            id: code.to_owned(),
            name: name.to_owned(),
        };
        let read = match self.host.ask::<BlobSection>(asked).await {
            Ok(Some(held)) => Ok(held.section),
            Ok(None) => Err(format!("this node holds no code {code}")),
            Err(refusal) => Err(design::sentence(&refusal)),
        };
        self.read.insert(key, read.clone());
        read
    }
}

fn is_named_otherwise(uses: &str, id: &str, runs: &Offered) -> String {
    let here = &runs.id;
    format!(
        "it {uses} {id}, which this network runs as {here}, so it waits until both names are the same"
    )
}

async fn judged(codes: &mut Codes<'_>, pack: &Pack, set: &Set, unfit: &Unfit) -> Vec<Found> {
    let mut found = Vec::new();
    let each = set.iter().map(|(at, whose)| (&pack.offered[*at], *whose));
    for (app, whose) in each.filter(|(app, _)| !pack.stands_alone(&app.id)) {
        let mut says = |callee: Option<&str>, why: String| {
            found.push(Found {
                app: app.id.clone(),
                callee: callee.map(str::to_owned),
                why: format!("{}: {why}", app.title),
            });
        };
        if schedule_view::code_of(&app.code).is_none() {
            says(None, "the node's catalog names no code for it".to_owned());
            continue;
        }
        let lacks = |need: &&String| {
            let missing = pack.offer(need).is_some_and(|need| pack.lacks(need));
            missing && unfit.contains_key(*need)
        };
        let left_out: Vec<&String> = app.needs.iter().filter(lacks).collect();
        for need in &left_out {
            says(None, format!("it needs {need}, which does not fit"));
        }
        if app.view {
            let otherwise = |need: &String| Some((need.clone(), pack.runs_otherwise_named(need)?));
            for (need, runs) in app.needs.iter().filter_map(otherwise) {
                says(None, is_named_otherwise("needs", &need, runs));
            }
            continue;
        }
        let since = codes.section(&app.code, since::SECTION).await;
        match judge::since(since, "the new code") {
            Ok(since) if since > Some(pack.protocol) => {
                says(None, NEEDS_THE_CORE.to_owned());
                continue;
            }
            Ok(_) => {}
            Err(why) => {
                says(None, why);
                continue;
            }
        }
        if let Some(replaced) = pack.replaced(&app.id, whose) {
            let was = codes.section(replaced, SECTION).await;
            let is = codes.section(&app.code, SECTION).await;
            if let Some(why) = judge::breaks(was, is, "the new code") {
                says(None, why);
            }
        }
        let called = codes.section(&app.code, CALLS_SECTION).await;
        let calls = match judge::calls(called, "the new code") {
            Ok(calls) => calls,
            Err(why) => {
                says(None, why);
                continue;
            }
        };
        let stated = codes.section(&app.code, requires::SECTION).await;
        let needs = match judge::needs(stated, "the new code") {
            Ok(needs) => needs,
            Err(why) => {
                says(None, why);
                continue;
            }
        };
        let absent = |id: &String| pack.code_beside(id, set).is_none();
        let by_id = needs.iter().flat_map(|needs| &needs.programs);
        let lacks_one = by_id.into_iter().any(absent);
        for (named, built_against) in &calls {
            let stops = judge::stops(named, needs.as_ref(), lacks_one);
            let callee = judge::callee(named, |role| pack.filled_by(role, set));
            let beside = callee.as_ref().ok();
            let beside = beside.and_then(|callee| pack.code_beside(callee, set));
            let runs = match beside {
                Some(code) => Some(codes.section(code, SECTION).await),
                None => None,
            };
            let named = callee.as_ref().ok();
            let otherwise = named.and_then(|callee| pack.runs_otherwise_named(callee));
            let is_left_out = named.is_some_and(|callee| left_out.contains(&callee));
            let reaches = stops || beside.is_some() || otherwise.is_some();
            let judged = !is_left_out && reaches;
            let met = match (callee, otherwise) {
                (Ok(callee), Some(runs)) => {
                    let why = is_named_otherwise("calls", &callee, runs);
                    Some((callee, why))
                }
                (Ok(callee), None) => {
                    judge::meets(&callee, built_against, runs).map(|why| (callee, why))
                }
                (Err(why), _) => Some((String::new(), why)),
            };
            if let Some((callee, why)) = met.filter(|_| judged) {
                says(beside.map(|_| callee.as_str()), why);
            }
        }
    }
    found
}

pub async fn read(
    host: &Host,
    reader: &Reader,
    roster: Roster,
    offers: Offers,
) -> Result<Pack, Error> {
    let Roster {
        height,
        mut runs,
        renames,
        roles,
    } = roster;
    let Offers {
        apps: offered,
        newest,
        brought,
    } = offers;
    let voices = schedule_view::voices(host, reader).await?;
    let protocol = schedule_view::protocol(host).await?;
    let mut offered = old_page::replaced(offered, &runs);
    let mut by_vote = Vec::new();
    let web = offered.iter().find(|app| web_app::is(app));
    let served = match web {
        Some(app) => web_app::served(host).await?.map(|served| (app, served)),
        None => None,
    };
    if let Some((app, served)) = served {
        let goes = (served.code != app.code).then(|| Goes::Web(app.code.clone()));
        by_vote.push(ByVote::new(web_app::ID, goes));
        runs.insert(web_app::ID.to_owned(), served);
    }
    let core = match &newest {
        Some(newest) => core_row::read(host, height, &protocol, &voices, newest).await?,
        None => None,
    };
    let (core, item) = core.unzip();
    if let Some(item) = item {
        by_vote.push(item);
        runs.insert(core_row::ID.to_owned(), Runs::default());
    }
    offered.retain(|app| {
        let goes_by_vote = [web_app::ID, core_row::ID].contains(&app.id.as_str());
        !goes_by_vote || by_vote.iter().any(|item| item.id == app.id)
    });
    let (offered, names_in_the_pack) = names::as_run_here(offered, &runs, &renames);
    let pending = host
        .query_all(|after| programs_contract::ask::Scheduled {
            page: programs_contract::PageRequest {
                after,
                ..programs_contract::PageRequest::every()
            },
        })
        .await?;
    let landing = pending
        .into_iter()
        .filter_map(|pending| {
            let (app, code) = becomes(&pending.change)?;
            Some(Landing {
                app,
                code,
                at: pending.height,
                by: pending.by,
            })
        })
        .collect();
    let Votes {
        needed,
        gathering,
        cancelling,
    } = votes(host, &mut by_vote).await?;
    Ok(Pack {
        height,
        clock: BlockClock::read(host).await?,
        offered,
        names_in_the_pack,
        runs,
        roles,
        landing,
        gathering,
        cancelling,
        needed,
        voices,
        bulks: protocol.bulks(height),
        protocol: protocol.in_force(height).unwrap_or(abi::began::FIRST),
        by_vote,
        newest,
        core,
        brought,
        unread: None,
    })
}

#[derive(Default)]
struct Votes {
    needed: u64,
    gathering: Vec<Gathering>,
    cancelling: Vec<Cancelling>,
}

async fn votes(host: &Host, by_vote: &mut [ByVote]) -> Result<Votes, Error> {
    let (needed, motions) = schedule_view::motions(host).await?;
    let mut votes = Votes {
        needed,
        ..Votes::default()
    };
    for pending in motions {
        let taken = by_vote.iter_mut().any(|item| item.takes(&pending));
        if !taken {
            votes.add(pending);
        }
    }
    Ok(votes)
}

impl Votes {
    fn add(&mut self, waiting: valset_contract::Waiting) {
        let Some(Motion::Role { role, op }) = waiting.motion.read() else {
            return;
        };
        if role != abi::role::PROGRAMS {
            return;
        }
        match abi::decode::<Op>(&op) {
            Ok(Op::ScheduleOver { scheduled, .. }) => {
                let gathering = gathers(&scheduled, op, waiting.voters);
                self.gathering.extend(gathering);
            }
            Ok(Op::Cancel { height, program }) => self.cancelling.push(Cancelling {
                app: program,
                at: height,
                voters: waiting.voters,
            }),
            _ => {}
        }
    }
}

fn becomes(change: &Change) -> Option<(String, String)> {
    if old_page::is_removed_by(change) {
        return Some((old_page::ID.to_owned(), String::new()));
    }
    let code = schedule_view::code_id(&change.code()?);
    Some((change.lands()?.to_owned(), code))
}

fn gathers(scheduled: &Scheduled, op: Vec<u8>, voters: Vec<Vec<u8>>) -> Option<Gathering> {
    let (app, code) = becomes(&scheduled.change)?;
    Some(Gathering {
        app,
        code,
        at: scheduled.height,
        op,
        voters,
    })
}
