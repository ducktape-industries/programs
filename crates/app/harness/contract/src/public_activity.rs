use crate::{AskedIn, CallState, PageResponse, Place};
use abi::open::Later;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Activity {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
    pub text: String,
    pub tools: PageResponse<ActivityTool>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum ActivityState {
    Preparing,
    Answering,
    Tools,
    Waiting,
    Retrying,
    Stopped,
    Held,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ActivityTool {
    pub id: String,
    pub name: String,
    pub state: CallState,
}

/// One conversation's `TurnSoFar`, as `WorkingTurns` answers it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WorkingTurn {
    pub conversation: u64,
    pub tools: u64,
    pub latest: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostedWork {
    pub activity: Activity,
    pub message: Option<String>,
    pub posting: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Working {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mark {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
}

impl From<Working> for Mark {
    fn from(working: Working) -> Mark {
        let Working {
            conversation,
            agent,
            place,
            state,
            text: _,
        } = working;
        Mark {
            conversation,
            agent,
            place,
            state,
        }
    }
}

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

/// One tool an agent gets on its next model call, and the kind of act a call of it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolOf {
    pub name: String,
    pub kind: Option<ToolKind>,
}

/// One conversation's current turn, as `TurnsNow` answers it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TurnNow {
    pub conversation: u64,
    pub tools: u64,
    pub latest: String,
    pub kind: Option<ToolKind>,
    pub icon: Later<Option<String>>,
}

/// One conversation at work now, as `AtWork` answers it: whose it is, the place it is bound to, the
/// topic its agent set and the message that last asked it for something.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WorkNow {
    pub conversation: u64,
    pub agent: u64,
    pub place: Option<Place>,
    pub topic: Option<String>,
    pub asked: Option<AskedIn>,
}

/// How many of its conversations an agent keeps at work, how many have work in hand now, and which
/// one was told there is room for more.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptAtWork {
    pub keep: Option<u64>,
    pub at_work: u64,
    pub told: Option<ToldOfRoom>,
}

/// The conversation told there is room for more work, and the block it was told at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToldOfRoom {
    pub conversation: u64,
    pub height: u64,
}

/// How much a reader holds of the post a conversation is writing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DraftHeld {
    pub conversation: u64,
    pub message: Option<String>,
    pub bytes: u64,
}

/// The post a conversation is writing: its text from byte `from` on, and the message it will be.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Draft {
    pub conversation: u64,
    pub place: Place,
    pub message: String,
    pub from: u64,
    pub text: String,
}
