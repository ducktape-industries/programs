//! What the page lists: the apps this node's pack offers beside what the network runs, and, where it
//! runs release, the updates its channels hold in place of the pack's (README).
use std::collections::BTreeMap;

use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::channel::{self, Channels, Update};
use crate::core_row::{self, Newest};
use crate::pack::{Pack, Runs, Stands};
use crate::{names, pack, web_app};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub pack: Pack,
    pub channels: Option<Channels>,
}

impl Shelf {
    pub fn runs(&self, id: &str) -> bool {
        self.pack.runs.contains_key(id)
    }

    pub fn title<'a>(&'a self, id: &'a str) -> &'a str {
        let offer = self.pack.offer(id);
        let offer = offer.or_else(|| self.pack.runs_otherwise_named(id));
        offer.map_or(id, |offer| offer.title.as_str())
    }

    pub fn summary<'a>(&'a self, id: &'a str) -> &'a str {
        self.pack
            .offer(id)
            .map_or(id, |offer| offer.summary.as_str())
    }

    pub fn released(&self, id: &str) -> Option<&Update> {
        self.channels.as_ref()?.update(id)
    }

    /// Whether the validators vote on it here now: what a channel brings waits until it is fetched.
    fn is_voted_here(&self, id: &str) -> bool {
        let is_fetched = |update: &Update| update.stands == channel::Stands::ReadyToSet;
        self.pack.by_vote(id).is_some() && self.released(id).is_none_or(is_fetched)
    }

    pub fn packed(&self, id: &str) -> Option<Stands> {
        let is_the_packs = self.is_voted_here(id) || !self.pack.is_releases(id);
        let stands = self.pack.stands(id);
        let has_nothing_new = [
            Stands::Same,
            Stands::NotOffered,
            Stands::Unread,
            Stands::OtherwiseNamed,
        ];
        let is_new = !has_nothing_new.contains(&stands);
        (is_the_packs && is_new && self.runs(id)).then_some(stands)
    }

    pub fn is_update(&self, id: &str) -> bool {
        self.released(id).is_some() || self.packed(id).is_some()
    }

    pub fn apps(&self) -> Vec<&str> {
        let offered = self.pack.offered.iter().map(|app| app.id.as_str());
        let released = self.channels.iter().flat_map(|channels| &channels.updates);
        let not_offered = released
            .map(|update| update.app.as_str())
            .filter(|id| self.pack.offer(id).is_none());
        offered.chain(not_offered).collect()
    }

    pub fn outdated(&self) -> Vec<String> {
        let apps = self.apps().into_iter();
        apps.filter(|id| self.packed(id) == Some(Stands::Differs))
            .map(str::to_owned)
            .collect()
    }

    pub fn released_to_go(&self) -> usize {
        let updates = self.channels.iter().flat_map(|channels| &channels.updates);
        updates.filter(|update| update.goes_by_the_reader()).count()
    }
}

async fn roster(host: &Host) -> Result<(u64, BTreeMap<String, Runs>), Error> {
    let (height, programs, views) = host.query(programs_contract::ask::Roster).await?;
    let programs = programs.into_iter().map(|entry| {
        let runs = Runs {
            code: schedule_view::code_id(&entry.code),
            params: entry.params,
        };
        (entry.program, runs)
    });
    let views = views.into_iter().map(|view| {
        let runs = Runs {
            code: schedule_view::code_id(&view.view),
            params: Vec::new(),
        };
        (view.name, runs)
    });
    Ok((height, programs.chain(views).collect()))
}

pub async fn read_again(host: &Host, reader: &Reader, shown: Pack) -> Result<Pack, Error> {
    let (height, runs) = roster(host).await?;
    let renames = names::renames(host, height).await?;
    let offered = shown.as_the_node_offers();
    pack::read(host, reader, height, offered, shown.newest, runs, &renames).await
}

/// The core the connected node's own channel offers, and its row where the app can say one.
async fn newest(host: &Host, offered: &[Offered], runs: &BTreeMap<String, Runs>) -> Option<Newest> {
    let valset = offered
        .iter()
        .find(|app| app.id == valset_contract::PROGRAM);
    let live = runs.get(valset_contract::PROGRAM);
    let differs = |(offered, runs): (&Offered, &Runs)| offered.code != runs.code;
    Some(Newest {
        valset_is_newer: valset.zip(live).is_some_and(differs),
        ..core_row::newest(host).await?
    })
}

pub async fn read(host: Host, reader: Reader) -> Result<Shelf, Error> {
    let mut offered = schedule_view::offered(&host).await?;
    let (height, runs) = roster(&host).await?;
    let renames = names::renames(&host, height).await?;
    let mut channels = None;
    let newest = match runs.contains_key(release_contract::PROGRAM) {
        true => {
            let (followed, brought) = channel::read(&host, reader.account, &runs, &renames).await?;
            channels = Some(followed);
            offered.splice(0..0, brought.rows);
            brought.core
        }
        false => {
            offered.extend(web_app::offered(&host).await?);
            let newest = newest(&host, &offered, &runs).await;
            offered.splice(0..0, newest.is_some().then(core_row::row));
            newest
        }
    };
    let pack = pack::read(&host, &reader, height, offered, newest, runs, &renames).await?;
    Ok(Shelf {
        channels: channels.map(|channels| channels.beside(&pack)),
        pack,
    })
}
