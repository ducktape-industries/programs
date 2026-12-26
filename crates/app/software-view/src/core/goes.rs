//! What a vote on the network's own core puts up, the core or the rules it brings, and the votes
//! already open for the same (README).
use valset_contract::protocol::{Activation, Source, Upgrade, after_opening};
use valset_contract::{Begin, CoreUpdate, Later, Motion, Open};
use view::methods::catalog::CorePlatform;
use view::prelude::*;

use vote_view::open::Vote;
use vote_view::who::{self, Who};

use super::standing;

/// `votes` are those open for it, alone or among other changes, the one furthest along first, and
/// `others` those for another core in its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByVote {
    pub goes: Goes,
    pub votes: Vec<Vote>,
    pub others: Vec<Vote>,
    pub another_voter: Option<Who>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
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

/// The version a command on each validator's computer votes for, and how many voted for it already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    pub change: Upgrade,
    pub voters: usize,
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
            votes: Vec::new(),
            others: Vec::new(),
            another_voter: None,
        }
    }

    pub fn takes(&mut self, vote: &Vote) {
        let is_for_another = |motion: &Motion| self.goes.is_in_place_of(motion);
        if self.motion_in(vote).is_some() {
            self.votes.push(vote.clone());
        } else if vote.motions().iter().any(is_for_another) {
            self.others.push(vote.clone());
        }
    }

    pub fn leading(&self) -> Option<&Vote> {
        self.votes.first()
    }

    fn motion_in(&self, vote: &Vote) -> Option<Motion> {
        let mut motions = vote.motions().into_iter();
        motions.find(|motion| self.goes.is_what(motion))
    }

    fn stands(&self) -> Option<Motion> {
        self.motion_in(self.leading()?)
    }

    /// The version each validator votes for from its own computer after block `now`: one an open vote can
    /// still bring, else one with `to_vote` blocks or more left to vote for it. Every page names the same
    /// one meanwhile, since votes for different ones do not count together.
    pub fn by_command(&self, now: u64, to_vote: u64) -> Option<Command> {
        let mut votes = self.votes.iter();
        votes
            .find_map(|vote| self.still_brings(vote, now))
            .or_else(|| {
                Some(Command {
                    change: self.goes.upgrades((now / to_vote + 2) * to_vote)?,
                    voters: 0,
                })
            })
    }

    fn still_brings(&self, vote: &Vote, now: u64) -> Option<Command> {
        let (Motion::Upgrade(change) | Motion::UpgradeVouched(change)) = self.motion_in(vote)?
        else {
            return None;
        };
        let cast_at = now + 1;
        let first = self.goes.upgrades(cast_at)?.next.from;
        (change.next.from >= first).then_some(Command {
            change,
            voters: vote.voters.len(),
        })
    }

    pub async fn read_another_voter(&mut self, host: &Host, ours: &[Vec<u8>]) -> Result<(), Error> {
        let voters = self.leading().filter(|_| self.source_apart().is_some());
        let voters = voters.map(|vote| vote.voters.as_slice());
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
                update.previous == *previous && standing::named(&update.platforms) == *offered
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

    /// Whether `motion` is for a core beside the same decision, whichever core that is.
    fn is_in_place_of(&self, motion: &Motion) -> bool {
        let (Self::Core { previous, .. }, Motion::CoreUpdate(update)) = (self, motion) else {
            return false;
        };
        update
            .read()
            .is_some_and(|update| update.previous == *previous)
    }

    pub fn opens(&self) -> Option<Motion> {
        Some(match self {
            Self::Core { .. } => Motion::CoreUpdate(Open::of(&self.core()?)),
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

    /// The core a vote for it names, none where what goes up is no core.
    pub fn core(&self) -> Option<CoreUpdate> {
        let Self::Core {
            previous,
            platforms,
            source,
        } = self
        else {
            return None;
        };
        Some(CoreUpdate {
            previous: *previous,
            platforms: standing::platforms(platforms)?,
            source: Later(source.clone().map(Open::carried)),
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
