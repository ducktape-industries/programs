//! What the followed networks sent for what runs: each subject's newest release whose code is not the
//! live code, which of them this network holds the bytes of, and who may have it fetch the rest (README).
use std::collections::{BTreeMap, BTreeSet};

use release_contract::{Follow, LinkId, Params, State, What};
use releaser::Releaser;
use serde::{Deserialize, Serialize};
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::pack::{Pack, Runs};
use crate::{names, old_page, web_app};

/// What release answered of what others sent this network, and of whom it follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sent {
    pub releaser: Releaser,
    pub latest: Vec<release_contract::Newest>,
    pub follows: Vec<Follow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channels {
    pub releaser: Releaser,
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

/// What the page makes of what others sent, beside what runs.
pub struct Brought {
    pub channels: Channels,
    pub rows: Vec<Offered>,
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
            let web = pack.by_vote(web_app::ID);
            update.app != web_app::ID || web.is_some_and(|web| web.goes.is_some())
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
    Ok(Some(Sent {
        latest,
        follows: follows.await?,
        releaser,
    }))
}

impl Sent {
    pub fn unread(releaser: Releaser) -> Self {
        Self {
            releaser,
            latest: Vec::new(),
            follows: Vec::new(),
        }
    }

    pub fn beside(
        self,
        runs: &BTreeMap<String, Runs>,
        renames: &BTreeMap<String, String>,
    ) -> Brought {
        let Self {
            releaser,
            mut latest,
            follows,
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
        let codes = latest.iter();
        let codes = codes.filter_map(|newest| came(&newest.arrival.released.what));
        let codes = codes.collect();
        let updates = latest.into_iter();
        let updates = updates.filter_map(|newest| update(newest, runs));
        Brought {
            channels: Channels {
                releaser,
                follows: !follows.is_empty(),
                updates: updates.collect(),
            },
            rows,
            codes,
        }
    }
}

fn name_as_it_runs(what: &mut What, renames: &BTreeMap<String, String>) {
    if let What::Program { name, .. } | What::View { name, .. } = what {
        *name = names::runs_as(name, renames).to_owned();
    }
}

fn update(newest: release_contract::Newest, runs: &BTreeMap<String, Runs>) -> Option<Update> {
    let arrived = newest.arrival;
    let what = &arrived.released.what;
    let (app, code) = released_code(what)?;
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
