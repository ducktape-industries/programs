//! How the network stands beside the newest version of its own core: what the connected node or a
//! followed network offers, what the validators voted, and what each computer says it runs (README).
use std::collections::BTreeSet;

use abi::carrier::Runs;
use abi::version::Version;
use futures::future::try_join_all;
use schedule_view::{Protocol, code_id, code_of, known};
use valset_contract::protocol::{Activation, Binary, Platform, Source, Turns};
use view::methods::catalog::{CoreBinary, CoreOffer, CorePlatform};
use view::methods::{ChainCore, ChainCoreSource, Hosted, Method, refusal};
use view::prelude::*;
use vote_view::who::{self, Who};

use super::goes::{ByVote, Goes};
use super::turning::{self, Turning};

/// The newest core this page knows of, or why its node could read none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Newest {
    pub offer: CoreOffer,
    pub source: Option<Vec<u8>>,
    pub unread: Option<Unread>,
}

impl Newest {
    /// Whether the node is known to offer a core without `file`.
    pub fn is_without(&self, file: &str) -> bool {
        let platforms = self.offer.platforms.iter();
        let mut files = platforms.flat_map(|platform| [&platform.node, &platform.halo]);
        self.unread.is_none() && !files.any(|binary| binary.blob == file)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The app or its node is from before it could tell, so asking again answers the same.
    TooOld,
    Refused(String),
}

/// A computer of the network, and what it says it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Computer {
    pub who: Who,
    pub validates: bool,
    /// The commit it says it runs, short.
    pub runs: Option<String>,
    pub turn: Turn,
}

/// Where a computer is beside the newest version.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Updated,
    Restarting,
    Behind,
    /// It says nothing, or no newest version is known.
    Untold,
}

pub fn short(commit: &abi::BlobId) -> String {
    design::short_hex(&abi::hex(commit.digest()))
}

pub fn updated(computers: &[Computer]) -> usize {
    let is_updated = |computer: &&Computer| computer.turn == Turn::Updated;
    computers.iter().filter(is_updated).count()
}

/// `nodes` keep the network. `halos` are the computers that run apps for it and keep no copy of it, so
/// their halo is a program of its own there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub stands: Stands,
    pub nodes: Vec<Computer>,
    pub halos: Vec<Computer>,
    /// The block a version already decided begins at.
    pub begins: Option<u64>,
    pub turning: Option<Turning>,
    pub by_each: Option<ByVote>,
    pub update: Option<ByVote>,
}

impl Standing {
    /// Where the computers stand, with no vote that the valset that runs could not take.
    pub fn after_the_validators(self) -> Self {
        Self {
            stands: Stands::AfterTheValidators,
            turning: None,
            by_each: None,
            update: None,
            ..self
        }
    }

    pub fn votes_mut(&mut self) -> impl Iterator<Item = &mut ByVote> {
        let press = self.turning.as_mut();
        let press = press.and_then(|turning| turning.press.as_mut());
        let update = self.update.as_mut();
        update.into_iter().chain(press).chain(self.by_each.as_mut())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stands {
    Newest,
    /// Nodes execute a newer protocol version than the one the network runs, which begins by a vote.
    Unbegun,
    Waits,
    Moving,
    /// The network is older than its nodes can say, and no press on this page can take it further.
    Elsewhere,
    /// The valset that runs is from before it could ask for a core, so it is updated first.
    AfterTheValidators,
    /// The network recorded no protocol, so there is nothing to vote beside.
    Unrecorded,
    Unread(Unread),
}

pub async fn newest(host: &Host) -> Newest {
    let unread = |why: Unread| Newest {
        unread: Some(why),
        ..Newest::default()
    };
    let hosted = host.hosted().await;
    let Some(hosted) = hosted.filter(|hosted| hosted.has(ChainCore::KIND)) else {
        return unread(Unread::TooOld);
    };
    match host.ask::<ChainCore>(()).await {
        Ok(offer) => Newest {
            source: source(host, &hosted, &offer).await,
            offer,
            ..Newest::default()
        },
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => unread(Unread::TooOld),
        Err(refused) => unread(Unread::Refused(design::sentence(&refused))),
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

fn unrecorded() -> Standing {
    Standing {
        stands: Stands::Unrecorded,
        nodes: Vec::new(),
        halos: Vec::new(),
        begins: None,
        turning: None,
        by_each: None,
        update: None,
    }
}

/// What each computer's halo says it runs, none on a network whose halo program is from before it was
/// told.
async fn halos(host: &Host) -> Result<Vec<halo_contract::Running>, Error> {
    let (mut halos, mut after) = (Vec::new(), None);
    loop {
        let asked = halo_contract::ask::Running { after, limit: None };
        let Some((_, page, next)) = known(host.query(asked).await)? else {
            return Ok(Vec::new());
        };
        halos.extend(page);
        match next {
            Some(next) => after = Some(next),
            None => return Ok(halos),
        }
    }
}

pub async fn read(
    host: &Host,
    height: u64,
    protocol: &Protocol,
    voices: &[Vec<u8>],
    newest: &Newest,
) -> Result<Standing, Error> {
    let recorded = protocol.start.as_ref().zip(protocol.latest());
    let Some((start, latest)) = recorded else {
        return Ok(unrecorded());
    };
    let version = latest.version;
    let voted = async { known(host.query(valset_contract::ask::Core { version }).await) };
    let turns = async { known(host.query(valset_contract::ask::Turns).await) };
    let decisions = async { known(host.query(valset_contract::ask::Decisions).await) };
    let running = async {
        let running = host.query_all(|page| valset_contract::ask::Running { page });
        known(running.await)
    };
    let (voted, validators, members, turns, decisions, running, halos) = futures::try_join!(
        voted,
        host.query(valset_contract::ask::Validators),
        host.query(valset_contract::ask::Members),
        turns,
        decisions,
        running,
        halos(host),
    )?;
    let running = running.unwrap_or_default();
    let turns = turns.flatten().and_then(|turns| turns.read());
    let told = |key: &Vec<u8>| {
        let told = running.iter().find(|told| told.key == *key)?;
        told.runs.read()
    };
    let network = Network {
        height,
        latest,
        nodes_tell: latest.version >= Version::Running as u64,
        decisions: decisions.unwrap_or_default(),
        epoch_length: start.founding().epoch_length,
        voted: voted.flatten().map(|core| named(&core.platforms)),
        validators: validators.iter().map(told).collect(),
    };
    let (stands, goes) = network.stands(voices, newest);
    let is_the_first_jump = matches!(goes, Some(Goes::Version { .. }));
    let (stands, goes, by_each) = match is_the_first_jump {
        true => (Stands::Unbegun, None, goes.map(ByVote::new)),
        false => (stands, goes, None),
    };
    let away = turns.iter().flat_map(|turns| &turns.away);
    let away: BTreeSet<Vec<u8>> = away.map(|away| away.key.clone()).collect();
    let turning = match by_each {
        Some(_) => None,
        None => network.turning(host, &stands, turns).await?,
    };
    let is_on_its_way = stands == Stands::Moving;
    let nodes = members.iter().map(|member| {
        let runs = told(&member.key);
        let is_away = is_on_its_way && away.contains(&member.key);
        let turn = match (is_away, &runs) {
            (true, _) => Turn::Restarting,
            (false, Some(runs)) => network.turn(newest, runs, Part::Node),
            (false, None) => Turn::Untold,
        };
        let validates = validators.contains(&member.key);
        computer(host, &member.key, validates, runs, turn)
    });
    let is_no_member = |told: &&halo_contract::Running| {
        let mut members = members.iter();
        !members.any(|member| member.key == told.node)
    };
    let apart = halos.iter().filter(is_no_member).map(|told| {
        let runs = told.runs.read();
        let turn = runs.as_ref();
        let turn = turn.map_or(Turn::Untold, |runs| network.turn(newest, runs, Part::Halo));
        computer(host, &told.node, false, runs, turn)
    });
    let (mut nodes, halos) = futures::try_join!(try_join_all(nodes), try_join_all(apart))?;
    nodes.sort_by_key(|computer| !computer.validates);
    Ok(Standing {
        stands,
        nodes,
        halos,
        begins: protocol.begins_at(height),
        turning,
        by_each,
        update: goes.map(ByVote::new),
    })
}

async fn computer(
    host: &Host,
    key: &[u8],
    validates: bool,
    runs: Option<Runs>,
    turn: Turn,
) -> Result<Computer, Error> {
    let commit = runs.and_then(|runs| runs.commit);
    Ok(Computer {
        who: who::read(host, key).await?,
        validates,
        runs: commit.as_ref().map(short),
        turn,
    })
}

/// Which binary of a platform a computer runs: a node holds the halo's code in its own process.
#[derive(Clone, Copy)]
enum Part {
    Node,
    Halo,
}

struct Network {
    height: u64,
    latest: Activation,
    /// Whether each node says on chain what it runs, so the network itself judges a new version.
    nodes_tell: bool,
    decisions: u64,
    epoch_length: u64,
    voted: Option<Vec<CorePlatform>>,
    validators: Vec<Option<Runs>>,
}

impl Network {
    fn offered<'a>(&self, newest: &'a Newest) -> Option<&'a [CorePlatform]> {
        Some(newest.offer.platforms.as_slice()).filter(|platforms| !platforms.is_empty())
    }

    fn known<'a>(&'a self, newest: &'a Newest) -> Option<&'a [CorePlatform]> {
        self.offered(newest).or(self.voted.as_deref())
    }

    fn is_on_it(&self, newest: &Newest, runs: &Runs, part: Part) -> bool {
        let blob = runs.core.as_ref().map(code_id);
        let platforms = self.known(newest).unwrap_or_default();
        let is_the_voted_one = platforms.iter().any(|platform| {
            let binary = match part {
                Part::Node => &platform.node,
                Part::Halo => &platform.halo,
            };
            blob.as_ref() == Some(&binary.blob)
        });
        let commit = runs.commit.as_ref().map(code_id);
        let is_the_same_build = commit.is_some() && commit == newest.offer.commit;
        is_the_voted_one || is_the_same_build
    }

    fn turn(&self, newest: &Newest, runs: &Runs, part: Part) -> Turn {
        match (self.known(newest), self.is_on_it(newest, runs, part)) {
            (None, _) => Turn::Untold,
            (Some(_), true) => Turn::Updated,
            (Some(_), false) => Turn::Behind,
        }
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
        if !self.nodes_tell {
            return self.first_jump(voices, &newest.offer);
        }
        let offered = self.offered(newest);
        let all_on_it = self.all(|runs| self.is_on_it(newest, runs, Part::Node));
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
    ) -> Result<Option<Turning>, Error> {
        let is_decided = matches!(stands, Stands::Unbegun | Stands::Moving);
        let has_begun = self.latest.from <= self.height;
        let is_under_way = is_decided && has_begun;
        if !is_under_way {
            return Ok(None);
        }
        let mut turning = Turning::default();
        if let (Stands::Moving, Some(turns)) = (stands, turns) {
            turning = turning::read(host, &turns, self.validators.len() as u64).await?;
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
            vouched: !self.nodes_tell,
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
