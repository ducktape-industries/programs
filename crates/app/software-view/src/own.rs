//! The apps this network made itself: which of those that run, come or were asked for they are, and the
//! code each comes to run, offered as the code of every other app is (README).
use std::collections::{BTreeMap, BTreeSet};

use schedule_view::Offered;
use serde::{Deserialize, Serialize};

use crate::pack::{Checked, Pack, Stands, namespace};

/// Who makes the apps that are offered here, by the word before the `/` in their names. An app of
/// anybody else's is one this network made itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Providers {
    publishers: BTreeSet<String>,
    /// What an app of theirs runs under where this network gave it another name.
    renamed: BTreeSet<String>,
}

/// A file the reader chose for an app this network made, its code on the network already.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    pub app: String,
    pub code: String,
    pub file: String,
    pub len: u64,
    pub roles: Vec<String>,
    pub needs: Vec<String>,
}

impl Providers {
    /// None where no name that is offered is known, so that nothing tells the apps apart.
    pub fn of(names: &BTreeSet<String>, renames: &BTreeMap<String, String>) -> Option<Self> {
        if names.is_empty() {
            return None;
        }
        let publishers = names.iter().filter_map(|name| namespace(name));
        let theirs = Self {
            publishers: publishers.map(str::to_owned).collect(),
            renamed: BTreeSet::new(),
        };
        let renamed = renames.iter().filter(|(from, _)| theirs.provide(from));
        let renamed = renamed.map(|(_, to)| to.clone()).collect();
        Some(Self { renamed, ..theirs })
    }

    /// A name without a `/` is one the network was founded with.
    fn provide(&self, id: &str) -> bool {
        let is_theirs = namespace(id).is_none_or(|publisher| self.publishers.contains(publisher));
        is_theirs || self.renamed.contains(id)
    }
}

impl Checked {
    /// Whether it changes `app` and nothing beside it: no other app, nothing it may do on a node, and no
    /// way for a linked network to reach it.
    pub fn is_only(&self, app: &str) -> bool {
        let brings_more = [
            self.apps.iter().any(|other| other != app),
            self.after.values().any(|firsts| !firsts.is_empty()),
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
            self.coming(id).is_some(),
            self.vote_to_remove(id).is_some(),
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
        let ids = self.runs.keys().chain(lands).chain(asked);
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
