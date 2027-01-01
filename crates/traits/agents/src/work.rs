//! The rows that say in which conversations an agent works, where and on what.
use abi::AccountNumber;
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::Principal;
use resource_trait::{Address, Resource};
use store::standings::On;

/// An agent `account` may ask.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskableAgent {
    pub agent: AccountNumber,
    pub name: String,
}

/// Which conversations of the agents are asked about.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Which {
    /// Those at work.
    AtWork = 0,
    /// Those at work at this place, its threads counted: one has a row for each thread it answers in.
    At(Address) = 1,
    /// Those at work at any part of this resource, and not at the whole of it.
    PartsOf(Resource) = 2,
    /// The open ones at what a duck:// link names: those held for it, or the one it links.
    Link(String) = 3,
    /// The open ones of these.
    These(Vec<u64>) = 4,
    /// The open ones of an agent, newest first.
    Of(AccountNumber) = 5,
    /// Those that wrote these posts, by the message id of each, open or not.
    Wrote(Vec<String>) = 6,
}

/// A conversation an agent works in: whose it is, where it is held and what for. No step of its turn
/// moves this; what it does now is `Now`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Work {
    pub conversation: u64,
    pub agent: AccountNumber,
    /// Where it answers at the place asked about, with its thread; none where no place was asked about.
    pub at: Option<Address>,
    /// Whether it only holds what was said there, while its turn runs elsewhere.
    pub is_held: bool,
    /// The place it is held for, with its thread; none where it is held for no place.
    pub held_for: Option<Stood>,
    /// Whether it takes what is said to its agent anywhere else.
    pub is_inbox: bool,
    /// What its agent says it is about.
    pub topic: Option<String>,
    /// The message that last asked it for something.
    pub asked: Option<AskedIn>,
    pub is_at_work: bool,
    /// When it came to rest, in ms; none at work, and before anything was said in it.
    pub rests_since: Option<u64>,
    /// What it rests until, where that is known.
    pub waits_on: Option<On>,
    /// The model that answers in it, where it keeps to one.
    pub model: Option<String>,
    /// Those of the posts asked about that it wrote.
    pub wrote: Vec<Wrote>,
    /// The instant (Unix ms) named by `waits_on`'s words, only when the wait is for a booked time.
    pub booked_for: Later<Option<u64>>,
}

impl Work {
    /// The thread it answers in at the place asked about.
    pub fn thread(&self) -> Option<u64> {
        self.at.as_ref()?.thread()
    }

    /// One `agent` is at work in, held for no place: a view's test says the rest of it.
    pub fn of(agent: AccountNumber, conversation: u64) -> Work {
        Work {
            conversation,
            agent,
            at: None,
            is_held: false,
            held_for: None,
            is_inbox: false,
            topic: None,
            asked: None,
            is_at_work: true,
            rests_since: None,
            waits_on: None,
            model: None,
            wrote: Vec::new(),
            booked_for: Later(None),
        }
    }
}

/// A place work is done or asked for at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stood {
    pub at: Address,
    /// Whether people talk of anything there, so that the place does not say what the work is.
    pub is_a_room: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AskedIn {
    pub place: Stood,
    pub seq: u64,
    pub by: Principal,
}

/// A post by the message it is, and the model's answer it was written in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Wrote {
    pub message: String,
    pub made: Option<Made>,
}

/// An answer of a model and its tokens.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Made {
    pub model: String,
    /// How hard it was told to think, in a word.
    pub effort: Option<String>,
    pub read: u64,
    /// How many of those it read again at less.
    pub cached: u64,
    pub wrote: u64,
    /// How much of what the model takes at once was filled, in percent.
    pub filled: Option<u64>,
}

impl Made {
    /// A model reads something at every call, so one that read and wrote nothing is one whose count
    /// nobody told.
    pub fn is_counted(&self) -> bool {
        (self.read > 0) | (self.wrote > 0)
    }
}
