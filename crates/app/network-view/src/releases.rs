//! The newest core a followed network sent, where this network takes its updates from others, and
//! whether its files are here yet (README).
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

fn in_place_of(here: Newest, sent: Option<(u64, Vec<CorePlatform>)>) -> Newest {
    let (protocol, platforms) = sent.unzip();
    let platforms = platforms.unwrap_or_default();
    let is_the_nodes_own = here.offer.platforms == platforms;
    Newest {
        offer: CoreOffer {
            commit: None,
            platforms,
            ..here.offer
        },
        protocol,
        source: here.source.filter(|_| is_the_nodes_own),
        unread: None,
    }
}

pub async fn newest(host: &Host, account: Option<u64>) -> Result<(Newest, Option<Arrival>), Error> {
    let (here, releaser) = futures::join!(core::newest(host), releaser::here(host));
    let Some(releaser) = releaser? else {
        return Ok((here, None));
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
    let cores = latest.into_iter().filter(is_followed);
    let mut cores = cores.filter_map(|sent| {
        let What::Core {
            protocol,
            platforms: sent_platforms,
        } = &sent.arrival.released.what
        else {
            return None;
        };
        let brought = (*protocol, platforms(sent_platforms));
        Some((files(&sent.arrival.state), brought, sent))
    });
    let Some((files, brought, sent)) = cores.next_back() else {
        return Ok((in_place_of(here, None), None));
    };
    let newest = in_place_of(here, Some(brought));
    let Some(files) = files else {
        return Ok((newest, None));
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
    Ok((newest, Some(arrival)))
}

pub async fn fetch(host: Host, arrival: Arrival) -> Result<Vec<String>, Error> {
    let go = Op::Go { arrival: arrival.n };
    let goes = vec![arrival.releaser.call(&go)];
    releaser::send(host, false, goes).await
}
