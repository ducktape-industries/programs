//! What the page lists: the apps this node's pack offers beside what the network runs, and, where it
//! runs release, what the networks it follows sent in place of the pack's code (README).
use std::collections::BTreeMap;

use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::channel::{self, Channels, Update};
use crate::core_row::{self, Newest};
use crate::following::{self, Following};
use crate::pack::{Offers, Pack, Runs, Stands};
use crate::{names, pack, web_app};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shelf {
    pub pack: Pack,
    pub channels: Option<Channels>,
    pub following: Option<Following>,
}

pub fn is_an_app(id: &str) -> bool {
    ![core_row::ID, following::ID].contains(&id)
}

impl Shelf {
    pub fn runs(&self, id: &str) -> bool {
        id == following::ID || self.pack.runs.contains_key(id)
    }

    pub fn title<'a>(&'a self, id: &'a str) -> &'a str {
        if id == following::ID {
            return following::TITLE;
        }
        let offer = self.pack.offer(id);
        let offer = offer.or_else(|| self.pack.runs_otherwise_named(id));
        offer.map_or(id, |offer| offer.title.as_str())
    }

    pub fn summary(&self, id: &str) -> String {
        let following = self.following.as_ref().filter(|_| id == following::ID);
        if let Some(following) = following {
            return following.caption();
        }
        let offer = self.pack.offer(id);
        offer.map_or_else(|| id.to_owned(), |offer| offer.summary.clone())
    }

    pub fn released(&self, id: &str) -> Option<&Update> {
        self.channels.as_ref()?.update(id)
    }

    pub fn sender(&self, update: &Update) -> Option<String> {
        let network = self.following.as_ref()?;
        let network = network.network(update.link, &update.channel)?;
        Some(network.title())
    }

    pub fn goes_on_by_itself(&self, update: &Update) -> bool {
        let roles = self.pack.roles.iter().cloned().collect();
        let is_the_votes = programs_contract::the_votes_alone(&roles, &update.app);
        let goes_by_vote = is_the_votes || self.pack.by_vote(&update.app).is_some();
        let following = self.following.as_ref();
        let is_automatic = following.is_some_and(|following| {
            let network = following.network(update.link, &update.channel);
            network.is_some_and(|network| following.is_automatic(network))
        });
        is_automatic && !goes_by_vote
    }

    pub fn packed(&self, id: &str) -> Option<Stands> {
        let is_here = self.released(id).is_none_or(|update| update.is_here);
        let stands = self.pack.stands(id);
        let has_nothing_new = [
            Stands::Same,
            Stands::NotOffered,
            Stands::Unread,
            Stands::OtherwiseNamed,
        ];
        let is_new = !has_nothing_new.contains(&stands);
        (is_here && is_new && self.pack.runs.contains_key(id)).then_some(stands)
    }

    pub fn is_update(&self, id: &str) -> bool {
        self.released(id).is_some() || self.packed(id).is_some()
    }

    pub fn rows(&self) -> Vec<&str> {
        let offered = self.pack.offered.iter().map(|app| app.id.as_str());
        let released = self.channels.iter().flat_map(|channels| &channels.updates);
        let not_offered = released
            .map(|update| update.app.as_str())
            .filter(|id| self.pack.offer(id).is_none());
        let mut rows: Vec<&str> = offered.chain(not_offered).collect();
        let after_the_core = usize::from(rows.first() == Some(&core_row::ID));
        if self.following.is_some() {
            rows.insert(after_the_core, following::ID);
        }
        rows
    }

    pub fn apps(&self) -> Vec<&str> {
        let rows = self.rows().into_iter();
        rows.filter(|id| is_an_app(id)).collect()
    }

    pub fn updates(&self) -> usize {
        let rows = self.rows().into_iter();
        rows.filter(|id| self.is_update(id)).count()
    }

    pub fn outdated(&self) -> Vec<String> {
        let rows = self.rows().into_iter();
        rows.filter(|id| self.packed(id) == Some(Stands::Differs))
            .map(str::to_owned)
            .collect()
    }

    pub fn to_fetch(&self) -> Vec<u64> {
        let updates = self.channels.iter().flat_map(|channels| &channels.updates);
        updates
            .filter(|update| update.is_the_readers_to_fetch())
            .map(|update| update.arrival)
            .collect()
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
    let offers = Offers {
        apps: shown.as_the_node_offers(),
        newest: shown.newest,
        brought: shown.brought,
    };
    pack::read(host, reader, height, offers, runs, &renames).await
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
    let offered = schedule_view::offered(&host).await?;
    let (height, runs) = roster(&host).await?;
    match runs.contains_key(release_contract::PROGRAM) {
        true => as_others_sent_it(&host, &reader, height, offered, runs).await,
        false => as_the_node_packs_it(&host, &reader, height, offered, runs).await,
    }
}

async fn as_the_node_packs_it(
    host: &Host,
    reader: &Reader,
    height: u64,
    mut offered: Vec<Offered>,
    runs: BTreeMap<String, Runs>,
) -> Result<Shelf, Error> {
    let renames = names::renames(host, height).await?;
    offered.extend(web_app::offered(host).await?);
    let newest = newest(host, &offered, &runs).await;
    offered.splice(0..0, newest.is_some().then(core_row::row));
    let offers = Offers {
        apps: offered,
        newest,
        brought: None,
    };
    Ok(Shelf {
        pack: pack::read(host, reader, height, offers, runs, &renames).await?,
        channels: None,
        following: None,
    })
}

async fn as_others_sent_it(
    host: &Host,
    reader: &Reader,
    height: u64,
    offered: Vec<Offered>,
    runs: BTreeMap<String, Runs>,
) -> Result<Shelf, Error> {
    let renames = names::renames(host, height).await?;
    let brought = channel::read(host, reader.account, &runs, &renames).await?;
    let (here, mut apps) = (brought.here(), brought.over(offered, &runs, &renames));
    apps.splice(0..0, brought.rows);
    let offers = Offers {
        apps,
        newest: brought.core,
        brought: Some(here),
    };
    let pack = pack::read(host, reader, height, offers, runs, &renames).await?;
    Ok(Shelf {
        following: following::read(host, reader, &pack, brought.follows).await?,
        channels: Some(brought.channels.beside(&pack)),
        pack,
    })
}
