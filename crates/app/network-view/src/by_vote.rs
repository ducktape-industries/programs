//! What a vote on the network's own software puts up, the core or the rules it brings, and the votes
//! already open for the same (README).
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Source, Upgrade, after_opening};
use valset_contract::{Begin, CoreUpdate, Later, Motion, Open};
use view::methods::catalog::CorePlatform;
use view::prelude::*;

use crate::core;
use crate::request::Request;
use crate::who::{self, Who};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByVote {
    pub goes: Goes,
    pub ballots: Vec<Ballot>,
    pub request: Option<Request>,
    pub another_voter: Option<Who>,
}

/// A vote open for it, and who cast one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ballot {
    pub motion: Vec<u8>,
    pub voters: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goes {
    /// The core itself, voted beside the `previous`th decision on what the nodes run.
    Core {
        previous: u64,
        platforms: Vec<CorePlatform>,
        source: Option<Vec<u8>>,
    },
    /// A later protocol version, which the nodes execute already.
    Version {
        runs: u64,
        since: u64,
        next: u64,
        epoch_length: u64,
        vouched: bool,
    },
}

/// How the source the leading vote names differs from the one this page was given for the same
/// binaries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Apart {
    /// It names none this page reads.
    Unnamed {
        given: Source,
    },
    Code {
        voted: Source,
        given: Source,
    },
    /// The same code, built another way.
    Build,
}

impl ByVote {
    pub fn new(goes: Goes) -> Self {
        Self {
            goes,
            ballots: Vec::new(),
            request: None,
            another_voter: None,
        }
    }

    pub fn takes(&mut self, waiting: &valset_contract::Waiting) -> bool {
        let Some(motion) = waiting.motion.read() else {
            return false;
        };
        let is_for_it = self.goes.is_what(&motion);
        if is_for_it {
            self.ballots.push(Ballot {
                motion: abi::encode(&motion),
                voters: waiting.voters.clone(),
            });
        }
        is_for_it
    }

    pub fn waits_for_approval(&self) -> bool {
        let is_asked = self.request.as_ref().is_some_and(Request::waits);
        is_asked || !self.ballots.is_empty()
    }

    pub fn leading(&self) -> Option<&Ballot> {
        self.ballots.iter().max_by_key(|ballot| ballot.voters.len())
    }

    pub fn is_asked_by(&mut self, requests: &[Request]) {
        let is_for_it = |request: &&Request| {
            let motion = abi::decode::<Motion>(&request.motion);
            motion.is_ok_and(|motion| self.goes.is_what(&motion))
        };
        self.request = requests.iter().find(is_for_it).cloned();
    }

    /// The motion people are asked to approve already: the one furthest along.
    fn stands(&self) -> Option<Motion> {
        let voted = self.leading().map(|ballot| &ballot.motion);
        let asked = self.request.as_ref().map(|request| &request.motion);
        abi::decode(voted.or(asked)?).ok()
    }

    pub fn motion(&self) -> Option<Motion> {
        self.stands().or_else(|| self.goes.opens())
    }

    /// The version each validator votes for from its own computer, where `counted` is the first block by
    /// which every vote it takes can be cast.
    pub fn by_command(&self, counted: u64) -> Option<Upgrade> {
        match self.stands() {
            Some(Motion::Upgrade(change) | Motion::UpgradeVouched(change)) => Some(change),
            _ => self.goes.upgrades(counted),
        }
    }

    pub async fn read_another_voter(&mut self, host: &Host, ours: &[Vec<u8>]) -> Result<(), Error> {
        let voters = self.leading().filter(|_| self.source_apart().is_some());
        let voters = voters.map(|ballot| ballot.voters.as_slice());
        let mut voters = voters.unwrap_or_default().iter();
        let Some(other) = voters.find(|voter| !ours.contains(voter)).cloned() else {
            return Ok(());
        };
        self.another_voter = Some(who::read(host, &other).await?);
        Ok(())
    }

    pub fn source_apart(&self) -> Option<Apart> {
        let Goes::Core { source, .. } = &self.goes else {
            return None;
        };
        let given: Source = abi::open::read(source.as_ref()?)?;
        let Motion::CoreUpdate(update) = self.stands()? else {
            return None;
        };
        let voted = update.read()?.source.0;
        let Some(voted) = voted.and_then(|voted| voted.read()) else {
            return Some(Apart::Unnamed { given });
        };
        let code = |source: &Source| (source.repository.clone(), source.commit);
        let is_the_same_code = code(&voted) == code(&given);
        match (voted == given, is_the_same_code) {
            (true, _) => None,
            (false, true) => Some(Apart::Build),
            (false, false) => Some(Apart::Code { voted, given }),
        }
    }

    pub fn binaries(&self) -> Vec<String> {
        let Goes::Core { platforms, .. } = &self.goes else {
            return Vec::new();
        };
        platforms
            .iter()
            .flat_map(|platform| [&platform.node, &platform.halo])
            .map(|binary| binary.blob.clone())
            .collect()
    }
}

impl Goes {
    fn is_what(&self, motion: &Motion) -> bool {
        match (self, motion) {
            (
                Self::Core {
                    previous,
                    platforms: offered,
                    ..
                },
                Motion::CoreUpdate(update),
            ) => update.read().is_some_and(|update| {
                update.previous == *previous && core::named(&update.platforms) == *offered
            }),
            (
                Self::Version {
                    runs,
                    since,
                    next,
                    vouched,
                    ..
                },
                Motion::Upgrade(change) | Motion::UpgradeVouched(change),
            ) => {
                let is_vouched = matches!(motion, Motion::UpgradeVouched(_));
                let (was, becomes) = (change.previous, change.next);
                let offered = (*runs, *since, *next, *vouched);
                (was.version, was.from, becomes.version, is_vouched) == offered
            }
            (
                Self::Version {
                    runs,
                    since,
                    next,
                    vouched: false,
                    ..
                },
                Motion::Begin(begin),
            ) => {
                let was = begin.previous;
                (was.version, was.from, begin.version) == (*runs, *since, *next)
            }
            _ => false,
        }
    }

    fn opens(&self) -> Option<Motion> {
        Some(match self {
            Self::Core {
                previous,
                platforms,
                source,
            } => Motion::CoreUpdate(Open::of(&CoreUpdate {
                previous: *previous,
                platforms: core::platforms(platforms)?,
                source: Later(source.clone().map(Open::carried)),
            })),
            Self::Version {
                runs, since, next, ..
            } => Motion::Begin(Begin {
                previous: Activation {
                    version: *runs,
                    from: *since,
                },
                version: *next,
            }),
        })
    }

    fn upgrades(&self, counted: u64) -> Option<Upgrade> {
        let Self::Version {
            runs,
            since,
            next,
            epoch_length,
            ..
        } = self
        else {
            return None;
        };
        Some(Upgrade {
            previous: Activation {
                version: *runs,
                from: *since,
            },
            next: Activation {
                version: *next,
                from: after_opening(counted, *epoch_length)?,
            },
        })
    }
}
