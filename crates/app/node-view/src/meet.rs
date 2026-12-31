//! Where a device meets this network from elsewhere (README): the servers that introduce one to its computers, those that
//! linked networks use where it names none, and the network's own link, which the servers keep for it.
use abi::carrier::valset::FOUND_BY_LINK;
use abi::open::Open;
use crosspond_role::ask as links;
use ducklink::NetworkLink;
use futures::future::try_join_all;
use halo_contract::{Coordinator, Op, ask};
use setting_view::{Keeps, Setting};
use validators_role::{BROWSERS_BY_ADDRESS, Computer, Motion, QueryPolicy, WhichComputers};
use view::prelude::*;
use vote_view::open::Vote;

use crate::{Nodes, Pick};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Meet {
    pub(crate) servers: Vec<Coordinator>,
    /// What this network could name, where it names no server.
    pub(crate) offers: Vec<Offer>,
    pub(crate) link: Link,
}

/// The servers a linked network proved its own devices are introduced by, and every one that did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    pub(crate) servers: Vec<Coordinator>,
    pub(crate) used_by: Vec<String>,
}

/// Servers this network could name together, and the vote for them once one is open.
pub(crate) struct Choice<'a> {
    pub(crate) offer: Offer,
    pub(crate) vote: Option<&'a Vote>,
}

/// The network's own link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Link {
    pub(crate) state: State,
    /// Each server's address: those the network chose, else those a vote would choose.
    pub(crate) servers: Vec<String>,
    pub(crate) turn: Option<Motion>,
    /// Whether a newcomer needs an invite beside it.
    pub(crate) takes_invites: bool,
    /// Whether a public link, once the network's link is on, shows somebody where its computer is.
    pub(crate) shows_its_address: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    On,
    /// Chosen, and no server has taken the network from a validator yet.
    NotTaken,
    Off,
    NoServer,
}

fn addresses<'a>(servers: impl IntoIterator<Item = &'a Coordinator>) -> Vec<String> {
    servers
        .into_iter()
        .map(|server| server.at.clone())
        .collect()
}

impl Offer {
    pub(crate) fn addresses(&self) -> Vec<String> {
        addresses(&self.servers)
    }

    pub(crate) fn motion(&self) -> Motion {
        crate::hosting::motion(&Op::ChangeCoordinators {
            add: self.servers.clone(),
            remove: Vec::new(),
        })
    }

    pub(crate) fn names(&self) -> String {
        let networks = design::listed(&self.used_by);
        match (self.servers.len(), self.used_by.len()) {
            (1, 0) => say!(use_this_server).to_owned(),
            (_, 0) => say!(use_these_servers).to_owned(),
            (1, count) => say!(use_the_server_of, networks, count),
            (_, count) => say!(use_the_servers_of, networks, count),
        }
    }

    /// What whoever is asked for the vote reads of it, a line each.
    pub(crate) fn note(&self, network: &str) -> String {
        let at = design::listed(&self.addresses());
        let leads = match self.used_by.as_slice() {
            [] => say!(invite_then_leads_through, at),
            used_by => {
                let (networks, count) = (design::listed(used_by), used_by.len());
                say!(invite_then_leads_through_shared, at, networks, count)
            }
        };
        let does = meeting_view::ui::does(Some(network));
        let anywhere = say!(invites_can_bring_anyone_in);
        let earlier = say!(earlier_invites_stay_nearby);
        format!("{anywhere}\n{leads} {does}\n{earlier}")
    }
}

/// This network's own link, as somebody types it.
pub(crate) fn own_link(chain: &str) -> String {
    let network = chain.parse().ok();
    let link = network.map(|network| {
        let brings = None;
        NetworkLink { network, brings }.to_string()
    });
    link.unwrap_or_default()
}

fn turned(through: Vec<Vec<u8>>) -> Motion {
    crate::hosting::motion(&Op::OpenByLink { through })
}

async fn validators(host: &Host) -> Result<Vec<Computer>, Error> {
    let of = |page| validators_role::ask::Computers {
        of: WhichComputers::Validators,
        page,
    };
    let validators = host.query_all(of).await?;
    Ok(validators.iter().filter_map(Open::read).collect())
}

async fn takes_invites(host: &Host) -> Result<bool, Error> {
    let settings = validators_role::ask::Settings { at_height: None };
    let settings = host.query(settings).await?.read();
    Ok(settings.is_some_and(|settings| settings.queries == QueryPolicy::Closed))
}

async fn link(host: &Host, servers: &[Coordinator]) -> Result<Link, Error> {
    let chosen = host.query(ask::OpensByLink);
    let (chosen, takes_invites, validators) =
        futures::try_join!(chosen, takes_invites(host), validators(host))?;
    let is_said_by_one = |name| validators.iter().any(|computer| computer.says(name));
    let is_said_by_all = |name| validators.iter().all(|computer| computer.says(name));
    let keys = servers.iter().map(|server| server.key.clone());
    let (state, turn) = match (servers.is_empty(), chosen.is_empty()) {
        (true, _) => (State::NoServer, None),
        (false, true) => (State::Off, Some(turned(keys.collect()))),
        (false, false) => {
            let state = match is_said_by_one(FOUND_BY_LINK) {
                true => State::On,
                false => State::NotTaken,
            };
            (state, Some(turned(Vec::new())))
        }
    };
    let is_kept = |server: &&Coordinator| chosen.is_empty() | chosen.contains(&server.key);
    Ok(Link {
        state,
        servers: addresses(servers.iter().filter(is_kept)),
        turn,
        takes_invites,
        shows_its_address: !is_said_by_all(BROWSERS_BY_ADDRESS),
    })
}

async fn offers(host: &Host) -> Result<Vec<Offer>, Error> {
    let (mut linked, mut after) = (Vec::new(), None);
    loop {
        let page = links::Links { after, limit: None };
        let Some((listed, next)) = host.query_where_offered(page).await? else {
            return Ok(Vec::new());
        };
        linked.extend(listed.into_iter().filter(|link| !link.closed));
        after = next;
        if after.is_none() {
            break;
        }
    }
    let met = linked.into_iter().map(|link| async move {
        let met = links::Meets { link: link.link };
        let met = host.query_where_offered(met).await?.flatten();
        Ok::<_, Error>((link.name, met.unwrap_or_default().list))
    });
    Ok(gathered(try_join_all(met).await?))
}

fn gathered(met: Vec<(String, Vec<Coordinator>)>) -> Vec<Offer> {
    let mut offers: Vec<Offer> = Vec::new();
    for (network, servers) in met {
        if servers.is_empty() {
            continue;
        }
        match offers.iter_mut().find(|offer| offer.servers == servers) {
            Some(offer) if offer.used_by.contains(&network) => {}
            Some(offer) => offer.used_by.push(network),
            None => offers.push(Offer {
                servers,
                used_by: vec![network],
            }),
        }
    }
    offers
}

async fn read(host: Host) -> Result<Meet, Error> {
    let servers = host.query(ask::Coordinators).await?.list;
    let offers = async {
        match servers.is_empty() {
            true => offers(&host).await,
            false => Ok(Vec::new()),
        }
    };
    let (offers, link) = futures::try_join!(offers, link(&host, &servers))?;
    Ok(Meet {
        servers,
        offers,
        link,
    })
}

/// The ops of this network's computers that a vote would send.
fn ops_of(vote: &Vote) -> Vec<Op> {
    let motions = vote.motions().into_iter();
    let ops = motions.filter_map(|motion| match motion {
        Motion::Role { role, op } if role == abi::role::HALO => abi::decode(&op).ok(),
        _ => None,
    });
    ops.collect()
}

fn named_by(vote: &Vote) -> Option<Vec<Coordinator>> {
    ops_of(vote).into_iter().find_map(|op| {
        let servers = match op {
            Op::ChangeCoordinators { add, .. } => add,
            Op::Coordinators { list } => list,
            _ => return None,
        };
        (!servers.is_empty()).then_some(servers)
    })
}

/// Whether an open vote would turn the network's link on, none for a vote on something else.
pub(crate) fn turns_the_link(vote: &Vote) -> Option<bool> {
    ops_of(vote).into_iter().find_map(|op| match op {
        Op::OpenByLink { through } => Some(!through.is_empty()),
        _ => None,
    })
}

/// What this network could name: first what an open vote would, whoever uses it, then what nobody asked for yet.
pub(crate) fn choices<'a>(offers: &[Offer], votes: &'a [Vote]) -> Vec<Choice<'a>> {
    let voted = votes.iter().filter_map(|vote| {
        let servers = named_by(vote)?;
        let offered = offers.iter().find(|offer| offer.servers == servers);
        let used_by = offered.map_or_else(Vec::new, |offer| offer.used_by.clone());
        Some(Choice {
            offer: Offer { servers, used_by },
            vote: Some(vote),
        })
    });
    let mut choices: Vec<Choice> = voted.collect();
    for offer in offers {
        let is_voted = choices
            .iter()
            .any(|choice| choice.offer.servers == offer.servers);
        if !is_voted {
            choices.push(Choice {
                offer: offer.clone(),
                vote: None,
            });
        }
    }
    choices
}

impl Keeps for Nodes {
    fn setting(&self) -> &Setting {
        &self.setting
    }

    fn setting_mut(&mut self) -> &mut Setting {
        &mut self.setting
    }

    fn forget(&mut self) {
        self.met = Reread::default();
    }

    fn read(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.met,
            |_, reading| read(reading.host()),
            <Self as Keeps>::read,
        );
    }
}

impl Nodes {
    pub(crate) fn look_at_how_it_is_met(&mut self, cx: &mut Context<Self>) {
        let is_shown = (self.pick == Pick::Meet) & self.stands_open(cx) & self.is_told_who_reads();
        if is_shown & self.setting.votes.is_idle() {
            setting_view::read_votes(self, cx);
            Keeps::read(self, cx);
        }
    }
}

#[cfg(test)]
mod tests;
