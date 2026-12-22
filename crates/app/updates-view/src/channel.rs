//! The updates release holds for what runs: each subject's newest arrival whose code is not the
//! live code, and saying go to every one that waits for the reader's (README).
use std::collections::BTreeMap;

use release_contract::Contract as Release;
use serde::{Deserialize, Serialize};
use view::methods::catalog::Offered;
use view::methods::{Submit, Submitted};
use view::prelude::*;

use crate::pack::Runs;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channels {
    pub offered: Vec<Offered>,
    pub runs: BTreeMap<String, Runs>,
    pub follows: bool,
    pub updates: Vec<Update>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Update {
    pub app: String,
    pub code: String,
    pub channel: String,
    pub release: u64,
    pub note: String,
    pub stands: Stands,
    pub waits: bool,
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

impl Update {
    pub fn goes_by_update_all(&self) -> bool {
        self.waits && self.yours
    }
}

pub async fn read(
    host: &Host,
    account: Option<u64>,
    offered: Vec<Offered>,
    runs: BTreeMap<String, Runs>,
) -> Result<Channels, Error> {
    let every = |after| release_contract::PageRequest {
        after,
        ..release_contract::PageRequest::every()
    };
    let latest = host
        .query_all(|after| release_contract::ask::Latest {
            page: every(after),
            asker: account,
        })
        .await?;
    let mut updates = Vec::new();
    for newest in latest {
        let arrived = newest.arrival;
        let Some((app, code)) = released_code(&arrived.released.what) else {
            continue;
        };
        let runs_it = runs.get(&app).is_some_and(|runs| runs.code == code);
        if runs_it {
            continue;
        }
        let Some(stands) = stands(&arrived.state) else {
            continue;
        };
        updates.push(Update {
            app,
            code,
            channel: arrived.released.channel,
            release: arrived.released.n,
            note: arrived.released.note,
            stands,
            waits: newest.waits_for_go,
            yours: newest.gives_go,
        });
    }
    let first = release_contract::ask::Follows {
        page: release_contract::PageRequest::first(1),
    };
    let follows = !host.query(first).await?.items.is_empty();
    Ok(Channels {
        offered,
        runs,
        follows,
        updates,
    })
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
