//! The updates release holds for what runs: each subject's newest arrival whose code is not the
//! live code, who reviews one held for review, and saying go to one or to every one that waits (README).
use std::collections::BTreeMap;

use release_contract::Contract as Release;
use serde::{Deserialize, Serialize};
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform, Offered};
use view::methods::{Submit, Submitted};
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
    pub channel: String,
    pub release: u64,
    pub note: String,
    pub stands: Stands,
    pub waits: bool,
    pub yours: bool,
    pub reviewer: Option<String>,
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

/// What the channels brought that goes up by the validators' vote on it: its rows, and the core.
#[derive(Default)]
pub struct Brought {
    pub rows: Vec<Offered>,
    pub core: Option<Newest>,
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
}

impl Update {
    pub fn goes_by_the_reader(&self) -> bool {
        self.waits && self.yours
    }
}

fn every(after: Option<Vec<u8>>) -> release_contract::PageRequest {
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
) -> Result<(Channels, Brought), Error> {
    let latest = host
        .query_all(|after| release_contract::ask::Latest {
            page: every(after),
            asker: account,
        })
        .await?;
    let followed = host
        .query_all(|after| release_contract::ask::Follows { page: every(after) })
        .await?;
    let brought = brought(host, &latest, runs).await;
    let mut updates = Vec::new();
    for newest in latest {
        let arrived = newest.arrival;
        let (named, code) = released_code(&arrived.released.what);
        let app = names::runs_as(&named, renames).to_owned();
        let runs_it = runs.get(&app).is_some_and(|runs| runs.code == code);
        let is_passed_over = runs_it || app == old_page::ID;
        if is_passed_over {
            continue;
        }
        let Some(stands) = stands(&arrived.state) else {
            continue;
        };
        let its_channel = |follow: &&release_contract::Follow| {
            (follow.link, &follow.channel) == (arrived.link, &arrived.released.channel)
        };
        let told = followed.iter().find(its_channel);
        let told = told.and_then(|follow| follow.ring);
        let reviewer = match (&stands, told) {
            (Stands::Review(_), Some(account)) => Some(name(host, account).await?),
            _ => None,
        };
        updates.push(Update {
            app,
            code,
            arrival: arrived.n,
            channel: arrived.released.channel,
            release: arrived.released.n,
            note: arrived.released.note,
            stands,
            waits: newest.waits_for_go,
            yours: newest.gives_go,
            reviewer,
        });
    }
    let channels = Channels {
        follows: !followed.is_empty(),
        updates,
    };
    Ok((channels, brought))
}

async fn brought(
    host: &Host,
    latest: &[release_contract::Newest],
    runs: &BTreeMap<String, Runs>,
) -> Brought {
    let mut brought = Brought::default();
    let valset_is_newer = latest.iter().any(|newest| {
        let (app, code) = released_code(&newest.arrival.released.what);
        let runs_another = runs.get(&app).is_some_and(|runs| runs.code != code);
        app == valset_contract::PROGRAM && runs_another
    });
    for newest in latest {
        match &newest.arrival.released.what {
            release_contract::What::Web { code } => {
                let row = web_app::row(schedule_view::code_id(&code.blob), code.len);
                brought.rows.push(row);
            }
            release_contract::What::Core {
                protocol,
                platforms,
            } => {
                let core = released_core(host, *protocol, platforms).await;
                brought.rows.push(core_row::row());
                brought.core = Some(Newest {
                    valset_is_newer,
                    ..core
                });
            }
            release_contract::What::Program { .. } | release_contract::What::View { .. } => {}
        }
    }
    brought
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

async fn name(host: &Host, number: u64) -> Result<String, Error> {
    let asked = identity_contract::ask::Profile { number };
    let profile = host.query(asked).await?;
    Ok(profile.map_or_else(|| format!("account {number}"), |profile| profile.name))
}

fn released_code(what: &release_contract::What) -> (String, String) {
    let code_id = |code: &release_contract::Code| schedule_view::code_id(&code.blob);
    match what {
        release_contract::What::Program { name, code, .. }
        | release_contract::What::View { name, code } => (name.clone(), code_id(code)),
        release_contract::What::Web { code } => (web_app::ID.to_owned(), code_id(code)),
        release_contract::What::Core { .. } => (core_row::ID.to_owned(), String::new()),
    }
}

fn stands(state: &release_contract::State) -> Option<Stands> {
    use release_contract::State;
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

pub async fn go(host: &Host, arrival: u64) -> Option<String> {
    let go = release_contract::Op::Go { arrival };
    design::failure(&host.ask::<Submit<Release>>(go).await)
}

pub async fn go_latest(host: &Host) -> Result<Option<String>, Error> {
    let mut after = None;
    loop {
        let sent = host
            .ask::<Submit<Release>>(release_contract::Op::GoLatest { after })
            .await;
        if let Some(problem) = design::failure(&sent) {
            return Ok(Some(problem));
        }
        let Ok(Submitted::Applied { output, .. }) = sent else {
            return Ok(None);
        };
        after = abi::decode::<Option<String>>(&output)
            .map_err(|refusal| view::host::malformed(refusal.sentence))?;
        if after.is_none() {
            return Ok(None);
        }
    }
}
