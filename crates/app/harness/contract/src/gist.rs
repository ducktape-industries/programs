//! What a conversation's frames come to for whoever follows its work: what was said to it and by
//! it, and each call it made in the tool's own words, without what the call took or answered.
use crate::{HarnessNotice, HeardWhy, Named, Place, Principal, Spot, ToolKind};
use abi::open::{Later, Open};
pub use agents_trait::Since;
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
        with: Later<PostedWith>,
    },
    /// Its turn ended here: it called nothing that brings an answer back. The words are the ones it
    /// ended on, where it called nothing.
    Ended {
        text: Option<String>,
        /// Names of sources cited in those words, in order, each once. Not the provider's private references.
        sources: Later<Vec<String>>,
    },
    /// This call came back, with the duck:// links it answered where it writes, each once and under
    /// the id its program runs under now, and which parts of it say that what they ran ended badly.
    CameBack {
        call: String,
        links: Vec<String>,
        /// Each by its part number and the reason (at most 1,000 characters), never the full result by default.
        ended_badly: Later<Vec<(u32, String)>>,
    },
    /// This call was refused: these parts of it, or the whole of it where none is named.
    Refused { call: String, parts: Vec<u32> },
    /// The preceding call reacted to a message with this emoji. With none it explicitly marked an
    /// obligation answered. A reaction alone never settles one.
    Nodded {
        part: GistPart,
        emoji: Option<String>,
    },
    /// This reached it, which nobody said: work it had started ended, a run it booked ran, harness
    /// reminded it. The end of a call is told as `CameBack`, and of the rules and tools it works by
    /// nothing is told.
    Noticed { notice: HarnessNotice },
    /// The same, kept as these words alone.
    Noted { text: String },
    /// What it had heard and done until here was summed up, and it goes on from that.
    SummedUp,
    /// The call just told tried to answer a message, but was refused. It marks the same place
    /// in the turn as the post or nod it tried, without saying that it reached anyone.
    Unsent { part: GistPart },
}

/// What a reader knows a citation by, without the provider's reference or its copy of the words.
pub fn sources<'a>(citations: impl IntoIterator<Item = &'a String>) -> Vec<String> {
    let mut sources = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for citation in citations {
        let citation: serde_json::Value = serde_json::from_str(citation).unwrap_or_default();
        let mut names = ["title", "document_title", "url"].iter();
        let named = names.find_map(|key| citation[*key].as_str().filter(|name| !name.is_empty()));
        if let Some(named) = named.filter(|named| seen.insert(named.to_string())) {
            sources.push(named.to_owned());
        }
    }
    sources
}

impl GistTold {
    /// What a turn ended on. Words beside calls that leave the model are not its closing words.
    pub fn end_of(said: &[crate::Said]) -> Self {
        let mut words = String::new();
        let mut from = Vec::new();
        for piece in said {
            match piece {
                crate::Said::Text(text) => words.push_str(text),
                crate::Said::Cited { text, citations } => {
                    words.push_str(text);
                    from.extend(citations.iter());
                }
                crate::Said::ToolUse { .. } => {
                    return Self::Ended {
                        text: None,
                        sources: Later::default(),
                    };
                }
                _ => {}
            }
        }
        let text = (!words.trim().is_empty()).then_some(words);
        let sources = text.as_ref().map(|_| sources(from)).unwrap_or_default();
        Self::Ended {
            text,
            sources: Later(sources),
        }
    }
}

/// What makes a frame one of `Moments`: that somebody said something to it, that it posted, or nodded, that
/// a write of it answered duck:// links, that a call of it was refused or a command of it ended badly, that
/// its turn ended on words said nowhere else, or that something reached it which nobody said, a call
/// harness never made among it.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum MomentKind {
    Asked,
    Posted,
    Made,
    Refused,
    Ended,
    News,
}

impl MomentKind {
    pub const EVERY: [MomentKind; 6] = [
        MomentKind::Asked,
        MomentKind::Posted,
        MomentKind::Made,
        MomentKind::Refused,
        MomentKind::Ended,
        MomentKind::News,
    ];
}

/// One frame a person follows a conversation by: what is told of it, of the kinds asked for alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Moment {
    pub seq: u64,
    pub time: u64,
    pub told: Vec<Open<GistTold>>,
    /// The calls of it that were refused or ended badly, which `told` says apart.
    pub refused: Vec<RefusedCall>,
    /// What it did from here to the next moment of the kinds asked for, or until now where this is the
    /// newest: in this frame after what is told of it, in those between, and in the next one before what
    /// is told of that. None while harness has still to note it.
    pub work: Later<Option<Open<Work>>>,
    /// Whether it was in the middle of a turn as this frame came.
    pub came_at_work: Later<bool>,
}

/// What a conversation did over a stretch of its frames: how many calls of each kind, those of a
/// `gather` one by one, what it thought in words or wrote beside its calls for nobody, and what of it went
/// wrong. What the stretch lies between, its posts among it, is counted in none.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Work {
    pub runs: u64,
    pub writes: u64,
    pub looks: u64,
    pub others: u64,
    pub thoughts: u64,
    /// The calls that answered with a refusal.
    pub refused: u64,
    /// The commands and runs that ended badly, 0 to a reader who may not read all the conversation did.
    pub failed: u64,
    /// How often the rules or the tools it works by were told to it anew.
    pub guided: u64,
    /// When the last of it was done, in ms, 0 where that was as it began.
    pub until: u64,
}

impl Work {
    pub fn is_none(&self) -> bool {
        let done = Work { until: 0, ..*self };
        done == Work::default()
    }
}

/// A call of a moment that went wrong: its tool, what it did in that tool's words, and why it was
/// refused, or the last of what it wrote where it ended badly.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RefusedCall {
    pub part: GistPart,
    pub tool: String,
    pub doing: String,
    pub kind: Option<ToolKind>,
    pub why: String,
}

/// How far a conversation had come by a time: its steps by then, and the last frame by then that took
/// one, 0 before the first. The steps between two times lie in the frames after the one and up to the
/// other.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct StepsBy {
    pub steps: u64,
    pub frame: u64,
}

/// An answer harness gives of a conversation once it has noted every frame of it. Some kept before it
/// noted any may still wait for its walk, and until then it says `NotYet`, so that no answer leaves out
/// what it does not say.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WhenNoted<T> {
    NotYet,
    Noted(T),
}

/// The frames of one conversation that led to a post, or, with no post named, to where it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stretch {
    pub thread: u64,
    pub since: Since,
    /// The message id of the post that ends it.
    pub to: Option<String>,
}

/// Who said what to it, and where. `answered_at` is every place where it may answer this,
/// none where no answer is owed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub by: Principal,
    pub name: Option<String>,
    pub at: Option<Spot>,
    pub text: String,
    pub answered_at: Vec<Place>,
    /// None for what was heard before harness kept this.
    pub heard: Later<Option<Box<HeardAs>>>,
}

/// Why a message reached it, which message it is there, the message it names, and the line of `Owed`
/// it stood on.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct HeardAs {
    pub why: HeardWhy,
    pub seq: Option<u64>,
    pub thread: Option<u64>,
    pub names: Option<Named>,
    pub owed: Option<u64>,
    /// Only for readers of the question. None while open or when its end was not recorded.
    pub settled: Later<Option<Settlement>>,
}

/// How an obligation ended, at the step that actually released it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Settlement {
    Replied { time: u64 },
    Marked,
    Unanswered,
    Withdrawn,
}

/// The names on the files and the specific questions the sender said this post answers.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PostedWith {
    pub files: Vec<String>,
    pub owed: Vec<u64>,
}

impl PostedWith {
    pub fn of(input: &serde_json::Value) -> Self {
        let attached = input["attachments"].as_array().into_iter().flatten();
        let paths = attached.filter_map(|item| item["path"].as_str());
        let files = paths
            .filter_map(|path| path.rsplit('/').next())
            .map(str::to_owned)
            .collect();
        let owed = input["owed"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(serde_json::Value::as_u64)
            .collect();
        Self { files, owed }
    }
}

/// One call of a turn: its id, and which of a `gather`'s calls it is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct GistPart {
    pub call: String,
    pub nth: u32,
}
