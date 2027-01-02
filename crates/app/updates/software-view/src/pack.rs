//! What this node's pack offers beside what the network runs: which apps update together, which wait
//! for another's update, which stay behind because they do not fit what the network then runs, and
//! which changes are to come or in a vote (README).
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use abi::version::Version;
use computers_view::Row;
use futures::future::{join_all, try_join_all};
use program::schema::judge::{self, NoWayBack, Reason, Unmet};
use program::schema::{CALLS_SECTION, Callee, SECTION};
use program::{answers, asks, requires, since};
use programs_role::{Came, Change, Course, Op, PageRequest, Step, Which};
use schedule_view::{InForce, Offered, Reader, Whose};
use serde::{Deserialize, Serialize};
use validators_role::{Motion, WebUpdate};
use view::block_clock::BlockClock;
use view::methods::{BlobBody, BlobSection, NewBlob, PutBlobs, SectionAsk};
use view::prelude::*;
use vote_view::open::{self, Vote};
use vote_view::voters::Voters;
use vote_view::who;

use crate::linked::EveryLink;
use crate::own::{Chosen, Providers};
use crate::place::Place;
use crate::puts::Puts;
use crate::shelf::Roster;
use crate::tried::{self, Tried};
use crate::ui::joined;
use crate::web_app::Web;
use crate::{names, nodes, old_page, undo, web_app};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Runs {
    pub code: String,
    pub params: Vec<u8>,
    pub before: Option<Before>,
    #[serde(default)]
    pub introduction: Option<names::Introduction>,
    /// Whether it is a screen with no program behind it.
    #[serde(default)]
    pub is_view: bool,
}

/// The code an app ran before its last change of code, when that change landed, and whether it was
/// an undoing, which this code was taken back by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Before {
    pub code: String,
    pub time: u64,
    pub undone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landing {
    pub app: String,
    pub code: String,
    pub at: u64,
    pub by: Option<u64>,
    pub after: Vec<String>,
}

/// A change to come that puts no code under `app`: it leaves, gets another name or a hook.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Otherwise {
    pub app: String,
    pub at: u64,
    pub by: Option<u64>,
    pub does: String,
    #[serde(default)]
    pub leaves: bool,
}

/// A change to come, as whoever would take it back names it. `does` is said where it brings no code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Coming<'a> {
    pub app: &'a str,
    pub at: u64,
    pub by: Option<u64>,
    pub does: Option<&'a str>,
    pub leaves: bool,
}

/// An open vote, by the codes it would put under names here, the names it would take off and the changes
/// to come it would cancel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voted {
    pub vote: Vote,
    brings: BTreeSet<(String, String)>,
    cancels: BTreeSet<(String, u64)>,
    #[serde(default)]
    removes: BTreeSet<String>,
}

/// The next step in taking a change back: the reader's own are cancelled by them, and the others' by
/// the validators.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TakeBack {
    Own(Vec<Op>),
    Asks(Vec<Op>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pack {
    /// The block all of it stands at: it is read before the rest, which is at least as new.
    pub clock: BlockClock,
    pub offered: Vec<Offered>,
    pub names_in_the_pack: BTreeMap<String, String>,
    pub runs: BTreeMap<String, Runs>,
    pub roles: Vec<(String, String)>,
    pub landing: Vec<Landing>,
    pub tried: BTreeMap<String, Tried>,
    pub otherwise: Vec<Otherwise>,
    /// The name of each account that scheduled one of them.
    pub makers: BTreeMap<u64, String>,
    /// The open votes.
    pub votes: Vec<Voted>,
    /// Whom a vote started here asks.
    #[serde(default)]
    pub voters: Voters,
    pub needed: u64,
    pub rules: Option<InForce>,
    pub next_rules_begin: Option<u64>,
    /// Whether apps that need each other change in one block or not at all.
    pub land_as_one: bool,
    /// None where nothing offered is the web app.
    pub web: Option<Web>,
    pub brought: Option<BTreeSet<String>>,
    pub turned_back: BTreeSet<String>,
    /// None where the offers cannot be read.
    #[serde(default)]
    pub providers: Option<Providers>,
    /// The apps this network made itself, each offered above in the code it comes to run.
    #[serde(default)]
    pub own: BTreeSet<String>,
    #[serde(default)]
    pub chosen: Option<Chosen>,
    /// What those of them that do not run yet say of themselves.
    #[serde(default)]
    pub introduced: BTreeMap<String, names::Introduction>,
    /// Why what is scheduled and voted could not be read; nothing is changed while it is not known.
    pub unread: Option<Error>,
}

/// What the page offers beside what runs.
pub struct Offers {
    pub apps: Vec<Offered>,
    pub brought: Option<BTreeSet<String>>,
    pub turned_back: BTreeSet<String>,
    pub providers: Option<Providers>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    NotOffered,
    OtherwiseNamed,
    Same,
    Differs,
    InAVote,
    Lands(u64),
    Unread,
}

pub type Unfit = BTreeMap<String, Vec<Reason>>;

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

    /// The pane the press was made in: what was judged is shown and started nowhere else.
    pub fn place(&self) -> Place {
        match self {
            Self::App(id) => Place::App(id.clone()),
            Self::All(_) => Place::All,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    pub asked: Asked,
    pub apps: Vec<String>,
    /// What goes only once another app's update has landed, with that app.
    pub later: BTreeMap<String, String>,
    /// What does not fit, with why. It holds back nothing else.
    pub unfit: Unfit,
    /// What of it waits for rules newer than those that run.
    pub needs_rules: BTreeSet<String>,
    pub over: BTreeMap<String, String>,
    /// The code offered for each app it says anything of.
    pub offered: BTreeMap<String, String>,
    /// Each app that is new here because another's new code split it off, with that one.
    pub split_off: BTreeMap<String, String>,
    pub judged_by: Option<InForce>,
    pub allows: BTreeMap<String, Row>,
    pub after: BTreeMap<String, Vec<String>>,
    pub for_good: BTreeMap<String, NoWayBack>,
    pub every_link: EveryLink,
}

impl Voted {
    pub fn of(vote: Vote) -> Self {
        let (mut brings, mut cancels) = (BTreeSet::new(), BTreeSet::new());
        let mut removes = BTreeSet::new();
        for motion in vote.motions() {
            brings.extend(brought_by(&motion));
            let op = programs_op(&motion);
            let changes = op.iter().flat_map(Op::changes);
            removes.extend(changes.filter_map(taken_off).map(str::to_owned));
            if let Some(Op::Cancel { height, program }) = op {
                cancels.insert((program, height));
            }
        }
        Self {
            vote,
            brings,
            cancels,
            removes,
        }
    }

    /// The names it would put code under.
    pub(crate) fn apps(&self) -> impl Iterator<Item = &String> {
        self.brings.iter().map(|(app, _)| app)
    }

    pub(crate) fn codes_for(&self, id: &str) -> impl Iterator<Item = &str> {
        let brings = self.brings.iter().filter(move |(app, _)| app == id);
        brings.map(|(_, code)| code.as_str())
    }

    fn brings(&self, id: &str, code: &str) -> bool {
        self.codes_for(id).any(|brought| brought == code)
    }

    fn cancels(&self, coming: &Coming) -> bool {
        let mut cancels = self.cancels.iter();
        cancels.any(|(app, at)| (app.as_str(), *at) == (coming.app, coming.at))
    }
}

impl Pack {
    pub fn unplanned(roster: Roster, offers: Offers, refusal: Error) -> Self {
        let Roster {
            runs,
            renames,
            roles,
        } = roster;
        let mut offered = old_page::replaced(offers.apps, &runs);
        offered.retain(|app| !web_app::is(app));
        let (offered, names_in_the_pack) = names::as_run_here(offered, &runs, &renames);
        let mut pack = Self {
            offered,
            names_in_the_pack,
            runs,
            roles,
            brought: offers.brought,
            providers: offers.providers,
            unread: Some(refusal),
            ..Self::default()
        };
        pack.chooses(None);
        pack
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
        let offered = self.offered.iter().filter(|app| !self.is_own(&app.id));
        let offered = offered.cloned();
        let named_back = |app: Offered| match self.names_in_the_pack.get(&app.id) {
            Some(in_the_pack) => Offered {
                id: in_the_pack.clone(),
                ..app
            },
            None => app,
        };
        offered.map(named_back).collect()
    }

    pub fn words<'a>(&'a self, id: &'a str) -> names::Words<'a> {
        let offer = self.offer(id).or_else(|| self.runs_otherwise_named(id));
        let here = offer.map_or(id, |app| app.id.as_str());
        let live = self
            .runs
            .get(here)
            .and_then(|runs| runs.introduction.as_ref());
        let chosen = self.chosen.as_ref().filter(|chosen| chosen.app == here);
        let live = live
            .or_else(|| self.introduced.get(here))
            .or_else(|| chosen?.introduction.as_ref());
        names::words(here, live, offer)
    }

    pub fn title<'a>(&'a self, id: &'a str) -> &'a str {
        self.words(id).title
    }

    fn offers(&self, app: &str, code: &str) -> bool {
        self.offer(app).is_some_and(|offer| offer.code == code)
    }

    pub fn code(&self, id: &str) -> Option<&str> {
        self.code_once_landed(id, |_| true)
    }

    /// What a vote for `id` finds running: it takes the place of a change an account scheduled.
    pub(crate) fn replaced(&self, id: &str) -> Option<&str> {
        self.code_once_landed(id, |landing| landing.by.is_none())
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

    pub fn web(&self, id: &str) -> Option<&Web> {
        self.web.as_ref().filter(|_| id == web_app::ID)
    }

    /// Whether `id` is no program others call, so nothing is judged beside it.
    fn stands_alone(&self, id: &str) -> bool {
        self.web(id).is_some() || id == old_page::ID
    }

    fn before(&self, id: &str) -> Option<&Before> {
        self.runs.get(id)?.before.as_ref()
    }

    pub fn may_go_back(&self, id: &str) -> Option<&Before> {
        let is_known = self.unread.is_none();
        self.before(id).filter(|before| is_known && !before.undone)
    }

    pub fn was_undone(&self, id: &str) -> Option<&Before> {
        self.before(id).filter(|before| before.undone)
    }

    pub fn goes_back(&self, id: &str) -> bool {
        let before = self.may_go_back(id);
        before.is_some_and(|before| self.offers(id, &before.code))
    }

    pub fn turn_back(&mut self, id: &str) {
        let before = self.may_go_back(id).zip(self.runs.get(id));
        let Some((before, runs)) = before else {
            return;
        };
        let (code, view) = (before.code.clone(), runs.is_view);
        let Some(offer) = self.offered.iter_mut().find(|app| app.id == id) else {
            return;
        };
        offer.code = code;
        offer.view = view;
        offer.roles.clear();
        offer.needs.clear();
        self.turned_back.insert(id.to_owned());
    }

    fn goes_back_already(&self) -> Vec<String> {
        let changes = |id: &str, code: &str| {
            let lands = |landing: &Landing| landing.app == id && landing.code == code;
            self.landing.iter().any(lands) || self.votes.iter().any(|vote| vote.brings(id, code))
        };
        let ids = self.runs.keys().filter(|id| {
            let before = self.may_go_back(id);
            before.is_some_and(|before| changes(id, &before.code))
        });
        ids.cloned().collect()
    }

    fn is_the_version_before(&self, app: &Offered) -> bool {
        let before = self.before(&app.id);
        let before = before.filter(|before| before.code == app.code && !self.is_own(&app.id));
        before.is_some_and(|before| before.undone || !self.is_brought(&app.id))
    }

    pub fn differs(&self, app: &Offered) -> bool {
        let is_left = [
            self.is_only_the_nodes(&app.id),
            self.waits_for_its_name(&app.id),
            self.is_the_version_before(app),
        ];
        !is_left.contains(&true)
            && match self.web(&app.id) {
                Some(web) => web.goes.is_some(),
                None => !self.runs_or_will(&app.id, &app.code),
            }
    }

    /// Whether `id` runs `code`, or does once every change to come has landed.
    fn runs_or_will(&self, id: &str, code: &str) -> bool {
        let runs = self.runs.get(id).map(|runs| runs.code.as_str());
        [runs, self.code(id)].contains(&Some(code))
    }

    /// The newer version of this page: what is offered for the app that shows what a network runs. What does
    /// not fit is the judgment of the page that runs, which can misread a code newer than it, and only a newer
    /// page can tell. So that judgment of its interface, or of the programs it would land after, holds it back
    /// from nothing.
    fn this_page(&self) -> Option<&Offered> {
        let is_this_page = |app: &&Offered| {
            let shows_what_runs = app.roles.iter().any(|role| role == software_trait::NAME);
            shows_what_runs && self.runs.contains_key(&app.id) && !self.goes_back(&app.id)
        };
        let page = self.offered.iter().find(is_this_page);
        page.filter(|page| self.differs(page))
    }

    /// This page, where a newer version of it comes with `checked` and may judge otherwise what does not fit.
    pub fn looks_again(&self, checked: &Checked) -> Option<&Offered> {
        let page = self.this_page().filter(|_| !checked.unfit.is_empty());
        page.filter(|page| checked.apps.contains(&page.id))
    }

    /// The open vote that brings the code offered for `id`, the one furthest along.
    pub fn vote_for(&self, id: &str) -> Option<&Vote> {
        let app = self.offer(id)?;
        let mut votes = self.votes.iter();
        let voted = votes.find(|voted| voted.brings(id, &app.code))?;
        Some(&voted.vote)
    }

    /// The open vote that brings another version of `id` than the newer one offered, the one furthest
    /// along.
    pub fn other_vote(&self, id: &str) -> Option<&Vote> {
        let app = self.offer(id)?;
        let is_new = matches!(self.stands(id), Stands::Differs | Stands::InAVote);
        let is_another = |code: &str| code != app.code && !self.runs_or_will(id, code);
        let mut votes = self.votes.iter().filter(|_| is_new);
        let voted = votes.find(|voted| voted.codes_for(id).any(is_another))?;
        Some(&voted.vote)
    }

    /// The open vote that would take `id` off, the one furthest along.
    pub fn vote_to_remove(&self, id: &str) -> Option<&Vote> {
        let mut votes = self.votes.iter();
        Some(&votes.find(|voted| voted.removes.contains(id))?.vote)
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
            return Stands::Same;
        }
        match self.vote_for(id).is_some() {
            true => Stands::InAVote,
            false => Stands::Differs,
        }
    }

    /// Why the version offered for `id` is not here though it was sent before.
    pub fn did_not_change(&self, id: &str) -> Option<&str> {
        let tried = self.tried.get(id)?;
        let is_offered_still = self.offers(id, &tried.code);
        let is_the_last_word = is_offered_still && self.stands(id) == Stands::Differs;
        is_the_last_word.then_some(tried.why.as_str())
    }

    pub fn is_moving(&self, id: &str) -> bool {
        let stands = self.stands(id);
        matches!(stands, Stands::Lands(_) | Stands::InAVote)
    }

    pub fn is_to_change(&self, id: &str) -> bool {
        self.is_moving(id) || self.lands_at(id).is_some()
    }

    /// Whether what lands is an update from outside, which goes back with others that it was judged with:
    /// an app this network made goes back alone, and none goes back with it.
    fn is_ours(&self, landing: &Landing) -> bool {
        let is_offered = self.offers(&landing.app, &landing.code);
        let is_from_here = self.is_only_the_nodes(&landing.app) || self.is_own(&landing.app);
        is_offered && !is_from_here
    }

    fn ours(&self) -> impl Iterator<Item = &Landing> {
        self.landing.iter().filter(|landing| self.is_ours(landing))
    }

    pub fn is_brought(&self, app: &str) -> bool {
        let brought = self.brought.as_ref();
        let is_released = brought.is_some_and(|brought| brought.contains(app));
        is_released || self.turned_back.contains(app) || self.is_own(app)
    }

    fn waits_for_its_name(&self, app: &str) -> bool {
        self.names_in_the_pack.contains_key(app) && !self.is_brought(app)
    }

    fn is_only_the_nodes(&self, app: &str) -> bool {
        let follows_others = self.brought.is_some() && self.is_an_update(app);
        follows_others && self.web(app).is_none() && !self.is_brought(app)
    }

    fn is_an_update(&self, app: &str) -> bool {
        self.runs.contains_key(app) && app != old_page::ID
    }

    /// The apps `landing` cannot go without where they do not run yet: those the catalog names, and those
    /// it was scheduled after.
    fn needs<'a>(&'a self, landing: &'a Landing) -> impl Iterator<Item = &'a String> {
        let named = self.offer(&landing.app).map(|app| &app.needs);
        named.into_iter().flatten().chain(&landing.after)
    }

    fn is_left_without(&self, landing: &Landing, set: &BTreeSet<&str>) -> bool {
        let mut needs = self.needs(landing);
        needs.any(|need| set.contains(need.as_str()) && !self.runs.contains_key(need))
    }

    fn was_added_only_for(&self, landing: &Landing, set: &BTreeSet<&str>) -> bool {
        let needing = self.ours().filter(|other| other.app != landing.app);
        let needing = needing.filter(|other| self.needs(other).any(|need| *need == landing.app));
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

    fn all_to_come(&self) -> impl Iterator<Item = Coming<'_>> {
        let landing = self.landing.iter().map(|landing| Coming {
            app: &landing.app,
            at: landing.at,
            by: landing.by,
            does: None,
            leaves: false,
        });
        let otherwise = self.otherwise.iter().map(|other| Coming {
            app: &other.app,
            at: other.at,
            by: other.by,
            does: Some(&other.does),
            leaves: other.leaves,
        });
        landing.chain(otherwise)
    }

    /// The last change to come for `id`, whatever it brings.
    pub fn coming(&self, id: &str) -> Option<Coming<'_>> {
        let its = self.all_to_come().filter(|coming| coming.app == id);
        its.max_by_key(|coming| coming.at)
    }

    pub fn made_by(&self, coming: Coming<'_>) -> String {
        match coming.by {
            None => say!(the_validators).to_owned(),
            Some(account) => {
                let name = self.makers.get(&account).cloned();
                name.unwrap_or_else(|| say!(account_account, account))
            }
        }
    }

    pub fn lands_at(&self, id: &str) -> Option<u64> {
        let landing = self.landing.iter().filter(|landing| landing.app == id);
        landing.map(|landing| landing.at).max()
    }

    fn moves_with(&self, id: &str) -> BTreeSet<&str> {
        let vote = self.vote_for(id);
        let is_beside = |app: &&Offered| vote.is_some() && self.vote_for(&app.id) == vote;
        let beside = self.offered.iter().filter(is_beside);
        let mut set = self.goes_back_with(id);
        set.extend(beside.map(|app| app.id.as_str()));
        set
    }

    pub fn listed_with(&self, id: &str) -> Vec<&Offered> {
        let moves = self.moves_with(id);
        let offered = self.offered.iter();
        offered
            .filter(|app| moves.contains(app.id.as_str()))
            .collect()
    }

    pub fn waits_for(&self, app: &str) -> Vec<&str> {
        let still_waits =
            |first: &&String| self.landing.iter().any(|landing| landing.app == **first);
        let needs_it_too = needing_each_other(&self.after_as_scheduled());
        let needs_it_too = needs_it_too.into_iter().find(|set| set.contains(app));
        let needs_it_too = needs_it_too.unwrap_or_default();
        let landing = self.landing.iter().find(|landing| landing.app == app);
        let after = landing.into_iter().flat_map(|landing| &landing.after);
        let after = after.filter(|first| !needs_it_too.contains(*first));
        after.filter(still_waits).map(String::as_str).collect()
    }

    fn after_as_scheduled(&self) -> BTreeMap<String, Vec<String>> {
        let landing = self.landing.iter();
        let after = landing.map(|landing| (landing.app.clone(), landing.after.clone()));
        after.collect()
    }

    /// The apps to change with `app` in one block or not at all.
    pub fn lands_as_one(&self, app: &str) -> Option<BTreeSet<String>> {
        let mut sets = self.as_one(&self.after_as_scheduled()).into_iter();
        sets.find(|set| set.contains(app))
    }

    /// The sets that change in one block or not at all, by what each app goes `after`: none where
    /// programs says it lands none so.
    pub fn as_one(&self, after: &BTreeMap<String, Vec<String>>) -> Vec<BTreeSet<String>> {
        match self.land_as_one {
            true => needing_each_other(after),
            false => Vec::new(),
        }
    }

    pub fn is_ahead(&self, block: u64) -> bool {
        block > self.clock.height
    }

    pub fn runs_rules(&self, version: u64) -> bool {
        self.rules.is_some_and(|rules| rules.reaches(version))
    }

    pub fn bulks(&self) -> bool {
        self.runs_rules(Version::Bulk as u64)
    }

    /// The blocks what is decided comes in: what is read here is read again as each passes.
    pub fn blocks_to_come(&self) -> impl Iterator<Item = u64> {
        let to_come = self.all_to_come().map(|coming| coming.at);
        let to_come = to_come.chain(self.next_rules_begin);
        to_come.filter(move |at| self.is_ahead(*at))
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
        let entry = programs_role::Entry {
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

    /// The app that keeps the programs, where its own update has to land before some of `goes`, and
    /// which of them wait for it.
    fn goes_first(&self, goes: &Set) -> (Option<String>, Vec<String>) {
        let new = self.at(goes);
        let new = new.filter(|app| !self.is_own(&app.id) && self.may_be_refused_by_older(app));
        let new: Vec<String> = new.map(|app| app.id.clone()).collect();
        let programs = self.filler(abi::role::PROGRAMS);
        let programs = programs.filter(|programs| !new.is_empty() && self.runs_another(programs));
        (programs.map(str::to_owned), new)
    }

    fn has(&self, set: &Set, id: &str) -> bool {
        set.iter().any(|at| self.offered[*at].id == id)
    }

    /// Whether the network runs another code of `id` than the one offered, scheduled or not.
    fn runs_another(&self, id: &str) -> bool {
        let runs = self.runs.get(id);
        let offered = self.offer(id).filter(|_| !self.is_only_the_nodes(id));
        let offered = offered.filter(|app| !self.is_the_version_before(app));
        runs.zip(offered)
            .is_some_and(|(runs, offered)| runs.code != offered.code)
    }

    /// Whether the change to `app` names what a programs from before it may not take: a role nothing
    /// fills here, or an app in a namespace nothing runs under.
    fn may_be_refused_by_older(&self, app: &Offered) -> bool {
        let is_in_that = |id: &String| namespace(id) == namespace(&app.id);
        let is_known = self.runs.contains_key(&app.id) || self.runs.keys().any(is_in_that);
        !is_known || !schedule_view::takes(app, &self.roles).is_empty()
    }

    fn names_something_new(&self, app: &Offered) -> bool {
        !self.runs.contains_key(&app.id) || self.takes_on_a_role(app)
    }

    fn takes_on_a_role(&self, app: &Offered) -> bool {
        !self.takes_on(&app.id).is_empty()
    }

    pub fn takes_on(&self, id: &str) -> Vec<String> {
        let is_an_update = self.runs.contains_key(id);
        let offer = self.offer(id).filter(|_| is_an_update);
        offer
            .map(|offer| schedule_view::takes(offer, &self.roles))
            .unwrap_or_default()
    }

    pub fn filler(&self, role: &str) -> Option<&str> {
        let filled = self.roles.iter().find(|(named, _)| named == role);
        filled.map(|(_, program)| program.as_str())
    }

    /// The code a vote for `id` takes the place of.
    pub fn expected(&self, id: &str) -> Option<abi::BlobId> {
        self.replaced(id).and_then(schedule_view::code_of)
    }

    /// The change that puts what is offered for `app` under its name, left out where that name runs
    /// something else by then.
    pub fn step(&self, checked: &Checked, app: &Offered) -> Option<Step> {
        Some(Step {
            change: self.change(app)?,
            expected: self.expected(&app.id),
            after: checked.after.get(&app.id).cloned().unwrap_or_default(),
        })
    }

    pub fn web_update(&self) -> Option<WebUpdate> {
        let goes = self.web.as_ref()?.goes.as_ref()?;
        let served = self.runs.get(web_app::ID)?;
        Some(WebUpdate {
            previous: schedule_view::code_of(&served.code),
            archive: schedule_view::code_of(goes)?,
        })
    }

    fn beside(&self, set: &[String]) -> BTreeMap<String, String> {
        let stays = |landing: &&Landing| {
            let ours = self.offers(&landing.app, &landing.code);
            let is_overruled = landing.by.is_some();
            !set.contains(&landing.app) || (!ours && !is_overruled)
        };
        let mut others: Vec<&Landing> = self.landing.iter().filter(stays).collect();
        others.sort_by_key(|landing| landing.at);
        let runs = self
            .runs
            .iter()
            .filter(|(id, _)| self.web(id).is_none())
            .map(|(id, runs)| (id.clone(), runs.code.clone()));
        let landing = others
            .into_iter()
            .map(|landing| (landing.app.clone(), landing.code.clone()));
        runs.chain(landing).collect()
    }

    pub fn still_judged(&self, checked: &Checked) -> bool {
        let mut later = checked.later.values();
        let still_wait = later.all(|first| self.runs_another(first));
        let mut offered = checked.offered.iter();
        let is_offered_still = offered.all(|(id, code)| self.offers(id, code));
        let stands = [
            still_wait,
            is_offered_still,
            self.rules == checked.judged_by,
            self.beside(&checked.apps) == checked.over,
        ];
        !stands.contains(&false)
    }

    /// What of `checked` is not running yet and in no open vote.
    pub fn left(&self, checked: &Checked) -> Vec<&Offered> {
        let apps = checked.apps.iter();
        let stand = apps.filter(|id| self.stands(id) == Stands::Differs);
        stand.filter_map(|id| self.offer(id)).collect()
    }

    fn at<'a>(&'a self, set: &'a Set) -> impl Iterator<Item = &'a Offered> {
        set.iter().map(|at| &self.offered[*at])
    }

    pub fn is_all_that_was_asked(&self, checked: &Checked) -> bool {
        let is_joined = |id: &String| !checked.asked.ids().contains(id);
        let says_more = [
            checked.apps.iter().any(is_joined),
            !checked.later.is_empty(),
            !checked.unfit.is_empty(),
            !checked.allows.is_empty(),
        ];
        !self.left(checked).is_empty() && !says_more.contains(&true)
    }

    pub fn asks_with<'a>(&self, checked: &'a Checked) -> Option<&'a BTreeMap<String, Row>> {
        let is_left = !self.left(checked).is_empty() && !checked.allows.is_empty();
        is_left.then_some(&checked.allows)
    }

    pub fn new_codes(&self, apps: &[String]) -> Vec<(String, String)> {
        apps.iter()
            .filter_map(|id| self.offer(id))
            .filter(|offer| !offer.view)
            .map(|offer| (offer.id.clone(), offer.code.clone()))
            .collect()
    }

    pub fn why(&self, app: &str, why: &str) -> String {
        format!("{}: {why}", self.title(app))
    }

    /// The open vote that would take the change to come for `id` back.
    pub fn vote_back(&self, id: &str) -> Option<&Vote> {
        let coming = self.coming(id)?;
        let mut votes = self.votes.iter();
        Some(&votes.find(|voted| voted.cancels(&coming))?.vote)
    }

    /// The open vote that allows on a node all that `row` lacks.
    pub fn vote_allowing(&self, row: &Row) -> Option<&Vote> {
        let permit = computers_view::motion(row.vote()?);
        let mut votes = self.votes.iter();
        let allows = votes.find(|voted| voted.vote.motions().contains(&permit))?;
        Some(&allows.vote)
    }

    fn taken_back(&self, id: &str) -> Vec<Coming<'_>> {
        let set = self.goes_back_with(id);
        let ours: BTreeSet<(&str, u64)> = self
            .ours()
            .map(|landing| (landing.app.as_str(), landing.at))
            .collect();
        let goes = |coming: &Coming| {
            let goes_too = set.contains(coming.app) && ours.contains(&(coming.app, coming.at));
            let is_asked = self.votes.iter().any(|voted| voted.cancels(coming));
            (goes_too || coming.app == id) && !is_asked
        };
        self.all_to_come().filter(goes).collect()
    }

    /// The change to `id` itself goes last, so its pane has the button until nothing is left.
    pub fn take_back(&self, reader: &Reader, id: &str) -> Option<TakeBack> {
        let is_own = |coming: &Coming| coming.by.is_some() && coming.by == reader.account;
        let taken = self.taken_back(id).into_iter();
        let (own, others): (Vec<Coming>, Vec<Coming>) = taken.partition(is_own);
        let its_own_goes_last = own.iter().any(|coming| coming.app == id);
        let cancels = |changes: Vec<Coming>| {
            let cancels = changes.into_iter().map(|coming| Op::Cancel {
                height: coming.at,
                program: coming.app.to_owned(),
            });
            let cancels: Vec<Op> = cancels.collect();
            (!cancels.is_empty()).then_some(cancels)
        };
        let own = cancels(own).map(TakeBack::Own);
        let others = cancels(others).map(TakeBack::Asks);
        match its_own_goes_last {
            true => others.or(own),
            false => own.or(others),
        }
    }

    pub(crate) fn change_is_pending(&self, app: &str) -> bool {
        let mut votes = self.votes.iter();
        let voted = votes.any(|vote| vote.apps().any(|id| id == app) || vote.removes.contains(app));
        self.coming(app).is_some() || voted
    }

    /// From the file's own declaration, before it is held. A new file does not bring the apps it needs.
    pub(crate) fn missing_for_first(&self, app: &str, stated: &requires::Stated) -> Vec<String> {
        let needs = stated.programs.iter().filter(|id| id.as_str() != app);
        let programs = needs.filter(|id| self.code(id).is_none()).map(|id| {
            match self.runs_otherwise_named(id) {
                Some(here) => say!(it_needs_id_which_this, id, here = &here.id),
                None => say!(title_has_to_run_here, title = self.title(id)),
            }
        });
        let set = Set::new();
        let roles = stated
            .roles
            .iter()
            .filter(|role| !stated.fills.contains(role));
        let roles = roles.filter(|role| self.filled_by(role, &set).is_none());
        let roles = roles.map(|role| say!(program_that_fills_role_has, role));
        programs.chain(roles).collect()
    }

    pub(crate) fn filled_by(&self, role: &str, set: &Set) -> Option<String> {
        let filled = self
            .roles
            .iter()
            .find(|(name, _)| name == role)
            .map(|(_, program)| program.clone());
        filled.or_else(|| {
            set.iter()
                .map(|at| &self.offered[*at])
                .find(|app| app.roles.iter().any(|named| named == role))
                .map(|app| app.id.clone())
        })
    }

    pub(crate) fn code_beside(&self, id: &str, set: &Set) -> Option<&str> {
        let updated = set
            .iter()
            .map(|at| &self.offered[*at])
            .find(|app| app.id == id)
            .map(|app| app.code.as_str());
        updated.or_else(|| self.code(id))
    }

    /// Whom new code calls here, once `set` is in.
    pub(crate) fn callee(&self, callee: &Callee, set: &Set) -> Result<String, Reason> {
        match callee {
            Callee::Program(name) => Ok(name.clone()),
            Callee::Role(role) => {
                let fills = self.filled_by(role, set);
                fills.ok_or_else(|| Reason::says(say!(program_that_fills_role_has, role)))
            }
        }
    }

    /// The name an app of the pack runs under here.
    fn as_named_here<'a>(&'a self, id: &'a str) -> &'a str {
        let otherwise = self.runs_otherwise_named(id);
        otherwise.map_or(id, |app| app.id.as_str())
    }

    /// Those of what an update lands `before` that change with `set` or by what is scheduled already: an
    /// app split off as it comes to run here, and any other as its code changes.
    fn changes_first(&self, before: requires::Before, set: &Set) -> Vec<String> {
        let changes = |id: &str| {
            let runs = self.runs.get(id).map(|runs| runs.code.as_str());
            let then = self.code_beside(id, set);
            then.is_some() && then != runs
        };
        let split_off = before.split_off.into_iter();
        let split_off = split_off.filter(|id| !self.runs.contains_key(id));
        let newer = before.newer_code_of.iter().map(|id| self.as_named_here(id));
        let newer = newer.filter(|id| self.runs.contains_key(*id));
        let first = split_off.chain(newer.map(str::to_owned));
        first.filter(|id| changes(id)).collect()
    }

    fn lacks(&self, need: &Offered) -> bool {
        schedule_view::lacks(need, self.code(&need.id).is_some(), &self.roles)
    }

    fn unmet(&self, app: &str, callee: &str, unmet: Unmet, unfit: &Unfit) -> Reason {
        match unmet {
            Unmet::Newer(shows) | Unmet::Unlike(shows) if self.goes_back(app) => Reason::shown(
                say!(version_before_it_does_not, callee = self.title(callee)),
                shows,
            ),
            unmet => self.comes_first(app, callee, unmet, unfit),
        }
    }

    fn comes_first(&self, app: &str, callee: &str, unmet: Unmet, unfit: &Unfit) -> Reason {
        let is_offered = self.offer(callee).is_some_and(|offer| self.differs(offer));
        let then = match (&unmet, is_offered) {
            (unmet, _) if !unmet.comes_first() => None,
            _ if unfit.contains_key(callee) => Some(say!(it_does_not_fit_here)),
            (_, true) if self.is_own(app) => None,
            (_, true) => Some(say!(newest_that_came_is_not)),
            (Unmet::Absent, false) => Some(say!(nothing_offers_it_here_yet)),
            (_, false) => Some(say!(no_update_of_it_has)),
        };
        let title = self.title(callee);
        let reason = match unmet {
            Unmet::Absent => Reason::says(say!(title_has_to_run_here, title)),
            Unmet::Older(shows) => Reason::shown(say!(title_has_to_be_updated, title), shows),
            Unmet::Newer(shows) => Reason::shown(say!(it_was_made_for_older, title), shows),
            Unmet::Unlike(shows) => Reason::shown(say!(it_was_made_for_another, title), shows),
        };
        match then {
            Some(then) => and_then(reason, then),
            None => reason,
        }
    }

    /// Why an app waits for `split_off`, which its new code leaves to do what it did itself.
    fn why_it_waits_for(&self, split_off: &str, unfit: &Unfit) -> Reason {
        let title = self.title(split_off);
        let reason = Reason::says(say!(title_does_now_what_version, title));
        match unfit.contains_key(split_off) {
            true => and_then(reason, say!(it_does_not_fit_here)),
            false => and_then(reason, say!(nothing_offers_it_here_yet)),
        }
    }

    /// Why an app waits for the newer code offered for `other`, whether or not that fits here: beside
    /// the code `other` runs it would fail.
    fn why_it_lands_after(&self, other: &str, unfit: &Unfit) -> Reason {
        let title = self.title(other);
        let reason = Reason::says(say!(newer_title_that_comes_too, title));
        match unfit.contains_key(other) {
            true => and_then(reason, say!(it_does_not_fit_here)),
            false => reason,
        }
    }

    /// What else has to change with `set`. An app this network made changes alone: what it waits for is
    /// told, and one press for it never brings an update from outside, nor the other way round.
    fn joining(
        &self,
        set: &Set,
        needed: &BTreeSet<String>,
        found: &[Found],
        unfit: &Unfit,
    ) -> BTreeSet<usize> {
        if self.at(set).any(|app| self.is_own(&app.id)) {
            return BTreeSet::new();
        }
        let called = |app: &Offered| {
            self.differs(app)
                && found
                    .iter()
                    .any(|found| found.callee.as_ref() == Some(&app.id))
        };
        self.offered
            .iter()
            .enumerate()
            .filter(|(at, app)| !set.contains(at) && !unfit.contains_key(&app.id))
            .filter(|(_, app)| !self.is_own(&app.id))
            .filter(|(_, app)| needed.contains(&app.id) || called(app))
            .map(|(at, _)| at)
            .collect()
    }

    /// A pack carries the code of an app no founding starts with any more, for the networks that run it.
    /// Its name has no owner, so this network, which lacks it, cannot add it.
    async fn drops_what_only_a_founding_adds(
        &mut self,
        host: &Host,
        reader: &Reader,
    ) -> Result<(), Error> {
        let lacking = self.offered.iter();
        let lacking = lacking.filter(|app| !self.runs.contains_key(&app.id));
        let mut dropped = BTreeSet::new();
        for app in lacking.filter(|app| namespace(&app.id).is_none()) {
            if self.whose(host, reader, app).await? == Whose::AtFounding {
                dropped.insert(app.id.clone());
            }
        }
        self.offered.retain(|app| !dropped.contains(&app.id));
        Ok(())
    }

    /// Who may add `app` by themselves, and for whom the validators have to.
    pub async fn whose(&self, host: &Host, reader: &Reader, app: &Offered) -> Result<Whose, Error> {
        if let Some(refusal) = &self.unread {
            return Err(refusal.clone());
        }
        let publishes = matches!(self.change(app), Some(Change::Publish { .. }));
        let roles = self.roles.iter().cloned().collect();
        schedule_view::whose(host, reader, &roles, true, &app.id, publishes).await
    }
}

fn unchecked(why: String) -> Reason {
    Reason::shown(say!(code_could_not_be_checked), why)
}

fn and_then(mut reason: Reason, then: &str) -> Reason {
    reason.says = format!("{} {then}", reason.says);
    reason
}

pub(crate) fn namespace(id: &str) -> Option<&str> {
    id.split_once('/').map(|(namespace, _)| namespace)
}

/// Places in `Pack::offered`.
pub(crate) type Set = BTreeSet<usize>;

pub async fn check(host: &Host, pack: &Pack, asked: Asked, puts: Puts) -> Result<Checked, Error> {
    let mut judge = Judge::of(host, pack, puts);
    let now: Vec<String> = asked.ids().to_vec();
    let mut later = BTreeMap::new();
    let mut goes = judge.fitting(&now).await?;
    let (first, waiting) = pack.goes_first(&goes);
    if let Some(first) = first {
        let (beside, held): (Vec<String>, Vec<String>) =
            now.iter().cloned().partition(|id| pack.stands_alone(id));
        let with_the_first = [beside.as_slice(), std::slice::from_ref(&first)].concat();
        judge.leaves_screens_for_later = true;
        let set = judge.fitting(&with_the_first).await?;
        if judge.unfit.contains_key(&first) {
            judge.leaves_screens_for_later = false;
            let this_page = pack.this_page().map(|page| &page.id);
            for app in waiting.iter().filter(|app| Some(*app) != this_page) {
                judge.waits_for(app, &first);
            }
            goes = judge.fitting(&now).await?;
        } else {
            let after = goes.iter().filter(|at| !set.contains(*at));
            let after = after.map(|at| pack.offered[*at].id.clone());
            let after = after.filter(|id| !pack.stands_alone(id));
            later.extend(after.map(|app| (app, first.clone())));
            let is_alone = matches!(asked, Asked::App(_));
            let is_wanted = is_alone || held.iter().any(|id| pack.has(&set, id));
            judge.leaves_screens_for_later = is_wanted;
            goes = match is_wanted {
                true => set,
                false => judge.fitting(&beside).await?,
            };
        }
    }
    let every_link = EveryLink::read(&mut judge.codes, pack, pack.at(&goes)).await?;
    later.retain(|app, first| {
        let goes_first = !judge.unfit.contains_key(&*first);
        if !goes_first {
            judge.waits_for(app, first);
        }
        !judge.unfit.contains_key(app)
    });
    let after = judge.orders(&goes).await;
    let split_off = judge.split_off(&goes).await;
    let for_good = judge.for_good(&goes).await;
    let apps: Vec<String> = goes
        .into_iter()
        .map(|at| pack.offered[at].id.clone())
        .collect();
    let told = asked.ids().iter().chain(&apps);
    let told = told.chain(later.keys()).chain(judge.unfit.keys());
    let offered = told.filter_map(|id| pack.offer(id));
    let offered = offered.map(|offer| (offer.id.clone(), offer.code.clone()));
    Ok(Checked {
        offered: offered.collect(),
        split_off,
        over: pack.beside(&apps),
        judged_by: pack.rules,
        asked,
        allows: nodes::beside_an_update(host, pack.new_codes(&apps)).await?,
        apps,
        later,
        unfit: judge.unfit,
        needs_rules: judge.needs_rules,
        after,
        for_good,
        every_link,
    })
}

pub(crate) struct Adding {
    pub keeps: Vec<String>,
    pub after: BTreeMap<String, Vec<String>>,
}

/// Puts the codes of `adds` and judges what they need before they can run: a new name is held to
/// what it calls as an update is.
pub(crate) async fn check_adding(
    host: &Host,
    pack: &Pack,
    adds: &[String],
    puts: Puts,
) -> Result<Adding, Error> {
    let mut judge = Judge::of(host, pack, puts);
    let set = judge.fitting(adds).await?;
    let unfit = adds
        .iter()
        .filter_map(|id| Some((id, judge.unfit.get(id)?)));
    let unfit = unfit.flat_map(|(id, why)| why.iter().map(move |why| pack.why(id, &why.says)));
    let mut keeps: Vec<String> = unfit.collect();
    let fitted = set.iter().map(|at| pack.offered[*at].id.as_str());
    let first = fitted.filter(|id| pack.runs.contains_key(*id));
    let first: Vec<&str> = first.map(|id| pack.title(id)).collect();
    if !first.is_empty() {
        let count = first.len();
        keeps.push(say!(first_has_to_be_updated, first = joined(&first), count));
    }
    let chosen = pack.chosen.as_ref().filter(|file| adds.contains(&file.app));
    let after = match chosen.filter(|_| keeps.is_empty()) {
        Some(file) => match pack.offer(&file.app) {
            Some(app) => BTreeMap::from([(file.app.clone(), judge.comes_after(app, &set).await)]),
            None => BTreeMap::new(),
        },
        None => BTreeMap::new(),
    };
    Ok(Adding { keeps, after })
}

struct Judge<'a> {
    pack: &'a Pack,
    codes: Codes<'a>,
    puts: Puts,
    unfit: Unfit,
    needs_rules: BTreeSet<String>,
    /// Whether an app goes though its view asks another for what that one does not know yet.
    leaves_screens_for_later: bool,
}

struct Together {
    apps: Set,
    found: Vec<Found>,
}

struct Found {
    app: String,
    callee: Option<String>,
    why: Reason,
    needs_rules: bool,
}

impl<'a> Judge<'a> {
    fn of(host: &'a Host, pack: &'a Pack, puts: Puts) -> Self {
        Self {
            pack,
            codes: Codes::of(host),
            puts,
            unfit: Unfit::new(),
            needs_rules: BTreeSet::new(),
            leaves_screens_for_later: false,
        }
    }

    /// What of `asked` fits, with what it cannot go without. An app that does not fit is left out
    /// with everything that needs it, and the rest is judged again without it.
    async fn fitting(&mut self, asked: &[String]) -> Result<Set, Error> {
        loop {
            let together = self.together(asked).await?;
            if together.found.is_empty() {
                return Ok(together.apps);
            }
            for found in together.found {
                if found.needs_rules {
                    self.needs_rules.insert(found.app.clone());
                }
                self.unfit.entry(found.app).or_default().push(found.why);
            }
        }
    }

    fn waits_for(&mut self, app: &str, first: &str) {
        let title = self.pack.title(first);
        let mut says = say!(title_has_to_be_updated, title);
        let then = match (self.unfit.contains_key(first), self.pack.offer(first)) {
            (true, _) => Some(say!(it_does_not_fit_here)),
            (false, None) => Some(say!(no_update_of_it_has)),
            (false, Some(_)) => None,
        };
        if let Some(then) = then {
            says = format!("{says} {then}");
        }
        let why = Reason::says(says);
        self.unfit.entry(app.to_owned()).or_default().push(why);
    }

    async fn for_good(&mut self, set: &Set) -> BTreeMap<String, NoWayBack> {
        let mut for_good = BTreeMap::new();
        for at in set {
            let app = &self.pack.offered[*at];
            let why = undo::is_for_good(&mut self.codes, self.pack, app).await;
            for_good.extend(why.map(|why| (app.id.clone(), why)));
        }
        for_good
    }

    async fn orders(&mut self, set: &Set) -> BTreeMap<String, Vec<String>> {
        let pack = self.pack;
        let mut after = BTreeMap::new();
        for at in set {
            let app = &pack.offered[*at];
            if pack.stands_alone(&app.id) {
                continue;
            }
            after.insert(app.id.clone(), self.comes_after(app, set).await);
        }
        after
    }

    async fn split_off(&mut self, set: &Set) -> BTreeMap<String, String> {
        let pack = self.pack;
        let mut from = BTreeMap::new();
        for app in pack.at(set) {
            let before = self.codes.lands_after(pack, app).await;
            let new = before.split_off.into_iter();
            let new = new.filter(|id| pack.has(set, id) && !pack.runs.contains_key(id));
            from.extend(new.map(|id| (id, app.id.clone())));
        }
        from
    }

    async fn comes_after(&mut self, app: &Offered, set: &Set) -> Vec<String> {
        let pack = self.pack;
        let brought = set.iter().map(|at| &pack.offered[*at]);
        let needed = brought.filter(|other| app.needs.contains(&other.id));
        let new_here = needed.filter(|need| pack.names_something_new(need));
        let mut first: BTreeSet<String> = new_here.map(|need| need.id.clone()).collect();
        let scheduled = app
            .needs
            .iter()
            .filter(|need| !pack.runs.contains_key(*need));
        let scheduled = scheduled.filter(|need| pack.lands_at(need).is_some());
        first.extend(scheduled.filter(|need| *need != &app.id).cloned());
        let before = self.codes.lands_after(pack, app).await;
        first.extend(pack.changes_first(before, set));
        let screens_too = !self.leaves_screens_for_later;
        let calls = self.codes.calls(app, screens_too).await.unwrap_or_default();
        for call in &calls {
            let Ok(callee) = pack.callee(&call.callee, set) else {
                continue;
            };
            let Some(runs) = pack.runs.get(&callee) else {
                let follows = callee != app.id && pack.lands_at(&callee).is_some();
                if follows {
                    first.insert(callee);
                }
                continue;
            };
            let stays = pack.code_beside(&callee, set) == Some(runs.code.as_str());
            let goes_first = !stays && callee != app.id;
            if !goes_first {
                continue;
            }
            let runs = self.codes.runs(&callee, &runs.code).await;
            let built_against = judge::BuiltAgainst::read(&call.built_against);
            if judge::meets(&callee, &built_against, Some(&runs)).is_some() {
                first.insert(callee);
            }
        }
        first.into_iter().collect()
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
            self.codes.put(pack, &joining, &self.puts).await?;
            set.extend(joining);
            let screens_too = !self.leaves_screens_for_later;
            found = judged(&mut self.codes, pack, &set, &self.unfit, screens_too).await;
            let needed = self.needed(&set).await?;
            joining = pack.joining(&set, &needed, &found, &self.unfit);
        }
        Ok(Together { apps: set, found })
    }

    /// The needs of `set` that this network lacks. Among an app's needs the catalog names what that app or
    /// one it needs split off, for a page older than `Program::SPLIT_OFF`. So an update leaves off what
    /// this network took off, unless the new code requires it itself.
    async fn needed(&mut self, set: &Set) -> Result<BTreeSet<String>, Error> {
        let pack = self.pack;
        let (mut needed, mut unless_taken_off) = (BTreeSet::new(), BTreeSet::new());
        let lacking = pack.offered.iter().filter(|need| pack.lacks(need));
        for need in lacking.filter(|need| !pack.has(set, &need.id)) {
            let needing = pack.at(set).filter(|app| app.needs.contains(&need.id));
            let needing: Vec<&Offered> = needing.collect();
            if needing.is_empty() {
                continue;
            }
            let mut needing = needing.into_iter();
            let is_for_a_new_app = needing.any(|app| !pack.runs.contains_key(&app.id));
            let comes = is_for_a_new_app || self.requires(set, need).await;
            let needs = if comes {
                &mut needed
            } else {
                &mut unless_taken_off
            };
            needs.insert(need.id.clone());
        }
        let gone = since_taken_off(self.codes.host, unless_taken_off.clone()).await?;
        needed.extend(unless_taken_off.difference(&gone).cloned());
        Ok(needed)
    }

    /// Whether the code of an app in `set` states `need` or a role it fills in `Program::REQUIRES`.
    async fn requires(&mut self, set: &Set, need: &Offered) -> bool {
        let pack = self.pack;
        for app in pack.at(set) {
            let stated = self.codes.stated(&app.code).await;
            let mut roles = need.roles.iter();
            if stated.programs.contains(&need.id) || roles.any(|role| stated.roles.contains(role)) {
                return true;
            }
        }
        false
    }
}

fn code_to_put(app: &Offered) -> NewBlob {
    let kind = match web_app::is(app) {
        true => web_app::KIND,
        false => programs_role::CODE_KIND,
    };
    offered(kind, app.code.clone(), app.code_len)
}

fn offered(kind: &str, blob: String, len: u64) -> NewBlob {
    NewBlob {
        kind: kind.to_owned(),
        body: BlobBody::Offered { blob, len },
    }
}

pub(crate) struct Codes<'a> {
    host: &'a Host,
    put: BTreeSet<usize>,
    read: BTreeMap<(String, &'static str), judge::Read>,
    runs: BTreeMap<(String, String), Rc<judge::Runs>>,
}

impl<'a> Codes<'a> {
    pub(crate) fn of(host: &'a Host) -> Self {
        Self {
            host,
            put: BTreeSet::new(),
            read: BTreeMap::new(),
            runs: BTreeMap::new(),
        }
    }

    async fn put(&mut self, pack: &Pack, apps: &Set, puts: &Puts) -> Result<(), Error> {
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
        puts.put(self.host, PutBlobs { blobs }).await?;
        self.put.extend(unput);
        Ok(())
    }

    pub(crate) async fn section(&mut self, code: &str, name: &'static str) -> judge::Read {
        let key = (code.to_owned(), name);
        if let Some(read) = self.read.get(&key) {
            return read.clone();
        }
        let read = read_section(self.host, code, name).await;
        self.read.insert(key, read.clone());
        read
    }

    pub(crate) async fn runs(&mut self, app: &str, code: &str) -> Rc<judge::Runs> {
        let key = (app.to_owned(), code.to_owned());
        if let Some(runs) = self.runs.get(&key) {
            return runs.clone();
        }
        let schema = self.section(code, SECTION).await;
        let answers = self.section(code, answers::SECTION).await;
        let runs = Rc::new(judge::Runs::of(app, schema, answers));
        self.runs.insert(key, runs.clone());
        runs
    }

    /// What the new code of `app` lands after that the code it takes the place of did not state yet.
    async fn lands_after(&mut self, pack: &Pack, app: &Offered) -> requires::Before {
        let replaced = pack.replaced(&app.id);
        let replaced = replaced.filter(|_| !app.view && !pack.goes_back(&app.id));
        let Some(replaced) = replaced else {
            return requires::Before::default();
        };
        let stated = self.stated(&app.code).await;
        let states_nothing = stated.split_off.is_empty() && stated.lands_after.is_empty();
        if states_nothing {
            return requires::Before::default();
        }
        stated.new_since(&self.stated(replaced).await)
    }

    pub(crate) async fn stated(&mut self, code: &str) -> requires::Stated {
        let stated = self.section(code, requires::SECTION).await;
        let stated = judge::needs(stated, say!(new_code)).ok().flatten();
        stated.unwrap_or_default()
    }

    /// Whom the new code of `app` calls, and where `screens_too`, whom its view asks.
    async fn calls(
        &mut self,
        app: &Offered,
        screens_too: bool,
    ) -> Result<Vec<judge::Call>, String> {
        let mut calls = match app.view {
            true => Vec::new(),
            false => {
                let called = self.section(&app.code, CALLS_SECTION).await;
                judge::calls(called, say!(new_code))?
            }
        };
        if screens_too {
            let asked = self.section(&app.code, asks::SECTION).await;
            calls.extend(judge::asks(asked, say!(new_code))?);
        }
        Ok(calls)
    }

    pub(crate) async fn read_at_once(
        &mut self,
        codes: impl Iterator<Item = &String>,
        name: &'static str,
    ) {
        let unread = codes.filter(|code| !self.read.contains_key(&((*code).clone(), name)));
        let unread: BTreeSet<&String> = unread.collect();
        let host = self.host;
        let reads = unread.into_iter().map(|code| async move {
            let read = read_section(host, code, name).await;
            ((code.clone(), name), read)
        });
        let read = join_all(reads).await;
        self.read.extend(read);
    }
}

async fn read_section(host: &Host, code: &str, name: &str) -> judge::Read {
    let asked = SectionAsk {
        id: code.to_owned(),
        name: name.to_owned(),
    };
    match host.ask::<BlobSection>(asked).await {
        Ok(Some(held)) => Ok(held.section),
        Ok(None) => Err(say!(this_node_holds_no_code, code)),
        Err(refusal) => Err(design::sentence(&refusal)),
    }
}

async fn judged(
    codes: &mut Codes<'_>,
    pack: &Pack,
    set: &Set,
    unfit: &Unfit,
    screens_too: bool,
) -> Vec<Found> {
    let mut found = Vec::new();
    let each = set.iter().map(|at| &pack.offered[*at]);
    let each: Vec<&Offered> = each.filter(|app| !pack.stands_alone(&app.id)).collect();
    if screens_too {
        let new = each.iter().map(|app| &app.code);
        let new = new.filter(|code| schedule_view::code_of(code).is_some());
        codes.read_at_once(new, asks::SECTION).await;
    }
    let this_page = pack.this_page().map(|page| &page.id);
    for app in each {
        let mut says = |callee: Option<&str>, why: Reason| {
            found.push(Found {
                app: app.id.clone(),
                callee: callee.map(str::to_owned),
                why,
                needs_rules: false,
            });
        };
        if schedule_view::code_of(&app.code).is_none() {
            says(None, Reason::says(say!(this_nodes_catalog_names_no)));
            continue;
        }
        let runs = pack.runs.get(&app.id);
        if runs.is_some_and(|runs| runs.is_view != app.view) {
            says(None, Reason::says(say!(it_may_not_open_what)));
            continue;
        }
        let lacks = |need: &&String| {
            let missing = pack.offer(need).is_some_and(|need| pack.lacks(need));
            missing && unfit.contains_key(*need)
        };
        let left_out: Vec<&String> = app.needs.iter().filter(lacks).collect();
        for need in &left_out {
            let need = pack.title(need);
            says(None, Reason::says(say!(it_needs_need_it_does, need)));
        }
        if app.view {
            let otherwise = |need: &String| Some((need.clone(), pack.runs_otherwise_named(need)?));
            for (need, runs) in app.needs.iter().filter_map(otherwise) {
                says(
                    None,
                    Reason::says(say!(it_needs_id_which_this, id = need, here = &runs.id)),
                );
            }
        }
        let since = codes.section(&app.code, since::SECTION).await;
        match judge::since(since, say!(new_code)) {
            Ok(Some(since)) if !pack.runs_rules(since) => {
                found.push(Found {
                    app: app.id.clone(),
                    callee: None,
                    why: Reason::says(say!(it_needs_newer_rules_than)),
                    needs_rules: true,
                });
                continue;
            }
            Ok(_) => {}
            Err(why) => {
                says(None, unchecked(why));
                continue;
            }
        }
        let replaced = pack.replaced(&app.id).filter(|_| !app.view);
        let goes_back = replaced.filter(|_| pack.goes_back(&app.id));
        if let Some(newer) = goes_back {
            for why in undo::judged(codes, pack, set, app, newer).await {
                says(None, why);
            }
        } else if let Some(replaced) = replaced.filter(|_| this_page != Some(&app.id)) {
            let was = codes.section(replaced, SECTION).await;
            let is = codes.section(&app.code, SECTION).await;
            match judge::breaking(was, is, say!(new_code)) {
                Ok(breaking) if breaking.is_empty() => {}
                Ok(breaking) => {
                    let why = say!(it_cannot_read_all_that);
                    says(None, Reason::shown(why, breaking.join("; ")));
                }
                Err(why) => says(None, unchecked(why)),
            }
        }
        let calls = match codes.calls(app, screens_too && goes_back.is_none()).await {
            Ok(calls) => calls,
            Err(why) => {
                says(None, unchecked(why));
                continue;
            }
        };
        let stated = codes.section(&app.code, requires::SECTION).await;
        let needs = match judge::needs(stated, say!(new_code)) {
            Ok(needs) => needs,
            Err(why) => {
                says(None, unchecked(why));
                continue;
            }
        };
        let before = codes.lands_after(pack, app).await;
        for id in &before.split_off {
            let runs_by_then = pack.code_beside(id, set).is_some();
            if !runs_by_then && pack.runs_otherwise_named(id).is_none() {
                says(Some(id), pack.why_it_waits_for(id, unfit));
            }
        }
        for id in &before.newer_code_of {
            let id = pack.as_named_here(id);
            let is_newer = pack.offer(id).is_some_and(|offer| pack.differs(offer));
            if pack.runs.contains_key(id) && is_newer && !pack.has(set, id) {
                says(Some(id), pack.why_it_lands_after(id, unfit));
            }
        }
        let absent = |id: &String| pack.code_beside(id, set).is_none();
        let by_id = needs.iter().flat_map(|needs| &needs.programs);
        let lacks_one = by_id.into_iter().any(absent);
        for call in &calls {
            let stops = judge::stops(&call.callee, call.by_its_view, needs.as_ref(), lacks_one);
            let callee = pack.callee(&call.callee, set);
            let beside = callee.as_ref().ok();
            let beside = beside.and_then(|callee| pack.code_beside(callee, set));
            let named = callee.as_ref().ok();
            let runs = match named.zip(beside) {
                Some((callee, code)) => Some(codes.runs(callee, code).await),
                None => None,
            };
            let otherwise = named.and_then(|callee| pack.runs_otherwise_named(callee));
            let is_left_out = named.is_some_and(|callee| left_out.contains(&callee));
            let reaches = stops || beside.is_some() || otherwise.is_some();
            let judged = !is_left_out && reaches;
            let met = match (callee, otherwise) {
                (Ok(callee), Some(runs)) => {
                    let why =
                        Reason::says(say!(it_calls_id_which_this, id = &callee, here = &runs.id));
                    Some((callee, why))
                }
                (Ok(callee), None) => {
                    let built_against = judge::BuiltAgainst::read(&call.built_against);
                    let unmet = judge::meets(&callee, &built_against, runs.as_deref());
                    let why = unmet.map(|unmet| pack.unmet(&app.id, &callee, unmet, unfit));
                    why.map(|why| (callee, why))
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

async fn makers(host: &Host, to_come: &[Course]) -> Result<BTreeMap<u64, String>, Error> {
    let accounts: BTreeSet<u64> = to_come.iter().filter_map(|course| course.by).collect();
    let named = accounts.into_iter().map(|account| async move {
        let name = who::name(host, account).await?;
        Ok::<_, Error>((account, name))
    });
    Ok(try_join_all(named).await?.into_iter().collect())
}

fn needing_each_other(after: &BTreeMap<String, Vec<String>>) -> Vec<BTreeSet<String>> {
    let needs = after.iter();
    let needs = needs.map(|(app, after)| (app.clone(), after.iter().cloned().collect()));
    programs_role::needing_each_other(&needs.collect())
}

/// Whether apps that need each other change in one block or not at all, and every change to come.
async fn to_come(host: &Host) -> Result<(bool, Vec<Course>), Error> {
    let (mut to_come, mut after) = (Vec::new(), None);
    loop {
        let asked = programs_role::ask::Changes {
            of: Which::Waiting,
            page: PageRequest::resume(after, schedule_view::PAGE.into()),
        };
        let (as_one, page) = host.query(asked).await?;
        to_come.extend(page.items.iter().filter_map(|course| course.read()));
        after = page.next;
        if after.is_none() {
            return Ok((as_one, to_come));
        }
    }
}

/// The change to come that puts a code under a name.
fn landing(course: Course) -> Option<Landing> {
    let (app, code) = becomes(&course.change)?;
    let after = match course.came {
        Came::Waits { after } => after,
        Came::Landed { .. } | Came::Unlanded { .. } => return None,
    };
    Some(Landing {
        app,
        code,
        at: course.height,
        by: course.by,
        after,
    })
}

/// Those of `names` whose newest change took them off.
async fn since_taken_off(
    host: &Host,
    mut names: BTreeSet<String>,
) -> Result<BTreeSet<String>, Error> {
    let (mut gone, mut after) = (BTreeSet::new(), None);
    while !names.is_empty() {
        let asked = programs_role::ask::Changes {
            of: Which::Landed,
            page: PageRequest::resume(after, schedule_view::PAGE.into()),
        };
        let (_, newest_first) = host.query(asked).await?;
        for landed in newest_first.items.iter().filter_map(|course| course.read()) {
            match taken_off(&landed.change) {
                Some(app) => gone.extend(names.take(app)),
                None => _ = landed.change.lands().and_then(|app| names.take(app)),
            }
        }
        after = newest_first.next;
        if after.is_none() {
            break;
        }
    }
    Ok(gone)
}

pub async fn read(
    host: &Host,
    reader: &Reader,
    roster: Roster,
    offers: Offers,
) -> Result<Pack, Error> {
    let Roster {
        mut runs,
        renames,
        roles,
    } = roster;
    let Offers {
        apps: offered,
        brought,
        turned_back,
        providers,
    } = offers;
    let rules = schedule_view::rules(host).await?;
    let offered = old_page::replaced(offered, &runs);
    let mut web = None;
    if let Some(at) = offered.iter().position(web_app::is) {
        let brought = brought.as_ref();
        let is_brought = brought.is_some_and(|brought| brought.contains(web_app::ID));
        let served = web_app::served(rules.settings());
        let code = &offered[at].code;
        let goes = served.goes_up(code, is_brought).then(|| code.clone());
        web = Some(Web { goes });
        runs.insert(web_app::ID.to_owned(), served.runs);
    }
    let (offered, names_in_the_pack) = names::as_run_here(offered, &runs, &renames);
    let (land_as_one, to_come) = to_come(host).await?;
    let makers = makers(host, &to_come).await?;
    let otherwise = to_come.iter().filter_map(|course| {
        let brings_no_code = becomes(&course.change).is_none();
        brings_no_code.then(|| Otherwise {
            app: course.change.program().to_owned(),
            at: course.height,
            by: course.by,
            does: does(&course.change),
            leaves: taken_off(&course.change).is_some(),
        })
    });
    let otherwise = otherwise.collect();
    let open = open::read(host, reader.account);
    let (open, voters) = futures::try_join!(open, Voters::read(host, reader.account))?;
    let mut pack = Pack {
        clock: rules.clock(),
        offered,
        names_in_the_pack,
        runs,
        roles,
        landing: to_come.into_iter().filter_map(landing).collect(),
        tried: tried::read(host).await?,
        otherwise,
        makers,
        votes: open.votes.into_iter().map(Voted::of).collect(),
        voters,
        needed: open.needed,
        rules: Some(rules.in_force()),
        next_rules_begin: rules.next_begin(),
        land_as_one,
        web,
        brought,
        turned_back,
        providers,
        own: BTreeSet::new(),
        chosen: None,
        introduced: BTreeMap::new(),
        unread: None,
    };
    pack.drops_what_only_a_founding_adds(host, reader).await?;
    for id in pack.goes_back_already() {
        pack.turn_back(&id);
    }
    pack.chooses(None);
    pack.introduced = introduced(host, &pack).await;
    Ok(pack)
}

/// What the code each app this network made is to run says of it, where none runs yet.
async fn introduced(host: &Host, pack: &Pack) -> BTreeMap<String, names::Introduction> {
    let new = pack.own.iter().filter(|id| !pack.runs.contains_key(*id));
    let new = new.filter_map(|id| Some((id, schedule_view::code_of(&pack.offer(id)?.code)?)));
    let each = new.map(async |(id, code)| (id.clone(), names::introduction(host, id, code).await));
    join_all(each).await.into_iter().collect()
}

fn does(change: &Change) -> String {
    match change {
        Change::Rename { to, .. } => say!(renamed_to_to, to),
        Change::SetHook(_) => say!(its_hook_is_set).to_owned(),
        Change::RemoveHook(_) => say!(its_hook_is_removed).to_owned(),
        _ => say!(removed).to_owned(),
    }
}

fn programs_op(motion: &Motion) -> Option<Op> {
    match motion {
        Motion::Role { role, op } => validators_role::programs_op(role, op),
        _ => None,
    }
}

/// Each name a motion puts code under, with that code.
pub fn brought_by(motion: &Motion) -> Vec<(String, String)> {
    if let Motion::Web { archive } | Motion::WebUpdate(WebUpdate { archive, .. }) = motion {
        return vec![(web_app::ID.to_owned(), schedule_view::code_id(archive))];
    }
    let op = programs_op(motion);
    let changes = op.iter().flat_map(Op::changes);
    changes.filter_map(becomes).collect()
}

fn taken_off(change: &Change) -> Option<&str> {
    match change {
        Change::Remove(app) | Change::RemoveView(app) => Some(app),
        _ => None,
    }
}

/// The name a change is for, and the code that runs under it then: none once it is gone.
pub fn becomes(change: &Change) -> Option<(String, String)> {
    if old_page::is_removed_by(change) {
        return Some((old_page::ID.to_owned(), String::new()));
    }
    let code = schedule_view::code_id(&change.code()?);
    Some((change.lands()?.to_owned(), code))
}
