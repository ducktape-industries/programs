//! The newest core this network can take: one a followed network sent, with whether its files are here
//! yet, else the one the connected node offers (README).
use release_contract::{Newest as Sent, State, What};
use valset_contract::protocol::{Activation, Binary, Platform};
use view::prelude::*;

use super::standing::{self, Newest};
use crate::senders;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub n: u64,
    pub from: String,
    pub release: u64,
    pub note: String,
    pub files: Files,
    pub yours: bool,
}

/// Where the files of a sent release are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Files {
    There,
    OnTheWay,
    Failed(String),
    Here,
}

impl Arrival {
    pub fn is_here(&self) -> bool {
        self.files == Files::Here
    }

    pub fn waits_to_be_fetched(&self) -> bool {
        matches!(self.files, Files::There | Files::Failed(_))
    }
}

fn files(state: &State) -> Option<Files> {
    Some(match state {
        State::Announced | State::Withdrawn => Files::There,
        State::Failed { why } => Files::Failed(why.clone()),
        State::Requesting | State::Held => Files::OnTheWay,
        State::ReadyToSet
        | State::Scheduled { .. }
        | State::SetRefused { .. }
        | State::NotLanded { .. }
        | State::Review { .. } => Files::Here,
        State::Landed | State::Superseded => return None,
    })
}

fn platforms(sent: &[release_contract::Platform]) -> Vec<Platform> {
    let binary = |code: &release_contract::Code| Binary {
        blob: code.blob,
        len: code.len,
    };
    sent.iter()
        .map(|platform| Platform {
            name: platform.name.clone(),
            node: binary(&platform.node),
            halo: binary(&platform.halo),
        })
        .collect()
}

/// What the connected node offers, and what a followed network sent.
pub struct Cores {
    here: Newest,
    sent: Option<SentCore>,
}

struct SentCore {
    commit: Option<abi::BlobId>,
    protocol: u64,
    platforms: Vec<Platform>,
    /// None once a vote took it up.
    arrival: Option<Arrival>,
}

impl Cores {
    pub fn newest_for(self, decided: Option<Activation>) -> (Newest, Option<Arrival>) {
        let Self { here, sent } = self;
        let would_stop_as_they_begin = |sent: &SentCore| {
            let least = decided.map(|decided| decided.version);
            least.is_some_and(|least| sent.protocol < least)
        };
        match sent.filter(|sent| !would_stop_as_they_begin(sent)) {
            Some(sent) => (in_place_of(here, sent.commit, sent.platforms), sent.arrival),
            None => (here, None),
        }
    }
}

fn in_place_of(here: Newest, commit: Option<abi::BlobId>, platforms: Vec<Platform>) -> Newest {
    let is_the_nodes_own = here.platforms == platforms;
    Newest {
        commit,
        platforms,
        source: here.source.filter(|_| is_the_nodes_own),
        unread: None,
        ..here
    }
}

pub async fn read(host: &Host, account: Option<u64>) -> Result<Cores, Error> {
    let (here, releaser) = futures::join!(standing::newest(host), releaser::here(host));
    let Some(releaser) = releaser? else {
        return Ok(Cores { here, sent: None });
    };
    let asker = account;
    let latest = releaser.all(host, |page| release_contract::ask::Latest { page, asker });
    let follows = releaser.all(host, |page| release_contract::ask::Follows { page });
    let (latest, follows) = futures::try_join!(latest, follows)?;
    let is_followed = |sent: &Sent| {
        let from = (sent.arrival.link, &sent.arrival.released.channel);
        let mut follows = follows.iter();
        follows.any(|follow| (follow.link, &follow.channel) == from)
    };
    let may_be_older = |sent: &Sent| matches!(sent.arrival.state, State::Review { .. });
    let sent = latest.into_iter();
    let sent = sent.filter(|sent| is_followed(sent) && !may_be_older(sent));
    let mut cores = sent.filter_map(|sent| {
        let What::Core {
            protocol,
            platforms: brought,
        } = &sent.arrival.released.what
        else {
            return None;
        };
        let core = SentCore {
            commit: sent.arrival.released.built_from(),
            protocol: *protocol,
            platforms: platforms(brought),
            arrival: None,
        };
        Some((core, sent))
    });
    let Some((core, sent)) = cores.next_back() else {
        return Ok(Cores { here, sent: None });
    };
    let Some(files) = files(&sent.arrival.state) else {
        return Ok(Cores {
            here,
            sent: Some(core),
        });
    };
    let released = sent.arrival.released;
    let name = senders::name(host, sent.arrival.link).await?;
    let arrival = Arrival {
        n: sent.arrival.n,
        from: senders::titled(&name, &released.channel),
        release: released.n,
        note: released.note,
        files,
        yours: sent.gives_go,
    };
    let sent = Some(SentCore {
        arrival: Some(arrival),
        ..core
    });
    Ok(Cores { here, sent })
}
