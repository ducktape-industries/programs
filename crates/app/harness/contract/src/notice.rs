//! What harness itself tells a conversation, kept as the facts of each kind: work a call started
//! ended, a wait or run over, a work conversation closed, a room's rules, the network's context, the
//! system prompt, the tools, handed text, a tag no one took, work taken back, room for more work,
//! the notes of an encrypted conversation.
use crate::{ContextPiece, ModelKept, Place, Spot, UnderWay};
use ::program::Principal;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_role::{AccountNumber, Standing};

/// One notice of harness's own, by kind.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum HarnessNotice {
    /// A wait the agent made ended, with what its wake said happened.
    WaitOver { wait: u64, what: String },
    /// A wake the agent armed itself ended, with what it said happened.
    WakeOver { wake: u64, what: String },
    /// A booked run ran as the agent: what its target answered, or why it refused.
    Ran {
        entry: u64,
        booked: u64,
        height: u64,
        target: String,
        failed: bool,
        answer: String,
    },
    /// A work conversation this one opened closed, with the topic it set.
    WorkClosed {
        conversation: u64,
        place: Option<Place>,
        height: u64,
        topic: Option<String>,
    },
    /// A chat room's rules as they read now, or none.
    Rules {
        channel: String,
        name: String,
        rules: Option<RoomRules>,
    },
    /// The network's context whole, in frames from before the system prompt carried it.
    Context {
        root: String,
        pieces: Vec<ContextPiece>,
        missing: Vec<MissingEntry>,
    },
    /// What changed in a context told so (`Context`).
    ContextChanged {
        root: String,
        changed: Vec<ContextPiece>,
        removed: Vec<ContextPiece>,
    },
    /// The system prompt changed after it was cached: these hunks apply in its place.
    SystemChanged { hunks: Vec<PromptHunk> },
    /// The system prompt reads again as the one the conversation was sent.
    SystemRestored,
    /// This conversation renews a closed one, whose waits and unanswered messages are here now.
    Renewed { from: u64, height: u64 },
    /// A model change was asked for this conversation.
    ModelChange { from: ModelKept, to: ModelKept },
    /// What a streamed tool call said after its call was answered: a note, its end, or how it was lost.
    Call {
        tool: String,
        call: String,
        about: String,
        said: CallSaid,
    },
    /// A notice too large for the model to take whole, by its kind.
    LeftOut { kind: String, note: String },
    /// Another conversation of the same agent handed this one text.
    Handed {
        from: u64,
        place: Option<Place>,
        height: u64,
        text: String,
    },
    /// The messages that gave the agent its turn and that its turn ended without answering.
    Unanswered { calls: Vec<UnansweredCall> },
    /// A conversation given work ended its turn with nothing left to wake it: the places it was given.
    Resting { given: Vec<String> },
    /// An agent this one tagged is suspended or revoked, so it never heard the message that tagged it.
    NotTaken {
        agent: AccountNumber,
        name: String,
        standing: Standing,
        place: Option<Place>,
        seq: u64,
    },
    /// Work a program gave this conversation is no longer its agent's, by the act of the account by.
    TakenBack {
        place: Option<Place>,
        by: AccountNumber,
    },
    /// Fewer of the agent's conversations are at work than the number its settings file keeps.
    RoomForWork { at_work: u64, keep: u64 },
    /// Waits this conversation kept are over: how each thing they were for stands.
    WaitsGone { left: Vec<String> },
    /// Work a call of this agent started came to its end, in the words of the program that did it.
    WorkEnded {
        of: UnderWay,
        outcome: awaits_role::WorkEnd,
    },
    /// Voices of one message that were still being written down when the agent was asked: what each says.
    WrittenDown { voices: Vec<String> },
    /// The tools changed after they were cached: these are defined anew or differently, and these withdrawn.
    ToolsChanged {
        defined: Vec<ToolOffer>,
        withdrawn: Vec<String>,
    },
    /// A turn a person's message gave had done nothing but post. No conversation is told so any more; it
    /// stands in the frames of those that were.
    OnlyPosted,
    /// Another conversation of its agent posted for a thread that belongs to this one.
    SaidByAnother {
        conversation: u64,
        opened_for: Option<Place>,
        place: Place,
        seq: u64,
        text: String,
    },
    /// What this conversation wrote for a place where another one of its agent's talks was not posted: that
    /// one has the words, and says them there.
    HandedOn { to: Option<u64>, place: Place },
    /// The notes of an encrypted conversation as they stand now, or none where the person cleared them.
    Notes { text: Option<String> },
    /// A person this agent tagged or wrote to directly shows a status, such as that they are away. A
    /// conversation is told each once.
    Status {
        account: AccountNumber,
        name: String,
        status: String,
        place: Option<Place>,
        seq: u64,
    },
}

/// A tool as a model is offered it, its schema as JSON text.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolOffer {
    pub name: String,
    pub description: String,
    pub schema: String,
}

/// A message owed an answer where it was said: its line, who said it and where.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UnansweredCall {
    pub owed: u64,
    pub author: Principal,
    pub name: String,
    pub place: Spot,
    pub seq: Option<u64>,
}

/// A room's rules: the meta's own text, or the file a path in it names.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RoomRules {
    pub path: Option<String>,
    pub text: String,
}

/// An entry section the agent has no entry in, and the file its entry goes in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MissingEntry {
    pub section: String,
    pub file: String,
}

/// Lines the system prompt no longer has and lines it has now; after names the line an addition follows.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PromptHunk {
    pub gone: Vec<String>,
    pub added: Vec<String>,
    pub after: Option<String>,
}

/// What a streamed call said, or how its end was lost.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CallSaid {
    /// A note the call sent while it runs.
    Notes { said: String },
    /// The call's end, as its stream said it.
    Ended { said: String },
    /// The call never started its stream.
    NotStarted { why: String },
    /// The stream broke off before its end.
    BrokeOff { why: String, running_on: String },
    /// The stream closed with no body before its end event.
    ClosedEarly { status: u16, running_on: String },
    /// The service answered without a stream's end.
    EndedUnsaid { status: u16, body: String },
    /// The answer was no HTTP response.
    NotHttp { fault: String },
    /// A harness update replaced the stream it watched.
    Replaced,
    /// Egress no longer holds its stream, and a harness update cut off the run that listened.
    Cut { running_on: String },
    /// Egress no longer holds its stream, and harness never heard its end.
    Missed { running_on: String },
}

/// What stands before the words of a note an agent booked for itself, as the run brings it them.
pub const OWN_NOTE: &str = "Your own note, which nobody else has seen. Do what it says now; what it holds for someone reaches them only once you post it to them.";

/// The kinds of notice that tell the agent what it works by.
const GUIDING: &[&str] = &[
    "rules",
    "context",
    "context-changed",
    "system-changed",
    "system-restored",
    "tools-changed",
];

impl HarnessNotice {
    /// Whether it tells the agent the rules or the tools it works by, and nothing that happened.
    pub fn guides(&self) -> bool {
        let kind = match self {
            HarnessNotice::LeftOut { kind, .. } => kind.as_str(),
            other => other.kind(),
        };
        GUIDING.contains(&kind)
    }

    /// Whether it says how a call goes on or ended, which belongs to the call.
    pub fn is_of_its_call(&self) -> bool {
        match self {
            HarnessNotice::Call { said, .. } => matches!(
                said,
                CallSaid::Notes { .. } | CallSaid::Ended { .. } | CallSaid::Replaced
            ),
            HarnessNotice::LeftOut { kind, note } => {
                kind == "call" && note == crate::SAID_PRIVATELY
            }
            _ => false,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            HarnessNotice::WaitOver { .. } => "wait-over",
            HarnessNotice::WakeOver { .. } => "wake-over",
            HarnessNotice::Ran { .. } => "run",
            HarnessNotice::WorkClosed { .. } => "work-closed",
            HarnessNotice::Rules { .. } => "rules",
            HarnessNotice::Context { .. } => "context",
            HarnessNotice::ContextChanged { .. } => "context-changed",
            HarnessNotice::SystemChanged { .. } => "system-changed",
            HarnessNotice::SystemRestored => "system-restored",
            HarnessNotice::Renewed { .. } => "renewed",
            HarnessNotice::ModelChange { .. } => "model-change",
            HarnessNotice::Call { .. } => "call",
            HarnessNotice::LeftOut { .. } => "left-out",
            HarnessNotice::Handed { .. } => "handed",
            HarnessNotice::Unanswered { .. } => "unanswered",
            HarnessNotice::Resting { .. } => "resting",
            HarnessNotice::NotTaken { .. } => "not-taken",
            HarnessNotice::TakenBack { .. } => "taken-back",
            HarnessNotice::RoomForWork { .. } => "room-for-work",
            HarnessNotice::WaitsGone { .. } => "waits-gone",
            HarnessNotice::WorkEnded { .. } => "work-ended",
            HarnessNotice::WrittenDown { .. } => "written-down",
            HarnessNotice::ToolsChanged { .. } => "tools-changed",
            HarnessNotice::OnlyPosted => "only-posted",
            HarnessNotice::SaidByAnother { .. } => "said-by-another",
            HarnessNotice::HandedOn { .. } => "handed-on",
            HarnessNotice::Notes { .. } => "notes",
            HarnessNotice::Status { .. } => "status",
        }
    }

    pub fn left_out(self, note: String) -> HarnessNotice {
        let kind = match &self {
            HarnessNotice::LeftOut { kind, .. } => kind.clone(),
            other => other.kind().to_owned(),
        };
        HarnessNotice::LeftOut { kind, note }
    }
}
