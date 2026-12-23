//! What goes up by the validators' vote itself, beside the apps programs lands: the web app and the
//! network's own core. Each is one of the updates, with the votes already open for it (README).
use serde::{Deserialize, Serialize};
use valset_contract::protocol::{Activation, Upgrade, after_opening};
use valset_contract::{CoreUpdate, Motion, Open};
use view::methods::catalog::CorePlatform;

use crate::core_row;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ByVote {
    pub id: String,
    /// What a vote puts up; none where the network has it already.
    pub goes: Option<Goes>,
    /// The app whose update has to land first, where the network's own does not know this vote.
    pub after: Option<String>,
    pub ballots: Vec<Ballot>,
}

/// A vote open for it, and who cast one.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ballot {
    pub motion: Vec<u8>,
    pub voters: Vec<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Goes {
    Web(String),
    /// The core itself, voted beside the `previous`th decision on what the nodes run.
    Core {
        previous: u64,
        platforms: Vec<CorePlatform>,
    },
    /// The first jump of a network whose protocol cannot hear what its nodes run yet.
    Version {
        runs: u64,
        since: u64,
        next: u64,
        epoch_length: u64,
    },
}

impl ByVote {
    pub fn new(id: &str, goes: Option<Goes>) -> Self {
        Self {
            id: id.to_owned(),
            goes,
            after: None,
            ballots: Vec::new(),
        }
    }

    pub fn takes(&mut self, waiting: &valset_contract::Waiting) -> bool {
        let Some(motion) = waiting.motion.read() else {
            return false;
        };
        let is_for_it = self.goes.as_ref().is_some_and(|goes| goes.is_what(&motion));
        if is_for_it {
            self.ballots.push(Ballot {
                motion: abi::encode(&motion),
                voters: waiting.voters.clone(),
            });
        }
        is_for_it
    }

    pub fn leading(&self) -> Option<&Ballot> {
        self.ballots.iter().max_by_key(|ballot| ballot.voters.len())
    }

    /// The vote that joins the one furthest along, or opens it: `counted` is the first block by which
    /// every vote it takes can be cast.
    pub fn vote(&self, counted: u64) -> Option<valset_contract::Op> {
        let motion = match self.leading() {
            Some(ballot) => abi::decode(&ballot.motion).ok()?,
            None => self.goes.as_ref()?.opens(counted)?,
        };
        Some(valset_contract::Op::Vote(motion))
    }

    pub fn binaries(&self) -> Vec<String> {
        let Some(Goes::Core { platforms, .. }) = &self.goes else {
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
            (Self::Web(code), Motion::Web { archive }) => {
                schedule_view::code_of(code).as_ref() == Some(archive)
            }
            (
                Self::Core {
                    previous,
                    platforms: offered,
                },
                Motion::CoreUpdate(update),
            ) => update.read().is_some_and(|update| {
                update.previous == *previous && core_row::named(&update.platforms) == *offered
            }),
            (
                Self::Version {
                    runs, since, next, ..
                },
                Motion::Upgrade(change),
            ) => {
                let (was, becomes) = (change.previous, change.next);
                (was.version, was.from, becomes.version) == (*runs, *since, *next)
            }
            _ => false,
        }
    }

    fn opens(&self, counted: u64) -> Option<Motion> {
        Some(match self {
            Self::Web(code) => Motion::Web {
                archive: schedule_view::code_of(code)?,
            },
            Self::Core {
                previous,
                platforms,
            } => Motion::CoreUpdate(Open::of(&CoreUpdate {
                previous: *previous,
                platforms: core_row::platforms(platforms)?,
            })),
            Self::Version {
                runs,
                since,
                next,
                epoch_length,
            } => Motion::Upgrade(Upgrade {
                previous: Activation {
                    version: *runs,
                    from: *since,
                },
                next: Activation {
                    version: *next,
                    from: after_opening(counted, *epoch_length)?,
                },
            }),
        })
    }
}
