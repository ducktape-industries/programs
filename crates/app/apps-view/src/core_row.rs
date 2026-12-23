//! The network's own core among the updates: what the connected node's release channel offers, what
//! the validators voted, what each computer says it runs, and what a press sends (README).
use abi::carrier::Runs;
use abi::version::Version;
use schedule_view::{Protocol, code_id, code_of};
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Binary, Platform};
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform, Offered};
use view::methods::{ChainCore, Method, refusal};
use view::prelude::*;

use crate::by_vote::{ByVote, Goes};

pub const ID: &str = "core";

/// The newest core this page knows of, or why its node could read none. A release a channel brought
/// says the protocol it runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Newest {
    pub offer: CoreOffer,
    pub protocol: Option<u64>,
    pub unread: Option<String>,
    /// Whether a newer valset is here to take first, where the network's own knows no such vote.
    pub valset_is_newer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Core {
    pub stands: Stands,
    pub computers: u64,
    /// How many of them say they run the newest; none where no newest is known, or none is heard.
    pub on_it: Option<u64>,
    /// The block a version already decided begins at.
    pub begins: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stands {
    Newest,
    /// Every validator's node executes a newer protocol version than the one the network runs, which
    /// begins by a vote of its own.
    Unbegun,
    Waits,
    Moving,
    /// The network is older than what its nodes say they run, and this page's node is no computer of
    /// the reader's that can take it further.
    Elsewhere,
    Unread(String),
}

pub fn row() -> Offered {
    Offered {
        id: ID.to_owned(),
        title: "Network software".to_owned(),
        summary: "what every computer of this network runs".to_owned(),
        view: true,
        ..Offered::default()
    }
}

pub async fn newest(host: &Host) -> Option<Newest> {
    let hosted = host.hosted().await?;
    if !hosted.has(ChainCore::KIND) {
        return None;
    }
    match host.ask::<ChainCore>(()).await {
        Ok(offer) => Some(Newest {
            offer,
            ..Newest::default()
        }),
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => None,
        Err(refused) => Some(Newest {
            unread: Some(design::sentence(&refused)),
            ..Newest::default()
        }),
    }
}

pub fn named(platforms: &[Platform]) -> Vec<CorePlatform> {
    let binary = |binary: &Binary| CoreBinary {
        blob: code_id(&binary.blob),
        len: binary.len,
    };
    platforms
        .iter()
        .map(|platform| CorePlatform {
            name: platform.name.clone(),
            node: binary(&platform.node),
            halo: binary(&platform.halo),
        })
        .collect()
}

pub fn platforms(offered: &[CorePlatform]) -> Option<Vec<Platform>> {
    let binary = |binary: &CoreBinary| {
        Some(Binary {
            blob: code_of(&binary.blob)?,
            len: binary.len,
        })
    };
    offered
        .iter()
        .map(|platform| {
            Some(Platform {
                name: platform.name.clone(),
                node: binary(&platform.node)?,
                halo: binary(&platform.halo)?,
            })
        })
        .collect()
}

/// None where the network's valset is older than the question.
fn known<T>(answer: Result<T, Error>) -> Result<Option<T>, Error> {
    match answer {
        Ok(answer) => Ok(Some(answer)),
        Err(refused) if refused.code == abi::reason::INVALID_INPUT => Ok(None),
        Err(refused) => Err(refused),
    }
}

/// Where the network stands beside the newest core, and what moves it there; none where it recorded
/// no protocol, or its valset knows no such vote and no newer valset is here to take first.
pub async fn read(
    host: &Host,
    height: u64,
    protocol: &Protocol,
    voices: &[Vec<u8>],
    newest: &Newest,
) -> Result<Option<(Core, ByVote)>, Error> {
    let running = host
        .query_all(|after| valset_contract::ask::Running {
            page: valset_contract::PageRequest {
                after,
                ..valset_contract::PageRequest::every()
            },
        })
        .await;
    let running = known(running)?;
    let recorded = protocol.start.as_ref().zip(protocol.latest());
    let Some((start, latest)) = recorded else {
        return Ok(None);
    };
    let knows_the_vote = running.is_some();
    let nodes_tell = latest.version >= Version::Running as u64;
    let nothing_votes_it = nodes_tell && !knows_the_vote && !newest.valset_is_newer;
    if nothing_votes_it {
        return Ok(None);
    }
    let running = running.unwrap_or_default();
    let decisions = match knows_the_vote {
        true => host.query(valset_contract::ask::Decisions).await?,
        false => 0,
    };
    let asked = valset_contract::ask::Core {
        version: latest.version,
    };
    let voted = known(host.query(asked).await)?.flatten();
    let validators = host.query(valset_contract::ask::Validators).await?;
    let members = host.query(valset_contract::ask::Members).await?;
    let network = Network {
        height,
        latest,
        is_heard: nodes_tell && knows_the_vote,
        decisions,
        epoch_length: start.founding().epoch_length,
        voted: voted.map(|core| named(&core.platforms)),
        validators: validators
            .iter()
            .map(|key| running.iter().find(|told| told.key == *key))
            .map(|told| told.and_then(|told| told.runs.read()))
            .collect(),
    };
    let (stands, goes) = network.stands(voices, newest);
    let core = Core {
        stands,
        computers: members.len() as u64,
        on_it: network.known(newest).filter(|_| network.is_heard).map(|_| {
            let on_it = running
                .iter()
                .filter_map(|told| told.runs.read())
                .filter(|runs| network.on_it(newest, runs));
            on_it.count() as u64
        }),
        begins: Some(latest.from).filter(|from| *from > height),
    };
    let takes_the_vote = matches!(goes, Some(Goes::Core { .. }));
    let goes_after_valset = takes_the_vote && !knows_the_vote;
    let by_vote = ByVote {
        after: goes_after_valset.then(|| valset_contract::PROGRAM.to_owned()),
        ..ByVote::new(ID, goes)
    };
    Ok(Some((core, by_vote)))
}

struct Network {
    height: u64,
    latest: Activation,
    /// Whether valset answers what each validator's node runs.
    is_heard: bool,
    decisions: u64,
    epoch_length: u64,
    voted: Option<Vec<CorePlatform>>,
    validators: Vec<Option<Runs>>,
}

impl Network {
    fn offered<'a>(&self, newest: &'a Newest) -> Option<&'a [CorePlatform]> {
        let goes_back = newest
            .protocol
            .is_some_and(|protocol| protocol < self.latest.version);
        Some(newest.offer.platforms.as_slice())
            .filter(|platforms| !platforms.is_empty())
            .filter(|_| !goes_back)
    }

    fn known<'a>(&'a self, newest: &'a Newest) -> Option<&'a [CorePlatform]> {
        self.offered(newest).or(self.voted.as_deref())
    }

    fn on_it(&self, newest: &Newest, runs: &Runs) -> bool {
        let blob = runs.core.as_ref().map(code_id);
        let platforms = self.known(newest).unwrap_or_default();
        let is_the_voted_one = platforms
            .iter()
            .any(|platform| blob.as_ref() == Some(&platform.node.blob));
        let commit = runs.commit.as_ref().map(code_id);
        let is_the_same_build = commit.is_some() && commit == newest.offer.commit;
        is_the_voted_one || is_the_same_build
    }

    fn all(&self, is: impl Fn(&Runs) -> bool) -> bool {
        self.validators
            .iter()
            .all(|told| told.as_ref().is_some_and(&is))
    }

    fn stands(&self, voices: &[Vec<u8>], newest: &Newest) -> (Stands, Option<Goes>) {
        if self.latest.from > self.height {
            return (Stands::Moving, None);
        }
        if let Some(why) = &newest.unread {
            return (Stands::Unread(why.clone()), None);
        }
        if self.latest.version < Version::Running as u64 {
            return self.first_jump(voices, &newest.offer);
        }
        let offered = self.offered(newest);
        if !self.is_heard {
            let other = offered.filter(|offered| self.voted.as_deref() != Some(*offered));
            return match other {
                Some(offered) => self.takes(offered),
                None => (Stands::Newest, None),
            };
        }
        let all_on_it = self.all(|runs| self.on_it(newest, runs));
        match (offered, self.voted.as_deref()) {
            (None, None) => (self.on_the_newest(), None),
            (None, Some(_)) if all_on_it => (self.on_the_newest(), None),
            (None, Some(_)) => (Stands::Moving, None),
            (Some(offered), Some(voted)) if offered == voted => match all_on_it {
                true => (self.on_the_newest(), None),
                false => (Stands::Moving, None),
            },
            (Some(_), None) if all_on_it => (self.on_the_newest(), None),
            (Some(offered), _) => self.takes(offered),
        }
    }

    fn on_the_newest(&self) -> Stands {
        match self.all(|runs| runs.protocol > self.latest.version) {
            true => Stands::Unbegun,
            false => Stands::Newest,
        }
    }

    fn takes(&self, offered: &[CorePlatform]) -> (Stands, Option<Goes>) {
        let goes = Goes::Core {
            previous: self.decisions,
            platforms: offered.to_vec(),
        };
        (Stands::Waits, Some(goes))
    }

    fn first_jump(&self, voices: &[Vec<u8>], offer: &CoreOffer) -> (Stands, Option<Goes>) {
        let is_the_readers = voices.contains(&offer.node);
        let runs_newer = offer.executes > self.latest.version;
        match is_the_readers && runs_newer {
            true => (
                Stands::Waits,
                Some(Goes::Version {
                    runs: self.latest.version,
                    since: self.latest.from,
                    next: offer.executes,
                    epoch_length: self.epoch_length,
                }),
            ),
            false => (Stands::Elsewhere, None),
        }
    }
}
