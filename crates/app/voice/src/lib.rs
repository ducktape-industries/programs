//! The `voice` program: a person talks to an agent through a full-duplex voice model. It opens each
//! session by relaying the app's WebRTC offer to the model's egress service, and rings a person an
//! agent calls back; the audio goes between the app and the model, never through blocks.
mod examples;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use program::Voice;

use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use store::{PageRequest, PageResponse};

use crate::rules::{BILLED_TOTAL, BUDGET, CONFIG, OPENERS, RINGS, RUNG, SESSIONS, SETUP};

pub const PROGRAM: &str = "ducktape-industries/voice";

pub const RING_BLOCKS: u64 = 45;

pub const CREATE_SESSION_PATH: &str = "/v1/live/sessions";

pub const CLIENT_EVENTS: &[&str] = &[
    "session.commentary.append",
    "session.thinking.append",
    "session.input_audio.mute",
    "session.input_audio.unmute",
    "session.close",
];

pub const SERVER_EVENTS: &[&str] = &[
    "session.started",
    "session.closed",
    "session.delegation.created",
    "session.input_transcript.delta",
    "session.output_transcript.delta",
    "session.commentary.appended",
    "session.thinking.appended",
    "session.input_audio.muted",
    "session.input_audio.unmuted",
    "session.usage.updated",
    "error",
];

/// `init`'s params: the service sessions are created through, the keys' owner, the first setup.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub service: String,
    pub owner: AccountNumber,
    pub setup: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Voice sessions with a full-duplex voice model whose backend is an agent: open relays the app's WebRTC offer to the model's egress service and keeps the answer; ring calls a person back."
)]
pub enum Op {
    #[tool_op(description = "Open a voice session under an id you choose: the program sends your WebRTC offer, with its own setup and the data-channel events it allows, to the service, and keeps the answer or the refusal in the session's row. room is the chat place the session talks in, with the account it talks to there, who may close it too. answers names the ring this session answers, which must ring you. The owner, or an account SetOpeners names; anyone while the owner names no openers.", example = crate::examples::open)]
    Open {
        session: String,
        room: String,
        with: AccountNumber,
        offer: String,
        answers: Option<String>,
    },
    #[tool_op(description = "Mark a session closed: the app ends its call when it reads it. The person who opened it, or the account it talks with (an agent ending the call the person asked it to end).", example = crate::examples::close)]
    Close { session: String },
    #[tool_op(description = "Ring a person under an id you choose: their app rings with reason until they answer it (opening a session that names the ring) or decline it, for RING_BLOCKS blocks, after which the program's own scheduled Expire marks it run out. room is the chat place the call talks in. Anyone.", example = crate::examples::ring)]
    Ring {
        ring: String,
        to: AccountNumber,
        room: String,
        reason: String,
    },
    #[tool_op(description = "Decline a ring that rings you. The person rung.", example = crate::examples::decline)]
    Decline { ring: String },
    #[tool_op(description = "Replace the session setup: a JSON object the service takes as the session's config (model, instructions, voice, delegation); the program sets client itself. The owner alone.", example = crate::examples::set_setup)]
    SetSetup { setup: String },
    #[tool_op(description = "Mark a ring still unanswered RING_BLOCKS after it rang as run out. This program's own scheduled run alone, which Ring books.", example = crate::examples::expire)]
    Expire { ring: String },
    #[tool_op(description = "Record a session's billed audio seconds as the service last reported them (its cumulative usage), replacing what was recorded for it before; the program keeps the total over every session. The person who opened it.", example = crate::examples::bill)]
    Bill { session: String, seconds: u64 },
    #[tool_op(description = "Set the budget, in cents, that spending is shown against (what the owner put on the service's account), or clear it with null. The owner alone.", example = crate::examples::set_budget)]
    SetBudget { cents: Option<u64> },
    #[tool_op(description = "Name the accounts, beside the owner, that may open a session, replacing the list; an empty list leaves the owner alone. The owner alone.", example = crate::examples::set_openers)]
    SetOpeners { accounts: Vec<AccountNumber> },
}

/// Where a session stands: waiting on the service, open, refused with its words, or closed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    Connecting,
    Open { live: String, answer: String },
    Refused { reason: String },
    Closed { at: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Session {
    pub by: AccountNumber,
    pub room: String,
    pub with: AccountNumber,
    pub answers: Option<String>,
    pub opened: u64,
    pub standing: Standing,
}

/// What sessions have been billed: the budget's owner, the budget in cents, and the billed audio seconds over every session.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spending {
    pub owner: AccountNumber,
    pub budget_cents: Option<u64>,
    pub billed_seconds: u64,
}

/// A ring's answer: a session opened for it, declined, or run out unanswered.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Answer {
    Session(String),
    Declined,
    RanOut,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ring {
    pub by: AccountNumber,
    pub to: AccountNumber,
    pub room: String,
    pub reason: String,
    pub at: u64,
    pub answer: Option<Answer>,
}

impl Ring {
    pub fn rings(&self) -> bool {
        self.answer.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub id: String,
    pub ring: Ring,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Voice)]
pub enum Query {
    #[ask(Reply::Session(Option<Session>))]
    #[reads(SESSIONS)]
    #[tool_query(description = "One session: who opened it, its room, the ring it answers, when, and its standing (connecting, open with the service's session id and answer, refused with why, or closed); or null.", example = crate::examples::session)]
    Session { id: String },
    #[ask(Reply::Ring(Option<Ring>))]
    #[reads(RINGS)]
    #[tool_query(description = "One ring: who rang whom, its room and reason, when, and its answer; or null.", example = crate::examples::ring_of)]
    Ring { id: String },
    #[ask(Reply::Rings(PageResponse<Listed>))]
    #[reads(RINGS, RUNG)]
    #[tool_query(description = "The rings ringing an account now, oldest first, a page at a time: next resumes after the page.", example = crate::examples::ringing)]
    Ringing {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Setup(String))]
    #[reads(SETUP)]
    #[tool_query(description = "The session setup the program sends with each offer, before it sets client.", example = crate::examples::setup)]
    Setup,
    #[ask(Reply::Spending(Spending))]
    #[reads(CONFIG, BUDGET, BILLED_TOTAL)]
    #[tool_query(description = "The budget's owner, the budget in cents (null when unset), and the billed audio seconds recorded over every session.", example = crate::examples::spending)]
    Spending,
    #[ask(Reply::Openers(Option<Vec<AccountNumber>>))]
    #[reads(OPENERS)]
    #[tool_query(description = "The accounts beside the owner that may open a session, or null while the owner names none and anyone may.", example = crate::examples::openers)]
    Openers,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Session(Option<Session>),
    Ring(Option<Ring>),
    Rings(PageResponse<Listed>),
    Setup(String),
    Spending(Spending),
    Openers(Option<Vec<AccountNumber>>),
}

pub fn seconds(time_ms: u64) -> u64 {
    time_ms / 1000
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Open { session, room, .. } => (
            format!("Open voice session {session}"),
            vec![field("room", Value::text(room))],
        ),
        Op::Close { session } => (format!("Close voice session {session}"), Vec::new()),
        Op::Ring { to, reason, .. } => (
            format!("Ring account {to}"),
            vec![field("reason", Value::text(reason))],
        ),
        Op::Decline { ring } => (format!("Decline ring {ring}"), Vec::new()),
        Op::SetSetup { setup } => (
            "Replace the voice session setup".to_owned(),
            vec![field("setup", Value::count(setup.len() as u64))],
        ),
        Op::Expire { ring } => (format!("Ring {ring} runs out"), Vec::new()),
        Op::Bill { session, seconds } => (
            format!("Bill voice session {session}"),
            vec![field("seconds", Value::count(*seconds))],
        ),
        Op::SetBudget { cents } => (
            "Set the voice budget".to_owned(),
            vec![field("cents", Value::count(cents.unwrap_or_default()))],
        ),
        Op::SetOpeners { accounts } => (
            "Set who may open a voice session".to_owned(),
            vec![field("accounts", Value::count(accounts.len() as u64))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Open",
            "Close",
            "Ring",
            "Decline",
            "SetSetup",
            "Expire",
            "Bill",
            "SetBudget",
            "SetOpeners"
        ]
    );
}
