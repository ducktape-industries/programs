//! What the validators vote for, and who validates once it is carried out.
use ::program::ProgramId;
use abi::kernel::validators::{Limits, QueryPolicy};
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::few::Few;
use crate::passed::taken_out;
use crate::protocol::{Activation, Core, Import, Platform, Source, Upgrade};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Motion {
    Promote {
        key: Vec<u8>,
    },
    Demote {
        key: Vec<u8>,
    },
    Remove {
        key: Vec<u8>,
    },
    Door {
        open: bool,
    },
    /// The validators' vote on an op of the program bound to `role`:
    /// on enactment the op runs on that program as the vote.
    Role {
        role: String,
        op: Vec<u8>,
    },
    Queries {
        policy: QueryPolicy,
    },
    ImportProtocol(Box<Import>),
    Upgrade(Upgrade),
    /// The node and halo binaries of the latest adopted protocol version, per platform.
    Core(Core),
    /// The web app every node serves: a held blob of kind `web`.
    Web {
        archive: abi::BlobId,
    },
    Setting(Setting),
    /// A core for every node and halo to become, the validators in turn ([`Turns`](crate::protocol::Turns)). The protocol
    /// version stays: an `Upgrade` vote begins the newer one that core executes.
    CoreUpdate(Open<CoreUpdate>),
    /// An `Upgrade` where nodes do not yet say what they execute (below `Version::Running`): who votes
    /// it says that their own node executes the version, so one vote never counts for two validators.
    UpgradeVouched(Upgrade),
    /// An `Upgrade` that names no block: it begins at the first one it can once the vote passes.
    Begin(Begin),
    /// `Web` in place of the web app it names: void once the network serves another.
    WebUpdate(WebUpdate),
    /// Several motions as one: one vote, one count and one request. Once it passes, each part that
    /// can still be carried out is, and any other is left out with its reason (`Outcome::Each`).
    Together(Vec<Part>),
    /// Whether the network is over, for everybody in it. It ends nothing by itself: who runs a computer of it takes
    /// that off once people were told. One that goes on after all is told so by the other word.
    End {
        ended: bool,
    },
}

/// One of the motions a `Motion::Together` holds, each of a kind another vote can take back.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Part {
    Core(Open<CoreUpdate>),
    Web(WebUpdate),
    /// `with` names the programs whose change in the same vote the op is for: it is sent only if none
    /// of them was left out.
    Role {
        role: String,
        op: Vec<u8>,
        with: Vec<ProgramId>,
    },
}

impl Part {
    /// The programs whose change in the same vote the part is for; none for a part of its own.
    pub fn goes_with(&self) -> &[ProgramId] {
        match self {
            Part::Role { with, .. } => with,
            Part::Core(_) | Part::Web(_) => &[],
        }
    }

    pub fn motion(&self) -> Motion {
        match self {
            Part::Core(update) => Motion::CoreUpdate(update.clone()),
            Part::Web(update) => Motion::WebUpdate(*update),
            Part::Role { role, op, .. } => Motion::Role {
                role: role.clone(),
                op: op.clone(),
            },
        }
    }
}

/// `previous` is the web app the network serves as the vote opened, `None` where the vote had put up
/// none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WebUpdate {
    pub previous: Option<abi::BlobId>,
    pub archive: abi::BlobId,
}

/// `previous` is the version in force as the vote opened: it is void once another is decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Begin {
    pub previous: Activation,
    pub version: u64,
}

/// What the validators' vote moves of what the network runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Setting {
    /// What a frame, a run and a block may spend, `None` to run without limits.
    Limits(Option<Limits>),
    /// The most members the network admits.
    MemberCap { members: u32 },
    /// The milliseconds between blocks, above zero.
    BlockTime { millis: u64 },
    /// The bytes one preparation of new code may hold.
    PreparationMemory { bytes: u64 },
}

/// `previous` is how many decisions on what the nodes run stood as the vote opened
/// (`decisions` of `Settings`): it is void once another passes.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CoreUpdate {
    pub previous: u64,
    pub platforms: Vec<Platform>,
    pub source: Later<Option<Open<Source>>>,
}

/// Who validates once a motion is carried out.
pub fn validators_after(validators: &[Vec<u8>], motion: &Motion) -> Vec<Vec<u8>> {
    let goes = unseats(motion);
    let stay = validators.iter().filter(|key| !goes.contains(key));
    let comes = match motion {
        Motion::Promote { key } if !validators.contains(key) => Some(key),
        _ => None,
    };
    stay.chain(comes).cloned().collect()
}

pub fn stops_after(validators: &[Vec<u8>], motion: &Motion) -> Option<Few> {
    let left = validators_after(validators, motion).len();
    let moves_a_seat = left != validators.len();
    Few::of(left).filter(|_| moves_a_seat)
}

/// The computers a motion leaves without a validator's seat, if they had one.
fn unseats(motion: &Motion) -> Vec<Vec<u8>> {
    match motion {
        Motion::Demote { key } | Motion::Remove { key } => vec![key.clone()],
        Motion::Role { role, op } => taken_out(role, op).into_iter().collect(),
        Motion::Together(parts) => {
            let roles = parts.iter().filter_map(|part| match part {
                Part::Role { role, op, .. } => taken_out(role, op),
                Part::Core(_) | Part::Web(_) => None,
            });
            roles.collect()
        }
        _ => Vec::new(),
    }
}
