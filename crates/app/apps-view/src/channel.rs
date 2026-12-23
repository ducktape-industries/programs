//! The updates release holds for what runs: each subject's newest arrival whose code is not the
//! live code, who reviews one held for review, and saying go to one or to every one that waits (README).
use std::collections::BTreeMap;

use release_contract::Contract as Release;
use serde::{Deserialize, Serialize};
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::pack::Runs;
use crate::{names, old_page};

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

impl Channels {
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
) -> Result<Channels, Error> {
    let latest = host
        .query_all(|after| release_contract::ask::Latest {
            page: every(after),
            asker: account,
        })
        .await?;
    let followed = host
        .query_all(|after| release_contract::ask::Follows { page: every(after) })
        .await?;
    let mut updates = Vec::new();
    for newest in latest {
        let arrived = newest.arrival;
        let Some((named, code)) = released_code(&arrived.released.what) else {
            continue;
        };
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
    Ok(Channels {
        follows: !followed.is_empty(),
        updates,
    })
}

async fn name(host: &Host, number: u64) -> Result<String, Error> {
    let asked = identity_contract::ask::Profile { number };
    let profile = host.query(asked).await?;
    Ok(profile.map_or_else(|| format!("account {number}"), |profile| profile.name))
}

fn released_code(what: &release_contract::What) -> Option<(String, String)> {
    let (name, code) = match what {
        release_contract::What::Program { name, code, .. } => (name, code),
        release_contract::What::View { name, code } => (name, code),
        release_contract::What::Core { .. } | release_contract::What::Web { .. } => return None,
    };
    Some((name.clone(), schedule_view::code_id(&code.blob)))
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
