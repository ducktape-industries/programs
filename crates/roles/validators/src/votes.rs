//! How a vote stands, what came of one that passed, and what is announced of it.
use ::program::{AccountNumber, ProgramId};
use abi::open::{Later, Open};
use awaits_role::AwaitedCall;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::motion::Motion;
use crate::passed::Passed;
use crate::protocol::{Activation, Core};
use crate::web::Web;

/// Which votes are asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WhichVotes {
    /// Those with a vote or an ask that have not passed.
    Open,
    /// Those that passed, the last one first.
    Passed,
    /// By the sha256 of the motion's bytes.
    These(Vec<Vec<u8>>),
}

/// All there is of the vote on one motion.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct VoteStands {
    /// The sha256 of the motion's bytes.
    pub id: Vec<u8>,
    /// None where only the decision was kept.
    pub motion: Option<Open<Motion>>,
    /// The validators still seated that voted for it.
    pub voters: Vec<Vec<u8>>,
    /// The block it is carried out from, where it has its votes and waits for an epoch to open.
    pub from: Option<u64>,
    /// None where nobody asked people for it, or it passed.
    pub asked: Option<Request>,
    /// When it passed last, though it may be open anew.
    pub passed: Option<PassedVote>,
}

/// What people were asked to vote for: by whom, with which note, whose answer it waits on, and who
/// turned it down.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Request {
    pub by: AccountNumber,
    pub note: String,
    pub waits_on: Vec<AccountNumber>,
    pub declined: Vec<AccountNumber>,
}

/// What came of a vote that passed, as [`Passed`] has it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PassedVote {
    pub asked_by: Option<AccountNumber>,
    /// The time it passed, none where that was not kept.
    pub at: Option<u64>,
    pub decision: Decision,
    /// The block of the last answer to an op it sent, or the one it passed in.
    pub answered: u64,
    /// The programs whose changes the programs role left out of an op it applied.
    pub left_out: Vec<ProgramId>,
}

impl VoteStands {
    /// The vote as it passed last, none where it did not or its motion was not kept.
    pub fn as_passed(&self) -> Option<Passed> {
        let came = self.passed.clone()?;
        Some(Passed {
            motion: self.motion.clone()?,
            asked_by: came.asked_by,
            at: came.at?,
            decision: came.decision,
            answered: came.answered,
            left_out: came.left_out,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Voted {
    Counted { votes: u64, needed: u64 },
    Enacted,
}

/// What became of a motion that passed. Whoever fills the role carries out any but a `Role` motion
/// itself, which then stands as applied; a `Role` motion's op is answered by the program bound to the
/// role.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Outcome {
    /// Sent, and not answered yet.
    Sent,
    Applied,
    /// The role's program refused it: the vote stands, and the op changed nothing.
    Refused {
        code: String,
        why: String,
    },
    /// What became of each part of a `Together`, in its order; one left out reads as refused.
    Each(Vec<Outcome>),
}

impl Outcome {
    pub fn is_on_its_way(&self) -> bool {
        match self {
            Outcome::Sent => true,
            Outcome::Applied | Outcome::Refused { .. } => false,
            Outcome::Each(parts) => parts.iter().any(Outcome::is_on_its_way),
        }
    }

    /// Whether nothing of what the motion asked for was carried out.
    pub fn is_refused(&self) -> bool {
        match self {
            Outcome::Refused { .. } => true,
            Outcome::Applied | Outcome::Sent => false,
            Outcome::Each(parts) => parts.iter().all(Outcome::is_refused),
        }
    }
}

/// The last time a motion passed: at which block, and what became of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Decision {
    pub height: u64,
    pub outcome: Outcome,
}

/// Announced at the subscriptions role as the validators' vote takes it up, below the program's own
/// address: the web app every node serves, at `web`, the binaries the nodes run, at `core`, and the
/// protocol version in force from the block it begins at, at `rules`. Each in a run of its own in the
/// block after, so nobody who hears of a vote can undo it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Adopted {
    Web(Web),
    Core(Core),
    Rules(Activation),
}

/// The op a person entrusts for their votes to be cast, by its name.
pub const VOTE: &str = "vote";

/// The kind an [`Adopted`] is announced as.
pub const ADOPTED_KIND: &str = "adopted";

/// The kind a [`VoteEnd`] is announced as.
pub const VOTED_KIND: &str = "voted";

/// What came of a vote on an op for a role's program, announced below the program's own address at the
/// link it is read under, `vote/<the motion's sha256 in hex>`, in a run of its own in the block after.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct VoteEnd {
    pub role: String,
    pub op: Vec<u8>,
    pub came: VoteCame,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum VoteCame {
    Applied = 0,
    Refused {
        why: String,
    } = 1,
    /// It passed, and the op it sent as this call goes on.
    GoesOn(AwaitedCall) = 2,
    /// The motion is gone with no vote passed.
    Dropped {
        why: String,
    } = 3,
}

/// What stands before a vote's id in its link.
pub const OBJECT: &str = "vote";

/// The key of the request that asks `account` to vote for the motion of this sha256, at the
/// approvals role.
pub fn request_key(motion: &[u8], account: AccountNumber) -> String {
    format!("{}/{account}", abi::hex(motion))
}

/// A motion waiting for votes, in its own bytes, and the validators still seated that cast one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waiting {
    pub motion: Open<Motion>,
    pub voters: Vec<Vec<u8>>,
    /// The block a motion that has its votes is carried out from, where it waits for an epoch to open.
    pub from: Later<Option<u64>>,
}
