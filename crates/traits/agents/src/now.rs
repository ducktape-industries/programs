//! What a conversation does now, step by step: how its turn goes and the post it writes, for whoever
//! shows those words before the message stands.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use resource_trait::Address;

use crate::{LiveFeed, ToolKind};

/// A conversation somebody follows.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Followed {
    pub conversation: u64,
    /// Whether its reply is heard as it forms.
    pub hears: bool,
    /// Each post it writes that is shown already; none where its words are not shown at all.
    pub shows: Option<Vec<PostHeld>>,
}

impl Followed {
    /// One followed for how its turn goes, and for none of its words.
    pub fn by_its_turn(conversation: u64) -> Followed {
        Followed {
            conversation,
            hears: false,
            shows: None,
        }
    }

    /// One whose reply is heard as it forms.
    pub fn heard(conversation: u64) -> Followed {
        Followed {
            hears: true,
            ..Followed::by_its_turn(conversation)
        }
    }
}

/// A post by the message it becomes, how much of its text is held, and the feed it was heard at. One
/// nobody heard has none.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostHeld {
    pub message: String,
    pub bytes: u64,
    pub heard: Option<LiveFeed>,
}

abi::words! {
    pub enum ActivityState {
        /// Its model is asked.
        Preparing = 0,
        /// It writes a post.
        Answering = 1,
        /// Tools it called run.
        Tools = 2,
        /// It waits for work one of its calls started.
        Waiting = 3,
        /// Its model is asked again after an ask that failed.
        Retrying = 4,
        /// It stopped on a failure nothing retries.
        Stopped = 5,
        /// It holds what was said here while its turn runs elsewhere.
        Held = 6,
    }
}

/// What a conversation does now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Now {
    pub conversation: u64,
    /// None where it rests with nothing left to do: one that stopped, or has its model asked again
    /// later, says so. Whether it writes a post is `writes_at`'s to say.
    pub does: Option<ActivityState>,
    /// When it last moved, in ms; none before anything was said in it.
    pub moved: Option<u64>,
    /// None before its first tool.
    pub turn: Option<Turn>,
    /// The provider it asks and none of whose accounts has taken that.
    pub unanswered: Option<String>,
    /// Where the post it writes goes.
    pub writes_at: Option<Address>,
    /// Where its reply is heard as it forms, for one that is heard. What is heard is only for eyes.
    pub feed: Option<LiveFeed>,
    /// The post it writes, for one whose words are shown.
    pub draft: Option<Draft>,
    /// What became of each post shown, in the order asked.
    pub fates: Vec<PostFate>,
}

impl Now {
    /// One that does `does` and nothing more: a view's test says the rest of it.
    pub fn of(conversation: u64, does: ActivityState) -> Now {
        Now {
            conversation,
            does: Some(does),
            moved: None,
            turn: None,
            unanswered: None,
            writes_at: None,
            feed: None,
            draft: None,
            fates: Vec::new(),
        }
    }
}

/// What a turn has come to: how many tools it called, and what the last does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Turn {
    pub tools: u64,
    pub latest: String,
    pub kind: Option<ToolKind>,
    pub icon: Option<String>,
    /// The agent works on a computer of its own, which has not taken the turn yet.
    pub is_on_its_way: bool,
    /// What that computer is called, where no other may take the turn.
    pub computer: Option<String>,
}

/// The post a conversation writes now: its text from byte `from` on, past what the reader holds, and
/// the message it will be.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Draft {
    pub at: Address,
    pub message: String,
    pub from: u64,
    pub text: String,
    /// Whether other words of its agent, under a message of their own, may yet take its place there.
    pub may_give_way: bool,
}

abi::words! {
    /// The last three become no message for good.
    pub enum PostFate {
        /// It may still become its message, or stands until other words of its agent take its place.
        Forms = 0,
        /// It is its message, which the program that keeps it may answer later than this.
        Posted = 1,
        Failed = 2,
        Withdrawn = 3,
        /// The reply that said it ended without it, or other words took its place.
        BrokeOff = 4,
    }
}
