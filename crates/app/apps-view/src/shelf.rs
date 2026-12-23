//! What the page lists: the apps this node's pack offers beside what the network runs, and, where it
//! runs release, the updates its channels hold in place of the pack's (README).
use std::collections::BTreeMap;

use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::methods::catalog::Offered;
use view::prelude::*;

use crate::channel::{Channels, Update};
use crate::pack::{Pack, Runs, Stands};
use crate::{channel, names, pack, web_app};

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

    pub fn packed(&self, id: &str) -> Option<Stands> {
        let is_the_packs = !self.pack.is_releases(id);
        let stands = self.pack.stands(id);
        let has_nothing_new = [Stands::Same, Stands::NotOffered, Stands::OtherwiseNamed];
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

pub async fn read_pack(host: &Host, reader: &Reader, offered: Vec<Offered>) -> Result<Pack, Error> {
    let (height, runs) = roster(host).await?;
    let renames = names::renames(host, height).await?;
    pack::read(host, reader, height, offered, runs, &renames).await
}

pub async fn read(host: Host, reader: Reader) -> Result<Shelf, Error> {
    let mut offered = schedule_view::offered(&host).await?;
    let (height, runs) = roster(&host).await?;
    let renames = names::renames(&host, height).await?;
    let channels = match runs.contains_key(release_contract::PROGRAM) {
        true => Some(channel::read(&host, reader.account, &runs, &renames).await?),
        false => None,
    };
    if channels.is_none() {
        offered.extend(web_app::offered(&host).await?);
    }
    Ok(Shelf {
        pack: pack::read(&host, &reader, height, offered, runs, &renames).await?,
        channels,
    })
}
