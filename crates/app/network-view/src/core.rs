//! How the network stands beside the newest version of its own software: what the connected node or a
//! followed network offers, what the validators voted, and what each computer says it runs (README).
use std::collections::BTreeSet;

use abi::carrier::Runs;
use abi::version::Version;
use schedule_view::{Protocol, code_id, code_of, known};
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Binary, Platform, Source, Turns};
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform};
use view::methods::{ChainCore, ChainCoreSource, Hosted, Method, refusal};
use view::prelude::*;

use crate::by_vote::{ByVote, Goes};
use crate::turning::{self, Turning};

const TOO_OLD_TO_SAY: &str =
    "the app, or the node it is connected to, is from before it could tell. Update that first.";

/// The newest core this page knows of, or why its node could read none. A release a channel brought
/// says the protocol it runs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Newest {
    pub offer: CoreOffer,
    pub source: Option<Vec<u8>>,
    pub protocol: Option<u64>,
    pub unread: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Core {
    pub stands: Stands,
    pub computers: u64,
    /// How many of them say they run the newest; none where no newest is known, or none is heard.
    pub on_it: Option<u64>,
    /// The block a version already decided begins at.
    pub begins: Option<u64>,
    pub turning: Option<Turning>,
    pub by_each: Option<ByVote>,
    pub update: Option<ByVote>,
}

impl Core {
    pub fn votes(&self) -> impl Iterator<Item = &ByVote> {
        let press = self.turning.as_ref();
        let press = press.and_then(|turning| turning.press.as_ref());
        let update = self.update.as_ref();
        update.into_iter().chain(press).chain(self.by_each.as_ref())
    }

    pub fn votes_mut(&mut self) -> impl Iterator<Item = &mut ByVote> {
        let press = self.turning.as_mut();
        let press = press.and_then(|turning| turning.press.as_mut());
        let update = self.update.as_mut();
        update.into_iter().chain(press).chain(self.by_each.as_mut())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stands {
    Newest,
    /// Nodes execute a newer protocol version than the one the network runs, which begins by a vote.
    Unbegun,
    Waits,
    Moving,
    /// The network is older than its nodes can say, and no press on this page can take it further.
    Elsewhere,
    /// The network's valset is from before the vote that takes it there.
    AfterValset,
    /// The network recorded no protocol, so there is nothing to vote beside.
    Unrecorded,
    Unread(String),
}

pub async fn newest(host: &Host) -> Newest {
    let unread = |why: String| Newest {
        unread: Some(why),
        ..Newest::default()
    };
    let hosted = host.hosted().await;
    let Some(hosted) = hosted.filter(|hosted| hosted.has(ChainCore::KIND)) else {
        return unread(TOO_OLD_TO_SAY.to_owned());
    };
    match host.ask::<ChainCore>(()).await {
        Ok(offer) => Newest {
            source: source(host, &hosted, &offer).await,
            offer,
            ..Newest::default()
        },
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => {
            unread(TOO_OLD_TO_SAY.to_owned())
        }
        Err(refused) => unread(design::sentence(&refused)),
    }
}

async fn source(host: &Host, hosted: &Hosted, offer: &CoreOffer) -> Option<Vec<u8>> {
    if !hosted.has(ChainCoreSource::KIND) {
        return None;
    }
    let source = host.ask::<ChainCoreSource>(()).await.ok()??;
    let read = abi::open::read::<Source>(&source)?;
    (offer.commit == Some(code_id(&read.commit))).then_some(source)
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

fn unrecorded() -> Core {
    Core {
        stands: Stands::Unrecorded,
        computers: 0,
        on_it: None,
        begins: None,
        turning: None,
        by_each: None,
        update: None,
    }
}

pub async fn read(
    host: &Host,
    height: u64,
    protocol: &Protocol,
    voices: &[Vec<u8>],
    newest: &Newest,
) -> Result<Core, Error> {
    let recorded = protocol.start.as_ref().zip(protocol.latest());
    let Some((start, latest)) = recorded else {
        return Ok(unrecorded());
    };
    let voted = host.query(valset_contract::ask::Core {
        version: latest.version,
    });
    let validators = host.query(valset_contract::ask::Validators);
    let members = host.query(valset_contract::ask::Members);
    let turns = host.query(valset_contract::ask::Turns);
    let running = host.query_all(|after| valset_contract::ask::Running {
        page: valset_contract::PageRequest {
            after,
            ..valset_contract::PageRequest::every()
        },
    });
    let running = known(running.await)?;
    let knows_the_vote = running.is_some();
    let nodes_tell = latest.version >= Version::Running as u64;
    let running = running.unwrap_or_default();
    let decisions = match knows_the_vote {
        true => host.query(valset_contract::ask::Decisions).await?,
        false => 0,
    };
    let voted = known(voted.await)?.flatten();
    let validators = validators.await?;
    let members = members.await?;
    let turns = known(turns.await)?;
    let judges_a_version = turns.is_some();
    let turns = turns.flatten().and_then(|turns| turns.read());
    let network = Network {
        height,
        latest,
        is_heard: nodes_tell && knows_the_vote,
        vouched: judges_a_version && !nodes_tell,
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
    let takes_the_vote = matches!(goes, Some(Goes::Core { .. }));
    let (stands, goes) = match takes_the_vote && !knows_the_vote {
        true => (Stands::AfterValset, None),
        false => (stands, goes),
    };
    let is_the_first_jump = matches!(goes, Some(Goes::Version { .. }));
    let (stands, goes, by_each) = match is_the_first_jump && voices.len() > 1 {
        true => (Stands::Unbegun, None, goes.map(ByVote::new)),
        false => (stands, goes, None),
    };
    let mut turning = match by_each {
        Some(_) => None,
        None => {
            let turning = network.turning(host, &stands, turns, &validators, newest);
            turning.await?
        }
    };
    let on_it: BTreeSet<&Vec<u8>> = running
        .iter()
        .filter(|told| {
            let runs = told.runs.read();
            runs.is_some_and(|runs| network.on_it(newest, &runs))
        })
        .map(|told| &told.key)
        .collect();
    let the_first_signed = turning.as_mut().filter(|turning| turning.first.is_none());
    if let Some(turning) = the_first_signed {
        let others = members
            .iter()
            .filter(|member| !validators.contains(&member.key));
        turning.residents_behind =
            others.filter(|member| !on_it.contains(&member.key)).count() as u64;
    }
    let knows_what_runs = network.is_heard && network.known(newest).is_some();
    Ok(Core {
        stands,
        computers: members.len() as u64,
        on_it: knows_what_runs.then(|| {
            let members = members.iter();
            members.filter(|member| on_it.contains(&member.key)).count() as u64
        }),
        begins: Some(latest.from).filter(|from| *from > height),
        turning,
        by_each,
        update: goes.map(ByVote::new),
    })
}

struct Network {
    height: u64,
    latest: Activation,
    /// Whether valset answers what each validator's node runs.
    is_heard: bool,
    vouched: bool,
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
                Some(offered) => self.takes(offered, newest),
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
            (Some(offered), _) => self.takes(offered, newest),
        }
    }

    fn next(&self) -> Option<u64> {
        let mut executes: Vec<u64> = self
            .validators
            .iter()
            .map(|told| told.as_ref().map_or(0, |told| told.protocol))
            .collect();
        executes.sort_unstable();
        let spare = executes.len().checked_sub(1)? / 3;
        Some(executes[spare]).filter(|next| *next > self.latest.version)
    }

    async fn turning(
        &self,
        host: &Host,
        stands: &Stands,
        turns: Option<Turns>,
        validators: &[Vec<u8>],
        newest: &Newest,
    ) -> Result<Option<Turning>, Error> {
        let is_decided = matches!(stands, Stands::Unbegun | Stands::Moving);
        let has_begun = self.latest.from <= self.height;
        let is_under_way = is_decided && has_begun;
        if !is_under_way {
            return Ok(None);
        }
        let mut turning = Turning::default();
        if let (Stands::Moving, Some(turns)) = (stands, turns) {
            let on_it: Vec<bool> = self
                .validators
                .iter()
                .map(|told| told.as_ref().is_some_and(|runs| self.on_it(newest, runs)))
                .collect();
            turning = turning::read(host, &turns, validators, &on_it).await?;
            let voted = self.voted.as_deref().unwrap_or_default();
            turning.press = turning::again(&turning, &turns, self.decisions, voted);
        }
        if let Some(next) = self.next().filter(|_| turning.first.is_none()) {
            turning.press = Some(ByVote::new(self.begins(next)));
        }
        Ok(Some(turning))
    }

    fn begins(&self, next: u64) -> Goes {
        Goes::Version {
            runs: self.latest.version,
            since: self.latest.from,
            next,
            epoch_length: self.epoch_length,
            vouched: self.vouched,
        }
    }

    fn on_the_newest(&self) -> Stands {
        match self.next().is_some() {
            true => Stands::Unbegun,
            false => Stands::Newest,
        }
    }

    fn takes(&self, offered: &[CorePlatform], newest: &Newest) -> (Stands, Option<Goes>) {
        let goes = Goes::Core {
            previous: self.decisions,
            platforms: offered.to_vec(),
            source: newest.source.clone(),
        };
        (Stands::Waits, Some(goes))
    }

    fn first_jump(&self, voices: &[Vec<u8>], offer: &CoreOffer) -> (Stands, Option<Goes>) {
        let is_the_readers = voices.contains(&offer.node);
        let runs_newer = offer.executes > self.latest.version;
        match is_the_readers && runs_newer {
            true => (Stands::Waits, Some(self.begins(offer.executes))),
            false => (Stands::Elsewhere, None),
        }
    }
}
