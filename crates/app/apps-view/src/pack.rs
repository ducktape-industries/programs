//! What this node's pack offers beside what the network runs: which apps update together, which wait
//! for the pack's programs, whether they fit what the network then runs, and what is left to send for
//! them to land at one block (README).
use std::collections::{BTreeMap, BTreeSet};

use abi::BlobId;
use hosting_view::Row;
use program::requires;
use program::schema::{CALLS_SECTION, SECTION, judge};
use programs_contract::{Change, NOTICE, Op, Scheduled};
use schedule_view::{Reader, Undone, VOTE_FLOOR, Way, Whose};
use serde::{Deserialize, Serialize};
use valset_contract::Motion;
use view::methods::catalog::{CatalogCode, CatalogPut, Offered};
use view::methods::{BlobSection, OpCatalogPut, SectionAsk};
use view::prelude::*;

use crate::clock::{self, Clock};
use crate::{names, nodes, old_page, web_app};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    pub clock: Clock,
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
    pub web_voters: Vec<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    NotOffered,
    OtherwiseNamed,
    Same,
    Differs,
    Gathering { votes: u64, needed: u64 },
    Lands(u64),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub asked: Vec<String>,
    pub apps: Vec<(String, Whose)>,
    pub after_programs: Vec<String>,
    pub breaks: Vec<String>,
    pub over: BTreeMap<String, String>,
    pub allows: BTreeMap<String, Row>,
}

impl Checked {
    pub fn covers(&self, id: &str) -> bool {
        self.apps.iter().any(|(app, _)| app == id) || self.goes_after_programs(id)
    }

    pub fn goes_after_programs(&self, id: &str) -> bool {
        self.after_programs.iter().any(|app| app == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Nothing,
    NotYours(Vec<String>),
    NeedsBulk(usize),
    Votes(u64),
    WebAppVoted,
    VoteWebApp(BlobId),
    Send {
        steps: Vec<(Op, Way)>,
        at: u64,
        web: Option<BlobId>,
    },
}

impl Next {
    pub fn sends(&self) -> Vec<&str> {
        let (steps, web) = match self {
            Next::Send { steps, web, .. } => (steps.as_slice(), web.is_some()),
            Next::VoteWebApp(_) => (&[][..], true),
            _ => (&[][..], false),
        };
        let apps = steps.iter().filter_map(|(op, _)| app_of(op));
        apps.chain(web.then_some(web_app::ID)).collect()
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

fn stands_alone(app: &str) -> bool {
    [web_app::ID, old_page::ID].contains(&app)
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

    pub fn differs(&self, app: &Offered) -> bool {
        let is_the_packs_to_change = !self.names_in_the_pack.contains_key(&app.id);
        is_the_packs_to_change && self.code(&app.id) != Some(app.code.as_str())
    }

    fn votes_for(&self, app: &Offered, at: u64) -> Option<&Gathering> {
        let op = abi::encode(&self.op(app, at, Way::Vote)?);
        self.gathering.iter().find(|gathering| gathering.op == op)
    }

    pub fn votes_at(&self, id: &str, at: u64) -> Option<u64> {
        let gathering = self.votes_for(self.offer(id)?, at)?;
        Some(gathering.voters.len() as u64)
    }

    pub fn web_votes(&self) -> Option<u64> {
        let votes = self.web_voters.len() as u64;
        (votes > 0).then_some(votes)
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
        if web_app::is(app) {
            return Some(self.web_voters.as_slice()).filter(|voters| !voters.is_empty());
        }
        let gathering = self.gathers(app)?;
        Some(&gathering.voters)
    }

    pub fn stands(&self, id: &str) -> Stands {
        let Some(app) = self.offer(id) else {
            return Stands::NotOffered;
        };
        if self.names_in_the_pack.contains_key(id) {
            return Stands::OtherwiseNamed;
        }
        let lands = self
            .landing
            .iter()
            .find(|landing| landing.app == id && landing.code == app.code);
        if let Some(landing) = lands {
            return Stands::Lands(landing.at);
        }
        if !self.differs(app) {
            return Stands::Same;
        }
        match self.voters(app) {
            Some(voters) => Stands::Gathering {
                votes: voters.len() as u64,
                needed: self.needed,
            },
            None => Stands::Differs,
        }
    }

    pub fn is_moving(&self, id: &str) -> bool {
        let stands = self.stands(id);
        matches!(stands, Stands::Lands(_) | Stands::Gathering { .. })
    }

    fn ours(&self) -> impl Iterator<Item = &Landing> {
        let ours = move |landing: &&Landing| {
            let is_the_packs = self.offers(&landing.app, &landing.code);
            is_the_packs && !self.is_releases(&landing.app)
        };
        self.landing.iter().filter(ours)
    }

    pub fn is_releases(&self, app: &str) -> bool {
        let runs_release = self.runs.contains_key(release_contract::PROGRAM);
        runs_release && self.is_an_update(app)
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
        let is_checked = |app: &Offered| {
            let goes_first = |checked: &Checked| {
                app.id == programs_contract::PROGRAM && !checked.after_programs.is_empty()
            };
            checked.is_some_and(|checked| checked.covers(&app.id) || goes_first(checked))
        };
        let offered = self.offered.iter();
        offered
            .filter(|app| moves.contains(app.id.as_str()) || is_checked(app))
            .collect()
    }

    pub fn next_block(&self) -> Option<u64> {
        let landing = self.landing.iter().map(|landing| landing.at);
        let gathering = self.gathering.iter().map(|gathering| gathering.at);
        landing
            .chain(gathering)
            .filter(|at| *at > self.height)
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
            return schedule_view::adds(app);
        };
        if app.view {
            return schedule_view::adds(app);
        }
        let entry = programs_contract::Entry {
            program: app.id.clone(),
            code: schedule_view::code_of(&app.code)?,
            params: runs.params.clone(),
        };
        let filled = |role: &String| self.roles.iter().any(|(name, _)| name == role);
        let unfilled: Vec<String> = app
            .roles
            .iter()
            .filter(|role| !filled(role))
            .cloned()
            .collect();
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

    fn another_programs_judges(&self) -> bool {
        let runs = self.runs.get(programs_contract::PROGRAM);
        let offered = self.offer(programs_contract::PROGRAM);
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
            .filter(|(id, _)| *id != web_app::ID)
            .map(|(id, runs)| (id.clone(), runs.code.clone()));
        let landing = others
            .into_iter()
            .map(|landing| (landing.app.clone(), landing.code.clone()));
        runs.chain(landing).collect()
    }

    pub fn still_judged(&self, checked: &Checked) -> bool {
        let still_waits = checked.after_programs.is_empty() || self.another_programs_judges();
        still_waits && self.beside(&checked.apps) == checked.over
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
        let left = self.ways(checked).into_iter();
        let (web, left): (Vec<_>, Vec<_>) = left.partition(|(app, _)| web_app::is(app));
        let web = web.first();
        let left = match self.bulks {
            true => left,
            false => self.goes_apart(left),
        };
        let web_vote = web.and_then(|(app, whose)| match whose {
            Whose::By(_) if !self.voted(app) => schedule_view::code_of(&app.code),
            _ => None,
        });
        let Some(&(_, first)) = left.first() else {
            return match (web, web_vote) {
                (_, Some(archive)) => Next::VoteWebApp(archive),
                (Some((_, Whose::By(_))), None) => Next::WebAppVoted,
                (Some((app, _)), None) => Next::NotYours(vec![app.id.clone()]),
                (None, None) => Next::Nothing,
            };
        };
        let others: Vec<String> = left
            .iter()
            .filter(|(_, whose)| !matches!(whose, Whose::By(_)))
            .map(|(app, _)| app.id.clone())
            .collect();
        if !others.is_empty() {
            return Next::NotYours(others);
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
            return web_vote.map_or(Next::Votes(at), Next::VoteWebApp);
        }
        let web = web_vote.filter(|_| self.bulks);
        Next::Send { steps, at, web }
    }

    pub fn is_all_that_was_asked(&self, checked: &Checked) -> bool {
        let joined = |(id, _): &(String, Whose)| !checked.asked.contains(id);
        let says_more = [
            checked.apps.iter().any(joined),
            !checked.after_programs.is_empty(),
            !checked.breaks.is_empty(),
            self.asks_with(checked).is_some(),
        ];
        let sends = matches!(self.next(checked), Next::Send { .. } | Next::VoteWebApp(_));
        sends && !says_more.contains(&true)
    }

    pub fn asks_with<'a>(&self, checked: &'a Checked) -> Option<&'a BTreeMap<String, Row>> {
        let fits = checked.breaks.is_empty();
        let next = self.next(checked);
        let sends = next.sends();
        let sends_one = checked
            .allows
            .keys()
            .any(|app| sends.contains(&app.as_str()));
        (fits && sends_one).then_some(&checked.allows)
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

    fn filled_by(&self, role: &str, set: &BTreeMap<usize, Whose>) -> Option<String> {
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

    fn code_beside(&self, id: &str, set: &BTreeMap<usize, Whose>) -> Option<&str> {
        let updated = set
            .keys()
            .map(|at| &self.offered[*at])
            .find(|app| app.id == id)
            .map(|app| app.code.as_str());
        updated.or_else(|| self.code(id))
    }

    fn joining(&self, set: &BTreeMap<usize, Whose>, found: &[Found]) -> BTreeSet<usize> {
        let needed = |app: &Offered| {
            self.code(&app.id).is_none()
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
            .filter(|(at, _)| !set.contains_key(at))
            .filter(|(_, app)| needed(app) || called(app))
            .map(|(at, _)| at)
            .collect()
    }

    pub async fn whose(&self, host: &Host, reader: &Reader, app: &Offered) -> Result<Whose, Error> {
        let voice = !self.voices.is_empty();
        if web_app::is(app) {
            return Ok(match voice {
                true => Whose::By(Way::Vote),
                false => Whose::NotYours,
            });
        }
        let publishes = matches!(self.change(app), Some(Change::Publish { .. }));
        schedule_view::whose(host, reader, voice, &app.id, publishes).await
    }
}

pub async fn check(
    host: &Host,
    reader: &Reader,
    pack: &Pack,
    asked: &[String],
) -> Result<Checked, Error> {
    let mut codes = Codes {
        host,
        put: BTreeSet::new(),
        read: BTreeMap::new(),
    };
    let whole = together(&mut codes, reader, pack, asked).await?;
    let names_something_new = whole
        .apps
        .keys()
        .any(|at| pack.names_something_new(&pack.offered[*at]));
    let programs_goes_first =
        whole.found.is_empty() && names_something_new && pack.another_programs_judges();
    let (goes, after_programs) = match programs_goes_first {
        true => {
            let alone = asked.iter().filter(|id| stands_alone(id)).cloned();
            let programs = programs_contract::PROGRAM.to_owned();
            let first: Vec<String> = alone.chain([programs]).collect();
            let first = together(&mut codes, reader, pack, &first).await?;
            let after = whole
                .apps
                .into_keys()
                .filter(|at| !first.apps.contains_key(at))
                .map(|at| pack.offered[at].id.clone())
                .filter(|id| !stands_alone(id))
                .collect();
            (first, after)
        }
        false => (whole, Vec::new()),
    };
    let apps: Vec<(String, Whose)> = goes
        .apps
        .into_iter()
        .map(|(at, whose)| (pack.offered[at].id.clone(), whose))
        .collect();
    Ok(Checked {
        asked: asked.to_vec(),
        over: pack.beside(&apps),
        allows: nodes::lacking(host, pack.new_codes(&apps)).await?,
        apps,
        after_programs,
        breaks: goes.found.into_iter().map(|found| found.why).collect(),
    })
}

struct Together {
    apps: BTreeMap<usize, Whose>,
    found: Vec<Found>,
}

async fn together(
    codes: &mut Codes<'_>,
    reader: &Reader,
    pack: &Pack,
    asked: &[String],
) -> Result<Together, Error> {
    let mut set = BTreeMap::new();
    let mut joining: BTreeSet<usize> = pack
        .offered
        .iter()
        .enumerate()
        .filter(|(_, app)| asked.contains(&app.id) && pack.differs(app))
        .map(|(at, _)| at)
        .collect();
    let mut found = Vec::new();
    while !joining.is_empty() {
        codes.put(pack, &joining).await?;
        for at in joining {
            let whose = pack.whose(codes.host, reader, &pack.offered[at]).await?;
            set.insert(at, whose);
        }
        let changes = set.iter_mut();
        let changes = changes.filter(|(at, _)| !stands_alone(&pack.offered[**at].id));
        all_by_the_vote_one_needs(changes.map(|(_, whose)| whose).collect());
        found = judged(codes, pack, &set).await;
        joining = pack.joining(&set, &found);
    }
    let old_page = set.iter().find(|(at, _)| old_page::is(&pack.offered[**at]));
    if let Some((at, whose)) = old_page.map(|(at, whose)| (*at, *whose)) {
        let others = set.iter();
        let others = others.filter(|(at, _)| !stands_alone(&pack.offered[**at].id));
        let others: Vec<Whose> = others.map(|(_, whose)| *whose).collect();
        let goes = goes_beside(whose, &others);
        set.remove(&at);
        set.extend(goes.map(|whose| (at, whose)));
    }
    Ok(Together { apps: set, found })
}

struct Found {
    callee: Option<String>,
    why: String,
}

pub fn code_to_put(app: &Offered) -> CatalogCode {
    CatalogCode {
        code: app.code.clone(),
        len: app.code_len,
    }
}

struct Codes<'a> {
    host: &'a Host,
    put: BTreeSet<usize>,
    read: BTreeMap<(String, &'static str), judge::Read>,
}

impl Codes<'_> {
    async fn put(&mut self, pack: &Pack, apps: &BTreeSet<usize>) -> Result<(), Error> {
        let has_code = |at: &usize| !old_page::is(&pack.offered[*at]);
        let unput = apps.difference(&self.put).copied().filter(has_code);
        let unput: BTreeSet<usize> = unput.collect();
        if unput.is_empty() {
            return Ok(());
        }
        let codes = unput.iter().map(|at| code_to_put(&pack.offered[*at]));
        let codes = codes.collect();
        self.host.ask::<OpCatalogPut>(CatalogPut { codes }).await?;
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

async fn judged(codes: &mut Codes<'_>, pack: &Pack, set: &BTreeMap<usize, Whose>) -> Vec<Found> {
    let mut found = Vec::new();
    let each = set.iter().map(|(at, whose)| (&pack.offered[*at], *whose));
    for (app, whose) in each.filter(|(app, _)| !old_page::is(app)) {
        let mut says = |callee: Option<&str>, why: String| {
            found.push(Found {
                callee: callee.map(str::to_owned),
                why: format!("{}: {why}", app.title),
            });
        };
        if schedule_view::code_of(&app.code).is_none() {
            says(None, "the node's catalog names no code for it".to_owned());
            continue;
        }
        if app.view {
            let otherwise = |need: &String| Some((need.clone(), pack.runs_otherwise_named(need)?));
            for (need, runs) in app.needs.iter().filter_map(otherwise) {
                says(None, is_named_otherwise("needs", &need, runs));
            }
            continue;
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
        let lacks_one = needs.iter().flatten().any(absent);
        for (named, built_against) in &calls {
            let stops = judge::stops(named, needs.as_deref(), lacks_one);
            let callee = judge::callee(named, |role| pack.filled_by(role, set));
            let beside = callee.as_ref().ok();
            let beside = beside.and_then(|callee| pack.code_beside(callee, set));
            let runs = match beside {
                Some(code) => Some(codes.section(code, SECTION).await),
                None => None,
            };
            let named = callee.as_deref().ok();
            let otherwise = named.and_then(|callee| pack.runs_otherwise_named(callee));
            let judged = stops | beside.is_some() | otherwise.is_some();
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
    height: u64,
    offered: Vec<Offered>,
    mut runs: BTreeMap<String, Runs>,
    renames: &BTreeMap<String, String>,
) -> Result<Pack, Error> {
    let offered = old_page::replaced(offered, &runs);
    let web = offered.iter().find(|app| web_app::is(app));
    let served = match web {
        Some(_) => web_app::served(host).await?,
        None => None,
    };
    let votable = web.filter(|_| served.is_some());
    let archive = votable.and_then(|app| schedule_view::code_of(&app.code));
    let offered = offered
        .iter()
        .filter(|app| served.is_some() || !web_app::is(app))
        .cloned()
        .collect();
    runs.extend(served.map(|served| (web_app::ID.to_owned(), served)));
    let (offered, names_in_the_pack) = names::as_run_here(offered, &runs, renames);
    let roles = host.query(programs_contract::ask::Roles).await?;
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
        .filter(|pending| pending.height > height)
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
        web_voters,
    } = votes(host, archive).await?;
    Ok(Pack {
        height,
        clock: clock::read(host).await?,
        offered,
        names_in_the_pack,
        runs,
        roles: roles
            .iter()
            .map(|(role, program)| (role.to_owned(), program.clone()))
            .collect(),
        landing,
        gathering,
        cancelling,
        needed,
        voices: schedule_view::voices(host, reader).await?,
        bulks: schedule_view::bulks(host, height).await?,
        web_voters,
    })
}

#[derive(Default)]
struct Votes {
    needed: u64,
    gathering: Vec<Gathering>,
    cancelling: Vec<Cancelling>,
    web_voters: Vec<Vec<u8>>,
}

async fn votes(host: &Host, web: Option<BlobId>) -> Result<Votes, Error> {
    let (needed, motions) = motions(host, web.is_some()).await?;
    let mut votes = Votes {
        needed,
        ..Votes::default()
    };
    for pending in motions {
        votes.add(pending, web);
    }
    Ok(votes)
}

pub async fn motions(
    host: &Host,
    with_the_web_app: bool,
) -> Result<(u64, Vec<valset_contract::Pending>), Error> {
    let (mut motions, mut after) = (Vec::new(), None);
    loop {
        let page = valset_contract::PageRequest {
            after,
            ..valset_contract::PageRequest::every()
        };
        let (needed, page) = match with_the_web_app {
            true => host.query(valset_contract::ask::Ballots { page }).await?,
            false => host.query(valset_contract::ask::Motions { page }).await?,
        };
        motions.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok((needed, motions)),
        }
    }
}

impl Votes {
    fn add(&mut self, pending: valset_contract::Pending, web: Option<BlobId>) {
        let (role, op) = match pending.motion {
            Motion::Role { role, op } => (role, op),
            Motion::Web { archive } if Some(archive) == web => {
                self.web_voters = pending.voters;
                return;
            }
            _ => return,
        };
        if role != abi::role::PROGRAMS {
            return;
        }
        match abi::decode::<Op>(&op) {
            Ok(Op::ScheduleOver { scheduled, .. }) => {
                let gathering = gathers(&scheduled, op, pending.voters);
                self.gathering.extend(gathering);
            }
            Ok(Op::Cancel { height, program }) => self.cancelling.push(Cancelling {
                app: program,
                at: height,
                voters: pending.voters,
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
