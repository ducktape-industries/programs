//! What the page lists, put together from its parts, each a read of its own: what the node offers,
//! what the network runs, what the networks it follows sent, and what is planned for all of it (README).
use std::collections::BTreeMap;

use schedule_view::Reader;
use serde::{Deserialize, Serialize};
use view::methods::catalog::{CoreOffer, Offered};
use view::prelude::*;

use crate::channel::{Channels, Sent, Update};
use crate::core_row::{self, Newest};
use crate::following::{self, Following};
use crate::pack::{Offers, Pack, Runs, Stands};
use crate::releaser::Releaser;
use crate::{names, pack, web_app};

/// What the connected node offers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalog {
    pub apps: Vec<Offered>,
    pub web: Option<Offered>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roster {
    pub height: u64,
    pub runs: BTreeMap<String, Runs>,
    pub renames: BTreeMap<String, String>,
    pub roles: Vec<(String, String)>,
}

/// What the plan is made over: what the node offers, what runs, and what came from others where a
/// program fills release's role.
#[derive(Clone, Debug)]
pub struct Parts {
    pub catalog: Catalog,
    pub roster: Roster,
    pub sent: Option<Sent>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub pack: Pack,
    pub channels: Option<Channels>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Offering {
    Apps,
    Nothing,
    Unread(Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    pub pack: Pack,
    pub channels: Option<Channels>,
    pub following: Option<Following>,
    pub offering: Offering,
    pub sent_unread: Option<Error>,
    pub following_unread: Option<Error>,
}

pub fn is_an_app(id: &str) -> bool {
    ![core_row::ID, following::ID].contains(&id)
}

impl Roster {
    pub fn releaser(&self) -> Option<Releaser> {
        Releaser::among(&self.roles)
    }
}

impl Parts {
    fn offers(self) -> (Roster, Offers, Option<Channels>) {
        let Self {
            catalog,
            roster,
            sent,
        } = self;
        let Some(sent) = sent else {
            let offers = Offers {
                apps: catalog.apps.into_iter().chain(catalog.web).collect(),
                newest: None,
                brought: None,
            };
            return (roster, offers, None);
        };
        let brought = sent.beside(&roster.runs, &roster.renames);
        let here = brought.here();
        let mut apps = brought.over(catalog.apps, &roster.runs, &roster.renames);
        apps.splice(0..0, brought.rows);
        let offers = Offers {
            apps,
            newest: brought.core,
            brought: Some(here),
        };
        (roster, offers, Some(brought.channels))
    }

    pub async fn plan(self, host: Host, reader: Reader) -> Result<Plan, Error> {
        let (roster, mut offers, channels) = self.offers();
        offers.newest = match (offers.newest, &channels) {
            (Some(sent), _) => Some(as_sent(&host, sent).await),
            (None, Some(_)) => None,
            (None, None) => newest(&host, &offers.apps, &roster.runs).await,
        };
        let is_the_nodes = channels.is_none() && offers.newest.is_some();
        let row = is_the_nodes.then(core_row::row);
        offers.apps.splice(0..0, row);
        let pack = pack::read(&host, &reader, roster, offers).await?;
        Ok(Plan {
            channels: channels.map(|channels| channels.beside(&pack)),
            pack,
        })
    }

    pub fn unplanned(self, refusal: Error) -> Plan {
        let (roster, offers, channels) = self.offers();
        let pack = Pack::unplanned(roster, offers, refusal);
        Plan {
            channels: channels.map(|channels| channels.beside(&pack)),
            pack,
        }
    }
}

impl Shelf {
    pub fn offers_apps(&self) -> bool {
        self.offering == Offering::Apps
    }

    pub fn follows_nothing(&self) -> bool {
        let channels = self
            .channels
            .as_ref()
            .filter(|_| self.sent_unread.is_none());
        channels.is_some_and(|channels| !channels.follows)
    }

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

pub async fn catalog(host: Host) -> Result<Catalog, Error> {
    Ok(Catalog {
        apps: schedule_view::offered(&host).await?,
        web: web_app::offered(&host).await?,
    })
}

pub async fn roster(host: Host) -> Result<Roster, Error> {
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
    Ok(Roster {
        height,
        runs: programs.chain(views).collect(),
        renames: names::renames(&host, height).await?,
        roles: schedule_view::roles(&host).await?,
    })
}

pub async fn read_again(host: &Host, reader: &Reader, shown: Pack) -> Result<Pack, Error> {
    let roster = roster(host.clone()).await?;
    let offers = Offers {
        apps: shown.as_the_node_offers(),
        newest: shown.newest,
        brought: shown.brought,
    };
    pack::read(host, reader, roster, offers).await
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

/// The core a followed network sent, on what the connected node says of itself.
async fn as_sent(host: &Host, sent: Newest) -> Newest {
    let here = core_row::newest(host).await.unwrap_or_default().offer;
    Newest {
        offer: CoreOffer {
            node: here.node,
            executes: here.executes,
            ..sent.offer
        },
        ..sent
    }
}
