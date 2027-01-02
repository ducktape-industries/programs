//! The apps this network made itself: which of those that run, come or were asked for they are, and the
//! code each comes to run, offered as the code of every other app is (README).
use std::collections::{BTreeMap, BTreeSet};

use profile_trait::{Publisher, UNLESS_NAMED, Value};
use schedule_view::Offered;
use serde::{Deserialize, Serialize};
use view::Host;
use view::host::Error;

use crate::names::{self, Introduction};
use crate::pack::{Checked, Pack, Stands, namespace};

/// Who makes the apps that are offered here, by the word before the `/` in their names. An app of
/// anybody else's is one this network made itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Providers {
    publishers: BTreeSet<String>,
    /// What this network runs a name under that it gave another.
    #[serde(default)]
    renames: BTreeMap<String, String>,
}

/// A file the reader chose for an app this network makes itself, its code on the network already.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub app: String,
    pub code: String,
    pub file: String,
    pub len: u64,
    pub roles: Vec<String>,
    pub needs: Vec<String>,
    /// What the code says of an app that does not run yet.
    pub introduction: Option<Introduction>,
}

pub async fn guide(host: Host) -> Result<String, Error> {
    let entries = match host.query(Publisher::asked()).await {
        Err(refused) if refused.code == abi::reason::UNSUPPORTED => Vec::new(),
        entries => entries?,
    };
    Publisher::answered(entries.clone())?;
    let site = match entries.first().and_then(Option::as_ref) {
        Some(Value::Text(site)) => site,
        _ => UNLESS_NAMED,
    };
    Ok(format!("{site}/docs/make-a-tool"))
}

impl Providers {
    pub fn of(names: &BTreeSet<String>, renames: &BTreeMap<String, String>) -> Self {
        let publishers = names.iter().filter_map(|name| namespace(name));
        Self {
            publishers: publishers.map(str::to_owned).collect(),
            renames: renames.clone(),
        }
    }

    pub fn with_renames(self, renames: &BTreeMap<String, String>) -> Self {
        Self {
            renames: renames.clone(),
            ..self
        }
    }

    /// A name without a `/` is one the network was founded with.
    fn provide(&self, id: &str) -> bool {
        let is_theirs = |name: &str| {
            namespace(name).is_none_or(|publisher| self.publishers.contains(publisher))
        };
        let mut renames = self.renames.iter();
        is_theirs(id) || renames.any(|(from, to)| to == id && is_theirs(from))
    }
}

impl Checked {
    /// Whether it changes `app` and nothing beside it: no other app, nothing it may do on a node, and no
    /// way for a linked network to reach it.
    pub fn is_only(&self, app: &str) -> bool {
        let brings_more = [
            self.apps.iter().any(|other| other != app),
            self.allows.values().any(|row| row.vote().is_some()),
            !self.every_link.of(app).is_empty(),
        ];
        !brings_more.contains(&true)
    }
}

impl Pack {
    pub fn is_own(&self, id: &str) -> bool {
        self.own.contains(id)
    }

    /// What an app this network makes itself is run under, by the name its code states. None for a name
    /// that is not this network's to give.
    pub fn own_name<'a>(&'a self, stated: &'a str) -> Option<&'a str> {
        let providers = self.providers.as_ref()?;
        let name = names::runs_as(stated, &providers.renames);
        let comes_from_outside = [
            providers.provide(name),
            self.offer(name).is_some_and(|_| !self.is_own(name)),
            self.runs_otherwise_named(stated).is_some(),
        ];
        (!comes_from_outside.contains(&true)).then_some(name)
    }

    /// The name to call an app by in its own row and its own pane, where the page says beside it whose it
    /// is. Anywhere else it goes by `title`, since an app that is offered here may have the same name.
    pub fn called<'a>(&'a self, id: &'a str) -> &'a str {
        match self.is_own(id) {
            true => self.words(id).name,
            false => self.title(id),
        }
    }

    /// Whether nothing is under way for an app that runs: no change to come, none asked for, no file
    /// chosen.
    pub fn is_at_rest(&self, id: &str) -> bool {
        let is_under_way = [
            self.unread.is_some(),
            self.stands(id) != Stands::Same,
            self.change_is_pending(id),
        ];
        self.runs.contains_key(id) && !is_under_way.contains(&true)
    }

    /// Offers each app this network made in the code it comes to run, `chosen` among them.
    pub fn chooses(&mut self, chosen: Option<Chosen>) {
        let own = &self.own;
        self.offered.retain(|app| !own.contains(&app.id));
        self.chosen = chosen;
        self.own = self.made_here();
        let offers: Vec<Offered> = self.own.iter().map(|id| self.own_offer(id)).collect();
        self.offered.extend(offers);
    }

    fn made_here(&self) -> BTreeSet<String> {
        let Some(providers) = &self.providers else {
            return BTreeSet::new();
        };
        let lands = self.landing.iter().map(|landing| &landing.app);
        let asked = self.votes.iter().flat_map(|voted| voted.apps());
        let chosen = self.chosen.iter().map(|chosen| &chosen.app);
        let ids = self.runs.keys().chain(lands).chain(asked).chain(chosen);
        let ids = ids.filter(|id| !providers.provide(id) && self.offer(id).is_none());
        ids.cloned().collect()
    }

    /// What is decided comes before what the reader chose, and that before what was asked for.
    fn own_offer(&self, id: &str) -> Offered {
        let runs = self.runs.get(id);
        let live = runs.map(|runs| runs.code.as_str());
        let is_new = |code: &&str| Some(*code) != live;
        let chosen = self.chosen.as_ref().filter(|chosen| chosen.app == id);
        let chosen = chosen.filter(|chosen| is_new(&chosen.code.as_str()));
        let decided = self.code(id).filter(is_new);
        let asked = || self.votes.iter().flat_map(|voted| voted.codes_for(id));
        let code = decided
            .or(chosen.map(|chosen| chosen.code.as_str()))
            .or_else(|| asked().find(is_new))
            .or(live)
            .unwrap_or_default();
        let before = self.may_go_back(id);
        let goes_back = before.is_some_and(|before| before.code == code);
        let stated = chosen.filter(|chosen| chosen.code == code && !goes_back);
        Offered {
            id: id.to_owned(),
            code: code.to_owned(),
            view: runs.is_some_and(|runs| runs.is_view),
            roles: stated.map_or_else(Vec::new, |chosen| chosen.roles.clone()),
            needs: stated.map_or_else(Vec::new, |chosen| chosen.needs.clone()),
            ..Offered::default()
        }
    }
}
