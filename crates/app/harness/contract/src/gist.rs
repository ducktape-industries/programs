//! What a conversation's frames come to for whoever follows its work: what was said to it and by
//! it, and each call it made in the tool's own words, without what the call took or answered.
use crate::{Place, Principal, Spot, ToolKind};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// One frame, as `Gists` answers it: what is told of it, in order, and nothing for a frame that is
/// the conversation's own affair.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Gist {
    pub seq: u64,
    pub time: u64,
    pub told: Vec<Open<GistTold>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum GistTold {
    /// Somebody said this to it.
    Asked(Asked),
    /// It made this call, in the words its tool gives itself.
    Called {
        part: GistPart,
        doing: String,
        kind: Option<ToolKind>,
    },
    /// It posted this, as the message of this id. A post at the top level is said in the threads of
    /// its place that it links too, `linked`, since that is where the word for a buried one goes.
    Posted {
        part: GistPart,
        message: String,
        at: Option<Place>,
        linked: Vec<Place>,
        text: String,
    },
    /// Its turn ended here: it called nothing that brings an answer back. The words are the ones it
    /// ended on, where it called nothing.
    Ended { text: Option<String> },
    /// This call came back, with the duck:// links it answered where it writes.
    CameBack { call: String, links: Vec<String> },
    /// This call was refused: these parts of it, or the whole of it where none is named.
    Refused { call: String, parts: Vec<u32> },
}

/// The frames of one conversation that led to a post, or, with no post named, to where it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stretch {
    pub thread: u64,
    pub since: Since,
    /// The message id of the post that ends it.
    pub to: Option<String>,
}

/// Where a stretch begins: at an earlier post, by its message id (its frame where the same
/// conversation made it, else the time it was made), or at a time in ms.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Since {
    Post(String),
    Time(u64),
}

/// Who said what to it, and where. `answered_at` is every place where what it posts answers this,
/// none where no answer is owed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub by: Principal,
    pub name: Option<String>,
    pub at: Option<Spot>,
    pub text: String,
    pub answered_at: Vec<Place>,
}

/// One call of a turn: its id, and which of a `gather`'s calls it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct GistPart {
    pub call: String,
    pub nth: u32,
}
