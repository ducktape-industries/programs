use crate::{AskedIn, CallState, PageResponse, Place};
use abi::open::Later;
pub use agents_trait::{ActivityState, ToolKind};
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
pub struct ActivityTool {
    pub id: String,
    pub name: String,
    pub state: CallState,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostedWork {
    pub activity: Activity,
    pub message: Option<String>,
    pub posting: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mark {
    pub conversation: u64,
    pub agent: u64,
    pub place: Place,
    pub state: ActivityState,
}

/// One tool an agent gets on its next model call, and the kind of act a call of it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolOf {
    pub name: String,
    pub kind: Option<ToolKind>,
}

/// What one conversation works on, as `AtWork` and `WorkOf` answer it: whose it is, the place it is bound to, the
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

/// What a conversation's turn has come to: how many tools it called, and what the last does.
/// `is_on_its_way`: the agent works on a computer of its own, which has not taken the turn yet, and
/// `computer` is what that one is called, where no other may take it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TurnNow {
    pub conversation: u64,
    pub tools: u64,
    pub latest: String,
    pub kind: Option<ToolKind>,
    pub icon: Later<Option<String>>,
    pub is_on_its_way: Later<bool>,
    pub computer: Later<Option<String>>,
}

impl From<TurnNow> for agents_trait::Turn {
    fn from(turn: TurnNow) -> agents_trait::Turn {
        agents_trait::Turn {
            tools: turn.tools,
            latest: turn.latest,
            kind: turn.kind,
            icon: turn.icon.0,
            is_on_its_way: turn.is_on_its_way.0,
            computer: turn.computer.0,
        }
    }
}

/// A conversation whose ask of its model no account of that provider answers.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ProviderWait {
    pub conversation: u64,
    pub provider: String,
}

/// How much a reader holds of the post a conversation is writing.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct DraftHeld {
    pub conversation: u64,
    pub message: Option<String>,
    pub bytes: u64,
}

/// The post a conversation is writing: its text from byte `from` on, and the message it will be.
/// `may_give_way`: the text is what its agent's turn would end on, and the turn goes on, so others may yet
/// take its place under a message of their own. It is said by its agent only once it may not.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Draft {
    pub conversation: u64,
    pub place: Place,
    pub message: String,
    pub from: u64,
    pub text: String,
    pub may_give_way: Later<bool>,
}

impl Draft {
    /// What a reader lacks of a post whose text so far is `whole`.
    pub fn past(held: &DraftHeld, place: Place, message: String, whole: &str) -> Draft {
        let is_held = held.message.as_ref() == Some(&message);
        let kept = usize::try_from(held.bytes).ok().filter(|_| is_held);
        let kept = kept.filter(|bytes| whole.is_char_boundary(*bytes));
        let from = kept.unwrap_or(0);
        Draft {
            conversation: held.conversation,
            place,
            message,
            from: from as u64,
            text: whole[from..].to_owned(),
            may_give_way: Later(false),
        }
    }
}
