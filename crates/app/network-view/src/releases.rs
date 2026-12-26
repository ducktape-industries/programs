//! The newest core this network can take: one a followed network sent, with whether its files are here
//! yet, else the one the connected node offers (README).
use release_contract::{Newest as Sent, Op, State, What};
use releaser::Releaser;
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform};
use view::prelude::*;

use crate::core::{self, Newest};
use crate::following;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arrival {
    pub releaser: Releaser,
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

pub async fn runs(host: &Host, program: &str) -> Result<bool, Error> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = host.query(asked).await?;
    Ok(entry.is_some())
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

fn platforms(sent: &[release_contract::Platform]) -> Vec<CorePlatform> {
    let binary = |code: &release_contract::Code| CoreBinary {
        blob: schedule_view::code_id(&code.blob),
        len: code.len,
    };
    sent.iter()
        .map(|platform| CorePlatform {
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
    protocol: u64,
    platforms: Vec<CorePlatform>,
    /// None once a vote took it up.
    arrival: Option<Arrival>,
}

impl Cores {
    pub fn newest_for(self, network_protocol: Option<u64>) -> (Newest, Option<Arrival>) {
        let Self { here, sent } = self;
        let goes_back = |sent: &SentCore| network_protocol.is_some_and(|runs| sent.protocol < runs);
        match sent.filter(|sent| !goes_back(sent)) {
            Some(sent) => (in_place_of(here, sent.platforms), sent.arrival),
            None => (here, None),
        }
    }
}

fn in_place_of(here: Newest, platforms: Vec<CorePlatform>) -> Newest {
    let is_the_nodes_own = here.offer.platforms == platforms;
    Newest {
        offer: CoreOffer {
            commit: None,
            platforms,
            ..here.offer
        },
        source: here.source.filter(|_| is_the_nodes_own),
        unread: None,
    }
}

pub async fn read(host: &Host, account: Option<u64>) -> Result<Cores, Error> {
    let (here, releaser) = futures::join!(core::newest(host), releaser::here(host));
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
    let sent = latest.into_iter().filter(is_followed);
    let mut cores = sent.filter_map(|sent| {
        let What::Core {
            protocol,
            platforms: brought,
        } = &sent.arrival.released.what
        else {
            return None;
        };
        let core = SentCore {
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
    let name = following::name(host, sent.arrival.link).await?;
    let arrival = Arrival {
        releaser,
        n: sent.arrival.n,
        from: following::title(&name, &released.channel),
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

pub async fn fetch(host: Host, arrival: Arrival) -> Result<Vec<String>, Error> {
    let go = Op::Go { arrival: arrival.n };
    let goes = vec![arrival.releaser.call(&go)];
    let undone = releaser::send(host, false, goes).await;
    Ok(undone.into_iter().map(|undone| undone.why).collect())
}
