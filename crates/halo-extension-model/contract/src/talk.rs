//! The words of a request nobody on the network reads (the `harness-provider` trait's `RequestOwn` and
//! `LookUpOwn`), told by an app of the person whose words they are to the computer that answers, over the
//! lane `<model's name>/talk` and never on chain. OwnRounds says which rounds an app has to tell of, and
//! the computer keeps nothing of a round once it is over, so each is told whole.
//!
//! An app asks with a [`Talk`], as `lane.follow` signs it for that computer alone. It hears what comes of
//! `Brings` as `sealed_words::feed` has it: the words as they form, and then an [`Answered`], whose texts it
//! encrypts for `Lands`. Every app that brings the same attempt hears the one answer there is.
use abi::Scheme;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use encryption_role::Sealed;
pub use harness_provider_trait::{Lookup, Own};
pub use sealed_words::Text;
use sealed_words::feed::Begun;

pub use crate::OwnAsk;
use crate::feed::Hearing;
use crate::{Attempt, BlobId, Call};

pub const NAME: &str = "talk";
/// What the computer signs an [`Answered`] for (`program::view_sign`).
pub const PURPOSE: &str = "model-talk/v1";
/// The most an app tells at once: all that was said since the talk's last summary.
pub const MOST: usize = 16 << 20;

pub fn lane(program: &str) -> String {
    format!("{program}/{NAME}")
}

/// A round whose words an app of `own.person` tells.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnRound {
    pub call: u64,
    pub own: Own,
    pub asks: Asks,
    /// None while every account that may answer is at its limit, or none can.
    pub at: Option<At>,
}

/// What a round asks, whose encrypted parts are what the app tells.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Asks {
    /// A model, by a request in the harness wire, its parts joined in order.
    Model(Vec<BlobId>) = 0,
    /// The program the talk is of.
    LooksUp(Lookup) = 1,
}

/// The attempt at a round that is under way: its number, the block it was given to `node` in, and that
/// computer.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct At {
    pub node: Vec<u8>,
    pub turn: u64,
    pub since: u64,
}

impl OwnRound {
    pub fn attempt(&self) -> Option<Hearing> {
        let At { turn, since, .. } = self.at.as_ref()?;
        Some(Hearing {
            call: self.call,
            turn: *turn,
            since: *since,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Talk {
    /// A [`Told`], sealed to the computer's own key ([`crate::sign_in::to_node`]).
    Brings { at: Hearing, told: Vec<u8> } = 0,
    /// The answer as it was heard, and each of its texts encrypted, in their order. Answered with a
    /// [`Landed`].
    Lands {
        at: Hearing,
        signed: Signed,
        sealed: Vec<Sealed>,
    } = 1,
    /// The answer this app was given a feed of ended before it was whole, or this app never can tell the
    /// words. The round fails, since the same would only happen again, but where another app's words are
    /// being answered: that answer is still to come.
    Broke { at: Hearing } = 2,
}

impl Talk {
    pub fn at(&self) -> Hearing {
        match self {
            Talk::Brings { at, .. } | Talk::Lands { at, .. } | Talk::Broke { at } => *at,
        }
    }
}

/// The words of a round: the text of each encrypted part of what it asks, by the check that stands
/// beside the part. `key` is drawn for this telling, and `for_devices` is the same encrypted under the
/// thing's own key by the name [`feed_item`], for the person's other devices.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Told {
    pub key: [u8; 32],
    pub for_devices: Sealed,
    pub texts: Vec<Text>,
}

impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Told({} texts)", self.texts.len())
    }
}

/// The name the key of a round's feed is encrypted by.
pub fn feed_item(own: &Own) -> String {
    format!("{}/heard", own.item)
}

/// How the feed of a round begins that was `told`, with `salt` drawn for this answer.
pub fn begun(own: &Own, told: &Told, salt: [u8; 32]) -> Begun {
    Begun {
        item: feed_item(own),
        key: told.for_devices.clone(),
        salt,
    }
}

/// An answer whose texts are still to be encrypted: the [`crate::Report`] that lands it, each of its
/// encrypted parts blank, signed by the computer that made it, so that no app has the agent say or do what
/// it did not.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Signed {
    pub report: Vec<u8>,
    pub signature: Vec<u8>,
}

impl Signed {
    /// What is signed: which attempt it answers, and the report.
    pub fn message(attempt: &Attempt, report: &[u8]) -> Vec<u8> {
        abi::encode(&(attempt, report))
    }
}

/// What a whole answer is as an app hears it (`sealed_words::feed::Said::Answer`): what is signed, and what
/// goes in its blank parts, in their order.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Answered {
    pub signed: Signed,
    pub texts: Vec<Text>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Landed {
    /// The answer stands on chain, or the round was over before it came.
    Over = 0,
    /// The thing's key has changed since: encrypt the texts again, once there is the next.
    KeyBehind = 1,
    /// Refused, and why.
    Refused(String) = 2,
}

/// What a computer needs of an attempt whose words a key may tell it: that key's scheme, by which it checks
/// who asks, the call as it stands and the attempt.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Telling {
    pub scheme: Scheme,
    pub call: Call,
    pub attempt: Attempt,
}
