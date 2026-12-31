//! The words of a request nobody on the network reads (the `sealed-asks` trait's `RequestOwn` and
//! `LookUpOwn`), told by an app of the person whose words they are to the computer that answers, over the
//! lane `<model's name>/talk` and never on chain. OwnRounds says which rounds an app has to tell of. The
//! computer has the words in its memory from then on, answers each later round of the talk by them and
//! encrypts what it answers, so no app has to be open for those. What the person says while a round is under
//! way is told at once too (`OwnSaid`), for the next. It lets go of them once the asker says that the talk
//! rests (`OwnRests`) or runs the agent no more, and where a round holds words it was not told, that one is
//! told whole again.
//!
//! An app asks with a [`Talk`], as `lane.follow` signs it for that computer alone. The computer says nothing
//! back: it ends the stream once it took what it was told, and OwnRounds says then that the round is told.
//! The answer is heard as it forms on the feed of its attempt, as any other, and there it is encrypted
//! (`sealed_words::feed`).
use abi::{AccountNumber, Scheme};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use encryption_role::{Key, Sealed};
pub use sealed_asks_trait::{Lookup, Own};
use sealed_words::feed::Begun;
pub use sealed_words::{Check, Text};

pub use crate::OwnAsk;
use crate::feed::Hearing;
use crate::{Attempt, BlobId, Call};

pub const NAME: &str = "talk";
/// The most an app tells at once: all that was said since the talk's last summary.
pub const MOST: usize = 16 << 20;

pub fn lane(program: &str) -> String {
    format!("{program}/{NAME}")
}

/// Whose talk it is, an agent's, and the asker's own name for it.
pub type Called = (AccountNumber, String);

pub fn called(own: &Own) -> Called {
    (own.agent, own.talk.clone())
}

/// A round whose words an app of `own.person` tells, until `is_told`: the computer it is with has them, and all
/// that was said in the talk since.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnRound {
    pub call: u64,
    pub own: Own,
    pub asks: Asks,
    /// None while every account that may answer is at its limit, or none can, and while the program that
    /// asked runs the agent no more, as while the agent is paused.
    pub at: Option<At>,
    pub is_told: bool,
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
    /// Nothing yet: the computer has what the round asks, and lacks what the person said since, which the next
    /// one will. `upto` of it is told with these.
    Said { words: Vec<String>, upto: u64 } = 2,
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
    /// A [`Told`], sealed to the computer's own key ([`crate::sign_in::to_node`]). `upto` as [`Asks::Said`]
    /// has it, and none with the words of the round itself.
    Brings {
        at: Hearing,
        told: Vec<u8>,
        upto: Option<u64>,
    } = 0,
    /// This app never can tell the words. The round fails, since nobody would hear of it otherwise, but
    /// where another app told them.
    CannotTell { at: Hearing } = 1,
}

impl Talk {
    pub fn at(&self) -> Hearing {
        match self {
            Talk::Brings { at, .. } | Talk::CannotTell { at } => *at,
        }
    }
}

/// The words of a round: the text of each encrypted part of what it asks that was said to its agent, or by
/// it. `gone` are those that the device telling it opens with none of the keys it was handed, by the checks
/// that stand beside them: the computer asks for no others in their place.
#[derive(Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Told {
    pub texts: Vec<Text>,
    pub gone: Vec<Check>,
}

impl std::fmt::Debug for Told {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Told { texts, gone } = self;
        write!(f, "Told({} texts, {} gone)", texts.len(), gone.len())
    }
}

/// The name the key of a round's feed is encrypted by.
pub fn feed_item(own: &Own) -> String {
    format!("{}/heard", own.item)
}

/// How the feed of a round begins whose key the computer drew for it, `key` that one encrypted by the name
/// [`feed_item`] for the person's devices.
pub fn begun(own: &Own, key: Sealed) -> Begun {
    Begun {
        item: feed_item(own),
        key,
    }
}

/// What a computer needs of an attempt whose words a key may tell it: that key's scheme, by which it checks
/// who asks, the call as it stands and the attempt.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Telling {
    pub scheme: Scheme,
    pub call: Call,
    pub attempt: Attempt,
}

/// An attempt at a round of a talk whose words the computer it is given to has.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Due {
    pub call: Call,
    pub attempt: Attempt,
    /// How the key stands that its answer is encrypted for. None: nobody has made one.
    pub under: Option<Key>,
}

/// How a talk stands for the computer that was told its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Now {
    /// None once that computer has to let go of them.
    pub due: Option<Vec<Due>>,
    /// The key of each file it was told them by, sealed to that computer: those the talk began with first,
    /// then what was said since, in that order. Each is named until the computer says that it removed it.
    pub files: Vec<Vec<u8>>,
}
