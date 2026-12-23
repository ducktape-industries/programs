//! What the followed networks sent for what runs: each subject's newest release whose code is not the
//! live code, which of them this network holds the bytes of, and fetching the rest (README).
use std::collections::{BTreeMap, BTreeSet};

use release_contract::{Contract as Release, Follow, LinkId, Op, Params, State, What};
use schedule_view::Step;
use serde::{Deserialize, Serialize};
use view::methods::Submit;
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform, Offered};
use view::prelude::*;

use crate::core_row::{self, Newest};
use crate::pack::{Pack, Runs};
use crate::{names, old_page, web_app};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channels {
    pub follows: bool,
    pub updates: Vec<Update>,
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

/// What a page on a network that runs release reads of what others sent it.
#[derive(Default)]
pub struct Brought {
    pub channels: Channels,
    pub follows: Vec<Follow>,
    pub rows: Vec<Offered>,
    pub core: Option<Newest>,
    codes: Vec<Came>,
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
        let is_here = |came: &&Came| self.channels.update(&came.id).is_some_and(|it| it.is_here);
        let (as_run, _) = names::as_run_here(offered.clone(), runs, renames);
        for came in self.codes.iter().filter(is_here) {
            let at = as_run.iter().position(|app| app.id == came.id);
            let at = at.unwrap_or_else(|| {
                offered.push(Offered {
                    id: came.id.clone(),
                    title: came.id.clone(),
                    summary: came.id.clone(),
                    ..Offered::default()
                });
                offered.len() - 1
            });
            let app = &mut offered[at];
            app.code = came.code.clone();
            app.code_len = came.len;
            app.view = came.is_view;
        }
        offered
    }
}

impl Channels {
    /// Leaves out what goes up by a vote of its own where the network has it already, or knows no
    /// such vote.
    pub fn beside(mut self, pack: &Pack) -> Self {
        self.updates.retain(|update| {
            let goes_by_vote = [web_app::ID, core_row::ID].contains(&update.app.as_str());
            let item = pack.by_vote(&update.app);
            !goes_by_vote || item.is_some_and(|item| item.goes.is_some())
        });
        self
    }

    pub fn update(&self, app: &str) -> Option<&Update> {
        self.updates.iter().find(|update| update.app == app)
    }

    pub fn arrivals_of(&self, apps: &[&str]) -> Vec<u64> {
        let updates = self.updates.iter();
        updates
            .filter(|update| apps.contains(&update.app.as_str()))
            .map(|update| update.arrival)
            .collect()
    }
}

impl Update {
    pub fn waits_to_be_fetched(&self) -> bool {
        matches!(self.stands, Stands::Waits | Stands::Failed(_))
    }

    pub fn is_the_readers_to_fetch(&self) -> bool {
        self.waits_to_be_fetched() && self.yours
    }
}

pub fn every(after: Option<Vec<u8>>) -> release_contract::PageRequest {
    release_contract::PageRequest {
        after,
        ..release_contract::PageRequest::every()
    }
}

pub async fn read(
    host: &Host,
    account: Option<u64>,
    runs: &BTreeMap<String, Runs>,
    renames: &BTreeMap<String, String>,
) -> Result<Brought, Error> {
    let mut latest = host
        .query_all(|after| release_contract::ask::Latest {
            page: every(after),
            asker: account,
        })
        .await?;
    let follows = host
        .query_all(|after| release_contract::ask::Follows { page: every(after) })
        .await?;
    latest.retain(|newest| {
        let sent = (newest.arrival.link, &newest.arrival.released.channel);
        let mut follows = follows.iter();
        follows.any(|follow| (follow.link, &follow.channel) == sent)
    });
    for newest in &mut latest {
        name_as_it_runs(&mut newest.arrival.released.what, renames);
    }
    let (rows, core) = by_vote(host, &latest, runs).await;
    let codes = latest.iter();
    let codes = codes.filter_map(|newest| came(&newest.arrival.released.what));
    let codes = codes.collect();
    let updates = latest.into_iter();
    let updates = updates.filter_map(|newest| update(newest, runs));
    Ok(Brought {
        channels: Channels {
            follows: !follows.is_empty(),
            updates: updates.collect(),
        },
        follows,
        rows,
        core,
        codes,
    })
}

fn name_as_it_runs(what: &mut What, renames: &BTreeMap<String, String>) {
    if let What::Program { name, .. } | What::View { name, .. } = what {
        *name = names::runs_as(name, renames).to_owned();
    }
}

fn update(newest: release_contract::Newest, runs: &BTreeMap<String, Runs>) -> Option<Update> {
    let arrived = newest.arrival;
    let what = &arrived.released.what;
    let (app, code) = released_code(what);
    let runs_it = runs.get(&app).is_some_and(|runs| runs.code == code);
    let is_passed_over = runs_it || app == old_page::ID;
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

async fn by_vote(
    host: &Host,
    latest: &[release_contract::Newest],
    runs: &BTreeMap<String, Runs>,
) -> (Vec<Offered>, Option<Newest>) {
    let (mut rows, mut newest_core) = (Vec::new(), None);
    let valset_is_newer = latest.iter().any(|newest| {
        let (app, code) = released_code(&newest.arrival.released.what);
        let runs_another = runs.get(&app).is_some_and(|runs| runs.code != code);
        app == valset_contract::PROGRAM && runs_another
    });
    for newest in latest {
        match &newest.arrival.released.what {
            What::Web { code } => {
                let row = web_app::row(schedule_view::code_id(&code.blob), code.len);
                rows.push(row);
            }
            What::Core {
                protocol,
                platforms,
            } => {
                let core = released_core(host, *protocol, platforms).await;
                rows.push(core_row::row());
                newest_core = Some(Newest {
                    valset_is_newer,
                    ..core
                });
            }
            What::Program { .. } | What::View { .. } => {}
        }
    }
    (rows, newest_core)
}

async fn released_core(
    host: &Host,
    protocol: u64,
    platforms: &[release_contract::Platform],
) -> Newest {
    let binary = |code: &release_contract::Code| CoreBinary {
        blob: schedule_view::code_id(&code.blob),
        len: code.len,
    };
    let platforms = platforms.iter().map(|platform| CorePlatform {
        name: platform.name.clone(),
        node: binary(&platform.node),
        halo: binary(&platform.halo),
    });
    let here = core_row::newest(host).await.unwrap_or_default();
    Newest {
        offer: CoreOffer {
            commit: None,
            platforms: platforms.collect(),
            ..here.offer
        },
        protocol: Some(protocol),
        ..Newest::default()
    }
}

fn released_code(what: &What) -> (String, String) {
    let code_id = |code: &release_contract::Code| schedule_view::code_id(&code.blob);
    match what {
        What::Program { name, code, .. } | What::View { name, code } => {
            (name.clone(), code_id(code))
        }
        What::Web { code } => (web_app::ID.to_owned(), code_id(code)),
        What::Core { .. } => (core_row::ID.to_owned(), String::new()),
    }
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

pub async fn fetch(host: Host, bulks: bool, arrivals: Vec<u64>) -> Result<Vec<String>, Error> {
    let goes = arrivals.into_iter().map(|arrival| Op::Go { arrival });
    let goes: Vec<Op> = goes.collect();
    let go_as_one = bulks && goes.len() > 1;
    if go_as_one {
        let step = |go| schedule_view::step(release_contract::PROGRAM, abi::encode(go));
        let steps = goes.iter().map(|go| Step::Own(step(go))).collect();
        let sent = schedule_view::send_whole(&host, steps, Vec::new()).await;
        return Ok(sent.err().map(|undone| undone.why).into_iter().collect());
    }
    let mut problems = Vec::new();
    for go in goes {
        problems.extend(design::failure(&host.ask::<Submit<Release>>(go).await));
    }
    Ok(problems)
}
