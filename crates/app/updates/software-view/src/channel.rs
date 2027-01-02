//! What the followed networks sent for what runs: each subject's newest release whose code is not the
//! live code, which of them this network holds the bytes of, and who may have it fetch the rest (README).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::{join_all, try_join_all};
use program::requires;
use release_contract::{Arrival, Follow, LinkId, Origin, Params, State, Wanted, What};
use releaser::Releaser;
use schedule_view::Offered;
use serde::{Deserialize, Serialize};
use view::methods::{BlobSection, SectionAsk};
use view::prelude::*;

use crate::pack::{Pack, Runs};
use crate::shelf::Roster;
use crate::{names, old_page, web_app};

/// What release answered of what others sent this network, and of whom it follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub releaser: Releaser,
    pub latest: Vec<release_contract::Newest>,
    pub follows: Vec<Follow>,
    pub wanted: Vec<Wanted>,
    pub fills: BTreeMap<String, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channels {
    pub releaser: Releaser,
    pub follows: bool,
    #[serde(default)]
    pub awaits_a_link: bool,
    pub updates: Vec<Update>,
    pub releases: BTreeMap<String, Release>,
}

/// The number a code came under on the channel its app is updated from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub link: LinkId,
    pub channel: String,
    pub n: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub app: String,
    pub code: String,
    pub arrival: u64,
    pub link: LinkId,
    pub channel: String,
    pub release: u64,
    pub note: String,
    pub stands: Stands,
    pub is_here: bool,
    pub changes_settings: bool,
    pub yours: bool,
    pub may_be_older: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stands {
    Waits,
    Failed(String),
    Fetching,
    Setting,
    Lands(u64),
    Refused(String),
    NotLanded(String),
    ReadyToSet,
    Review(String),
}

/// What the page makes of what others sent, beside what runs.
pub struct Brought {
    pub channels: Channels,
    pub rows: Vec<Offered>,
    codes: Vec<Came>,
    fills: BTreeMap<String, Vec<String>>,
}

/// The code a release puts under `id`.
struct Came {
    id: String,
    code: String,
    len: u64,
    is_view: bool,
}

impl Brought {
    pub fn here(&self) -> BTreeSet<String> {
        let updates = self.channels.updates.iter();
        updates
            .filter(|update| update.is_here)
            .map(|update| update.app.clone())
            .collect()
    }

    pub fn over(
        &self,
        mut offered: Vec<Offered>,
        runs: &BTreeMap<String, Runs>,
        renames: &BTreeMap<String, String>,
    ) -> Vec<Offered> {
        let (as_run, _) = names::as_run_here(offered.clone(), runs, renames);
        for came in &self.codes {
            let at = as_run.iter().position(|app| app.id == came.id);
            let at = at.unwrap_or_else(|| {
                offered.push(Offered {
                    id: came.id.clone(),
                    ..Offered::default()
                });
                offered.len() - 1
            });
            let app = &mut offered[at];
            app.code = came.code.clone();
            app.code_len = came.len;
            app.view = came.is_view;
            if let Some(fills) = self.fills.get(&came.code) {
                app.roles = fills.clone();
            }
        }
        offered
    }
}

impl Channels {
    pub fn beside(mut self, pack: &Pack) -> Self {
        self.updates.retain(|update| {
            let is_the_web_app = update.app == web_app::ID;
            let web = pack.web(web_app::ID);
            let has_none = is_the_web_app && web.is_none_or(|web| web.goes.is_none());
            let undone = pack.was_undone(&update.app);
            let was_undone = undone.is_some_and(|before| before.code == update.code);
            let goes_back = pack.turned_back.contains(&update.app);
            ![has_none, was_undone, goes_back].contains(&true)
        });
        self
    }

    pub fn update(&self, app: &str) -> Option<&Update> {
        self.updates.iter().find(|update| update.app == app)
    }
}

impl Update {
    pub fn waits_to_be_fetched(&self) -> bool {
        matches!(self.stands, Stands::Waits | Stands::Failed(_))
    }

    pub fn is_the_readers_to_fetch(&self) -> bool {
        self.waits_to_be_fetched() && self.yours
    }

    pub fn is_the_readers_to_stop(&self) -> bool {
        self.stands == Stands::Fetching && self.yours
    }
}

pub async fn read(host: Host, account: Option<u64>) -> Result<Option<Sent>, Error> {
    let Some(releaser) = releaser::here(&host).await? else {
        return Ok(None);
    };
    let asker = account;
    let latest = releaser.all(&host, |page| release_contract::ask::Latest { page, asker });
    let latest = latest.await?;
    let follows = releaser.all(&host, |page| release_contract::ask::Follows { page });
    let wanted = releaser.all_where_known(&host, |page| release_contract::ask::Wanted { page });
    let (follows, wanted) = futures::try_join!(follows, wanted)?;
    Ok(Some(Sent {
        fills: roles_filled(&host, &latest).await,
        latest,
        follows,
        wanted: wanted.unwrap_or_default(),
        releaser,
    }))
}

/// What a followed channel brings next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coming {
    pub brings: release_contract::Coming,
    /// Why what is on its way may not get here, as whoever keeps the links says it.
    pub held_up: Option<String>,
}

/// None where release is too old to gather it.
pub async fn coming(host: Host, releaser: Releaser) -> Result<Vec<Coming>, Error> {
    let coming = releaser.all_where_known(&host, |page| release_contract::ask::Coming { page });
    let coming = coming.await?.unwrap_or_default().into_iter();
    try_join_all(coming.map(|brings| with_its_link(&host, brings))).await
}

async fn with_its_link(host: &Host, brings: release_contract::Coming) -> Result<Coming, Error> {
    if brings.on_the_way.is_empty() {
        let held_up = None;
        return Ok(Coming { brings, held_up });
    }
    let asked = crosspond_role::ask::Link { link: brings.link };
    let link = host.query(asked).await?;
    let held_up = link.and_then(|link| link.refused);
    Ok(Coming { brings, held_up })
}

impl Sent {
    pub fn unread(releaser: Releaser) -> Self {
        Self {
            releaser,
            latest: Vec::new(),
            follows: Vec::new(),
            wanted: Vec::new(),
            fills: BTreeMap::new(),
        }
    }

    /// The apps others sent, as they name them.
    pub fn names(&self) -> impl Iterator<Item = String> {
        let sent = self.latest.iter();
        let sent = sent.filter_map(|newest| released_code(&newest.arrival.released.what));
        sent.map(|(app, _)| app)
    }

    pub async fn origins(&self, host: &Host, roster: &Roster) -> Origins {
        let mut asked: BTreeMap<LinkId, BTreeSet<&str>> = BTreeMap::new();
        for newest in &self.latest {
            let Some((app, _)) = released_code(&newest.arrival.released.what) else {
                continue;
            };
            let app = names::runs_as(&app, &roster.renames);
            let link = asked.entry(newest.arrival.link).or_default();
            link.extend(codes_here(&roster.runs, app));
        }
        let mut origins = Origins::new();
        for (link, codes) in asked {
            let codes: Vec<&str> = codes.into_iter().collect();
            for codes in codes.chunks(release_contract::CODES_AT_ONCE) {
                let codes = codes.iter().filter_map(|code| schedule_view::code_of(code));
                let codes: Vec<_> = codes.collect();
                let asks = release_contract::ask::Origins {
                    link,
                    codes: codes.clone(),
                };
                let Ok(said) = self.releaser.ask(host, asks).await else {
                    return Origins::new();
                };
                let known = codes.iter().zip(said);
                origins.extend(known.filter_map(|(code, origin)| {
                    Some(((link, schedule_view::code_id(code)), origin?))
                }));
            }
        }
        origins
    }

    pub fn beside(
        self,
        runs: &BTreeMap<String, Runs>,
        renames: &BTreeMap<String, String>,
        origins: &Origins,
    ) -> Brought {
        let Self {
            releaser,
            mut latest,
            follows,
            wanted,
            fills,
        } = self;
        latest.retain(|newest| {
            let sent = (newest.arrival.link, &newest.arrival.released.channel);
            let mut follows = follows.iter();
            follows.any(|follow| (follow.link, &follow.channel) == sent)
        });
        for newest in &mut latest {
            name_as_it_runs(&mut newest.arrival.released.what, renames);
        }
        let rows = web_app(&latest);
        let releases = releases(&latest, runs, origins);
        let (updates, codes) = updates(latest, runs, origins);
        Brought {
            channels: Channels {
                releaser,
                follows: !follows.is_empty() || !wanted.is_empty(),
                awaits_a_link: follows.is_empty() && !wanted.is_empty(),
                updates,
                releases,
            },
            rows,
            codes,
            fills,
        }
    }
}

fn name_as_it_runs(what: &mut What, renames: &BTreeMap<String, String>) {
    if let What::Program { name, .. } | What::View { name, .. } = what {
        *name = names::runs_as(name, renames).to_owned();
    }
}

/// What each network said of a code, by its link.
pub type Origins = BTreeMap<(LinkId, String), Origin>;

fn codes_here<'a>(
    runs: &'a BTreeMap<String, Runs>,
    app: &str,
) -> impl Iterator<Item = &'a str> + use<'a> {
    let runs = runs.get(app).into_iter();
    let codes = runs.flat_map(|runs| {
        let before = runs.before.as_ref().map(|before| before.code.as_str());
        [Some(runs.code.as_str()), before]
    });
    codes.flatten().filter(|code| !code.is_empty())
}

fn releases(
    latest: &[release_contract::Newest],
    runs: &BTreeMap<String, Runs>,
    origins: &Origins,
) -> BTreeMap<String, Release> {
    let of_an_app = |newest: &release_contract::Newest| {
        let (link, released) = (newest.arrival.link, &newest.arrival.released);
        let app = released_code(&released.what).map(|(app, _)| app);
        let app = app.unwrap_or_default();
        let numbered = codes_here(runs, &app).filter_map(move |code| {
            let n = origins.get(&(link, code.to_owned()))?;
            let n = n.on(&released.channel)?;
            let channel = released.channel.clone();
            Some((code.to_owned(), Release { link, channel, n }))
        });
        numbered.collect::<Vec<_>>()
    };
    latest.iter().flat_map(of_an_app).collect()
}

/// What the numbers of a channel say of a release beside the code it would replace.
#[derive(PartialEq, Eq)]
enum Order {
    Newer,
    Older,
    Unknown,
}

fn order(arrived: &Arrival, origin: Option<&Origin>) -> Order {
    let released = &arrived.released;
    let Some(origin) = origin else {
        return Order::Newer;
    };
    match origin.on(&released.channel) {
        Some(n) if n < released.n => Order::Newer,
        Some(_) => Order::Older,
        None => Order::Unknown,
    }
}

fn updates(
    latest: Vec<release_contract::Newest>,
    runs: &BTreeMap<String, Runs>,
    origins: &Origins,
) -> (Vec<Update>, Vec<Came>) {
    let mut chosen = BTreeMap::new();
    let mut choices = Vec::new();
    for newest in latest {
        let code = came(&newest.arrival.released.what);
        let Some(update) = update(newest, runs, origins) else {
            continue;
        };
        let live = runs.get(&update.app);
        let same_kind = code.as_ref().zip(live);
        let fits = same_kind.is_some_and(|(code, live)| code.is_view == live.is_view);
        let place = chosen.entry(update.app.clone());
        let (at, matched) = place.or_insert((choices.len(), fits));
        let choice = (update, code);
        let better = fits && !*matched;
        if *at == choices.len() {
            choices.push(choice);
        } else if better {
            choices[*at] = choice;
            *matched = true;
        }
    }
    let mut updates = Vec::new();
    let mut codes = Vec::new();
    for (update, code) in choices {
        if update.is_here {
            codes.extend(code);
        }
        updates.push(update);
    }
    (updates, codes)
}

fn update(
    newest: release_contract::Newest,
    runs: &BTreeMap<String, Runs>,
    origins: &Origins,
) -> Option<Update> {
    let arrived = newest.arrival;
    let what = &arrived.released.what;
    let (app, code) = released_code(what)?;
    let live = runs.get(&app).map(|runs| runs.code.as_str());
    let origin = live.and_then(|live| origins.get(&(arrived.link, live.to_owned())));
    let order = order(&arrived, origin);
    let brings_nothing_new = live == Some(code.as_str()) || order == Order::Older;
    let is_passed_over = brings_nothing_new || app == old_page::ID;
    if is_passed_over {
        return None;
    }
    Some(Update {
        app,
        code,
        arrival: arrived.n,
        link: arrived.link,
        is_here: is_here(&arrived.state, what),
        changes_settings: changes_settings(what),
        stands: stands(&arrived.state)?,
        channel: arrived.released.channel,
        release: arrived.released.n,
        note: arrived.released.note,
        yours: newest.gives_go,
        may_be_older: order == Order::Unknown,
    })
}

fn is_here(state: &State, what: &What) -> bool {
    let is_held = match state {
        State::ReadyToSet
        | State::Scheduled { .. }
        | State::SetRefused { .. }
        | State::NotLanded { .. }
        | State::Review { .. } => true,
        State::Announced
        | State::Requesting
        | State::Held
        | State::Failed { .. }
        | State::Withdrawn
        | State::Landed
        | State::Superseded => false,
    };
    is_held && !changes_settings(what)
}

fn changes_settings(what: &What) -> bool {
    match what {
        What::Program { params, .. } => *params != Params::Kept,
        What::View { .. } | What::Core { .. } | What::Web { .. } => false,
    }
}

fn came(what: &What) -> Option<Came> {
    let (name, code, is_view) = match what {
        What::Program { name, code, .. } => (name, code, false),
        What::View { name, code } => (name, code, true),
        What::Core { .. } | What::Web { .. } => return None,
    };
    Some(Came {
        id: name.clone(),
        code: schedule_view::code_id(&code.blob),
        len: code.len,
        is_view,
    })
}

async fn roles_filled(
    host: &Host,
    latest: &[release_contract::Newest],
) -> BTreeMap<String, Vec<String>> {
    let arrived = latest.iter().map(|newest| &newest.arrival);
    let here = arrived.filter(|arrived| is_here(&arrived.state, &arrived.released.what));
    let codes = here.filter_map(|arrived| Some(came(&arrived.released.what)?.code));
    let filled = codes.map(|code| async move { (fills(host, &code).await, code) });
    let filled = join_all(filled).await.into_iter();
    let filled = filled.filter(|(fills, _)| !fills.is_empty());
    filled.map(|(fills, code)| (code, fills)).collect()
}

async fn fills(host: &Host, code: &str) -> Vec<String> {
    let asked = SectionAsk {
        id: code.to_owned(),
        name: requires::SECTION.to_owned(),
    };
    let held = host.ask::<BlobSection>(asked).await.ok().flatten();
    let section = held.and_then(|held| held.section);
    let stated = section.and_then(|section| requires::read(&section).ok());
    stated.map(|stated| stated.fills).unwrap_or_default()
}

fn web_app(latest: &[release_contract::Newest]) -> Vec<Offered> {
    let rows = latest.iter();
    let rows = rows.filter_map(|newest| match &newest.arrival.released.what {
        What::Web { code } => Some(web_app::row(schedule_view::code_id(&code.blob), code.len)),
        What::Core { .. } | What::Program { .. } | What::View { .. } => None,
    });
    rows.collect()
}

fn released_code(what: &What) -> Option<(String, String)> {
    let code_id = |code: &release_contract::Code| schedule_view::code_id(&code.blob);
    Some(match what {
        What::Program { name, code, .. } | What::View { name, code } => {
            (name.clone(), code_id(code))
        }
        What::Web { code } => (web_app::ID.to_owned(), code_id(code)),
        What::Core { .. } => return None,
    })
}

fn stands(state: &State) -> Option<Stands> {
    Some(match state {
        State::Announced | State::Withdrawn => Stands::Waits,
        State::Failed { why } => Stands::Failed(why.clone()),
        State::Requesting => Stands::Fetching,
        State::Held => Stands::Setting,
        State::Scheduled { at } => Stands::Lands(*at),
        State::SetRefused { why } => Stands::Refused(why.clone()),
        State::NotLanded { why } => Stands::NotLanded(why.clone()),
        State::ReadyToSet => Stands::ReadyToSet,
        State::Review { why, .. } => Stands::Review(why.clone()),
        State::Landed | State::Superseded => return None,
    })
}
