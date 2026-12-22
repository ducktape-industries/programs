use crate::{CallState, PageResponse, Place};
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
