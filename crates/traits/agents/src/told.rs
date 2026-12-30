//! What a conversation's frames come to for whoever follows its work: what its agent was asked, did
//! and posted, without what was said in it.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

abi::words! {
    /// What kind of act a tool's call is, read off what the tool sends.
    pub enum ToolKind {
        /// It only reads.
        Looks = 0,
        /// It changes something.
        Writes = 1,
        /// It runs work on a computer.
        Runs = 2,
    }
}

/// One frame: what is told of it, in order, and nothing for a frame that is the conversation's own
/// affair.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Gist {
    pub seq: u64,
    pub time: u64,
    pub told: Vec<Open<Told>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Told {
    /// Somebody said something to it.
    Asked = 0,
    /// It made this call, in the words its tool gives itself.
    Called {
        part: CallPart,
        doing: String,
        kind: Option<ToolKind>,
    } = 1,
    /// It posted the message of this id.
    Posted { part: CallPart, message: String } = 2,
    /// Its turn ended on words it posted nowhere.
    Spoke = 3,
    /// This call came back, with the duck:// links it answered where it writes, each once and under
    /// the id its program runs under now.
    CameBack { call: String, links: Vec<String> } = 4,
    /// This call was refused: these parts of it, or the whole of it where none is named.
    Refused { call: String, parts: Vec<u32> } = 5,
}

/// One act of a turn: the id of the call it was made in, and which of that call's acts it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallPart {
    pub call: String,
    pub nth: u32,
}

/// The frames of one conversation that led to a post, or, with no post named, to where it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stretch {
    pub conversation: u64,
    pub since: Since,
    /// The message id of the post that ends it.
    pub to: Option<String>,
}

/// Where a stretch begins: at an earlier post, by its message id (its frame where the same
/// conversation made it, else the time it was made), at a time in ms, or at a frame.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Since {
    Post(String) = 0,
    Time(u64) = 1,
    Frame(u64) = 2,
}
