//! The `speech` program, the speech extension's chain side: a person talks to an agent through a
//! full-duplex voice model. Open hands the app's sealed WebRTC offer to a node its owner names, whose
//! placement opens the session and seals its answer to the app; Ring calls a person back.
mod examples;
mod program;
mod rules;
#[cfg(test)]
mod tests;
pub mod told;
pub mod words;

pub use program::Speech;

use ::program::AccountNumber;
use abi::role::halo::http;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use halo_queue::Row;
use serde_json::{Value, json};
pub use store::{PageRequest, PageResponse};

use crate::rules::{BILLED_TOTAL, BUDGET, CONFIG, OPENERS, RINGS, RUNG, SERVING, SESSIONS, SETUP};

pub const PROGRAM: &str = "ducktape-industries/speech";

pub const SEALED: &[u8] = b"age-encryption.org/v1\n";

pub const RECIPIENT: usize = 32;

pub const RING_BLOCKS: u64 = 45;

pub const CREATE_SESSION_PATH: &str = "/v1/live/sessions";

pub const CLIENT_EVENTS: &[&str] = &[
    "session.instructions.append",
    "session.commentary.append",
    "session.thinking.append",
    "session.input_audio.mute",
    "session.input_audio.unmute",
    "session.close",
    "response.item.create",
    "response.create",
];

pub const SERVER_EVENTS: &[&str] = &[
    "session.started",
    "session.closed",
    "session.delegation.created",
    "session.input_transcript.delta",
    "session.output_transcript.delta",
    "session.instructions.appended",
    "session.commentary.appended",
    "session.thinking.appended",
    "session.input_audio.muted",
    "session.input_audio.unmuted",
    "session.usage.updated",
    "error",
];

pub const FIRST_SETUP: &str = include_str!("first_setup.json");

pub const AGENT: &str = "{agent}";

pub const HANG_UP: &str = "hang_up";

pub const RESPONSE_EVENTS: &[&str] = &["response.output_item.done"];

/// `init`'s params: the service's name, the keys' owner, and a setup of the network's own, or empty for `FIRST_SETUP`.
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
    "Lets a person talk with an agent by voice, live. Voice sessions with a full-duplex voice model whose backend is an agent: open hands the app's WebRTC offer, sealed to a node the owner names, to that node's placement, which opens the session and seals its answer to the app; ring calls a person back."
)]
pub enum Op {
    #[tool_op(description = "Open a voice session under an id you choose: offer is your WebRTC offer sealed to node, one Serving names, for this program; the node opens it, creates the session with the setup the program holds, naming the agent it talks with, and the program's data-channel events, and the session's row keeps its answer sealed to to (a 32-byte X25519 key of yours) or the refusal. room is the chat place the session talks in, with the account it talks to there, who may close it too. answers names the ring this session answers, which must ring you. The owner, or an account SetOpeners names; anyone while the owner names no openers.", example = crate::examples::open)]
    Open {
        session: String,
        room: String,
        with: AccountNumber,
        node: Vec<u8>,
        offer: Vec<u8>,
        to: Vec<u8>,
        answers: Option<String>,
    },
    #[tool_op(description = "Mark a session closed: the app ends its call when it reads it. The person who opened it, or the account it talks with (an agent ending the call the person asked it to end).", example = crate::examples::close)]
    Close { session: String },
    #[tool_op(description = "Ring a person under an id you choose, with no /: their app rings with reason until they answer it (opening a session that names the ring) or decline it, for RING_BLOCKS blocks, after which the program's own scheduled Expire marks it run out. room is the chat place the call talks in. Anyone.", example = crate::examples::ring)]
    Ring {
        ring: String,
        to: AccountNumber,
        room: String,
        reason: String,
    },
    #[tool_op(description = "Decline a ring that rings you. The person rung.", example = crate::examples::decline)]
    Decline { ring: String },
    #[tool_op(description = "Replace the session setup: a JSON object the service takes as the session's config (model, instructions, voice, delegation); the program sets client itself, and writes the name of the agent a session talks with wherever a text says {agent}. A function the setup declares hands the agent an ask, with question, intent and opinion, and one named hang_up ends the call. The owner alone.", example = crate::examples::set_setup)]
    SetSetup { setup: String },
    #[tool_op(description = "Mark a ring still unanswered RING_BLOCKS after it rang as run out. This program's own scheduled run alone, which Ring books.", example = crate::examples::expire)]
    Expire { ring: String },
    #[tool_op(description = "Record a session's billed audio seconds as the service last reported them (its cumulative usage), replacing what was recorded for it before; the program keeps the total over every session. The person who opened it.", example = crate::examples::bill)]
    Bill { session: String, seconds: u64 },
    #[tool_op(description = "Set the budget, in cents, that spending is shown against (what the owner put on the service's account), or clear it with null. The owner alone.", example = crate::examples::set_budget)]
    SetBudget { cents: Option<u64> },
    #[tool_op(description = "Name the accounts, beside the owner, that may open a session, replacing the list; an empty list leaves the owner alone. The owner alone.", example = crate::examples::set_openers)]
    SetOpeners { accounts: Vec<AccountNumber> },
    #[tool_op(description = "Name a node that opens sessions, with the url sessions are created at and the service's key sealed to that node for this program, replacing what it had; null names it no more. The owner alone.", example = crate::examples::serve)]
    Serve {
        node: Vec<u8>,
        endpoint: Option<Endpoint>,
    },
    #[tool_op(description = "This program's own call from Open alone: hands a session's ask to the node, whose answer answers Open.", example = crate::examples::relay)]
    Relay { node: Vec<u8>, asked: Asked },
    #[tool_op(description = "The node a session's ask was handed to answers it with the session it created, or fails it.", example = crate::examples::answer)]
    Answer { id: u64, answer: halo_queue::Answer },
    #[tool_op(description = "This program's own scheduled run alone: an ask its node left unanswered for its whole wait lapses, refusing the session.", example = crate::examples::lapse)]
    Lapse { id: u64 },
    #[tool_op(description = "Register with conversations the name speech answers for a ring (kind ring, id the ring's), which a reader of the rung person's notices shows, as speech's init does on a new network. Anyone may; sending it again changes nothing.", example = crate::examples::discuss)]
    Discuss,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Endpoint {
    pub url: String,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Served {
    pub node: Vec<u8>,
    pub endpoint: Endpoint,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asked {
    pub id: String,
    pub setup: String,
    pub offer: Vec<u8>,
    pub to: Vec<u8>,
    pub endpoint: Endpoint,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Created {
    pub live: String,
    pub sealed: Vec<u8>,
}

/// Where a session stands: waiting on the service, open, refused with its words, or closed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    Connecting,
    Open { live: String, answer: String },
    Refused { reason: String },
    Closed { at: u64 },
    Answered { live: String, sealed: Vec<u8> },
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
pub enum RingAnswer {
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
    pub answer: Option<RingAnswer>,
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
#[ask(Speech)]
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
    #[ask(Reply::Serving(PageResponse<Served>))]
    #[reads(SERVING)]
    #[tool_query(description = "The nodes that open sessions, each with the url it creates them at and the key sealed to it, a page at a time: an offer is sealed to one of them.", example = crate::examples::serving)]
    Serving { page: PageRequest },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The session asks handed to a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[reads(RINGS)]
    #[tool_query(description = "The plain-text label of each speech link path a reader shows, a page at a time: a ring's link (<room>/<ring>) reads as its reason.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Discussable(Option<conversations::Access>))]
    #[tool_query(description = "For conversations: always null, since nothing of speech's is a place people post at.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<conversations::Label>))]
    #[reads(RINGS)]
    #[tool_query(description = "For conversations: a ring that rings (kind ring, id the ring's) as a notice names it, its reason, and its link path, [<room>, <ring>]; null once it was answered, declined or ran out.", example = crate::examples::label)]
    Label { kind: String, id: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Session(Option<Session>),
    Ring(Option<Ring>),
    Rings(PageResponse<Listed>),
    Setup(String),
    Spending(Spending),
    Openers(Option<Vec<AccountNumber>>),
    Serving(PageResponse<Served>),
    Pending(PageResponse<Row>),
    LinkPreviews(::store::labels::Labels),
    Discussable(Option<conversations::Access>),
    Label(Option<conversations::Label>),
}

pub fn body(setup: &str, offer: &str) -> Result<Vec<u8>, String> {
    let session: Value = serde_json::from_str(setup)
        .map_err(|error| format!("the session setup is not JSON: {error}"))?;
    let body = json!({
        "session": session,
        "transport": { "type": "webrtc", "sdp": offer },
    });
    serde_json::to_vec(&body).map_err(|error| error.to_string())
}

pub fn created(response: &http::Response) -> Result<(String, String), String> {
    let parsed: Option<Value> = serde_json::from_slice(&response.body).ok();
    let succeeded = (200..300).contains(&response.status);
    if !succeeded {
        let message = parsed
            .as_ref()
            .and_then(|body| body["error"]["message"].as_str())
            .map(str::to_owned)
            .unwrap_or_else(|| String::from_utf8_lossy(&response.body).into_owned());
        return Err(format!(
            "the service answered {}: {message}",
            response.status
        ));
    }
    let body = parsed.ok_or("the service answered a body that is not JSON")?;
    let live = body["session"]["id"].as_str();
    let answer = body["transport"]["sdp"].as_str();
    match (live, answer) {
        (Some(live), Some(answer)) => Ok((live.to_owned(), answer.to_owned())),
        _ => Err("the service answered no session id and answer sdp".to_owned()),
    }
}

pub fn seconds(time_ms: u64) -> u64 {
    time_ms / 1000
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Open { session, room, .. } => (
            format!("Open speech session {session}"),
            vec![field("room", Value::text(room))],
        ),
        Op::Close { session } => (format!("Close speech session {session}"), Vec::new()),
        Op::Ring { to, reason, .. } => (
            format!("Ring account {to}"),
            vec![field("reason", Value::text(reason))],
        ),
        Op::Decline { ring } => (format!("Decline ring {ring}"), Vec::new()),
        Op::SetSetup { setup } => (
            "Replace the speech session setup".to_owned(),
            vec![field("setup", Value::count(setup.len() as u64))],
        ),
        Op::Expire { ring } => (format!("Ring {ring} runs out"), Vec::new()),
        Op::Bill { session, seconds } => (
            format!("Bill speech session {session}"),
            vec![field("seconds", Value::count(*seconds))],
        ),
        Op::SetBudget { cents } => (
            "Set the speech budget".to_owned(),
            vec![field("cents", Value::count(cents.unwrap_or_default()))],
        ),
        Op::SetOpeners { accounts } => (
            "Set who may open a speech session".to_owned(),
            vec![field("accounts", Value::count(accounts.len() as u64))],
        ),
        Op::Serve { node, endpoint } => (
            match endpoint {
                Some(_) => "Name a node that opens speech sessions".to_owned(),
                None => "Name a node no more for speech sessions".to_owned(),
            },
            vec![field("node", Value::Hash(node.clone()))],
        ),
        Op::Relay { asked, .. } => (
            format!("Hand speech session {} to its node", asked.id),
            Vec::new(),
        ),
        Op::Answer { id, .. } => (format!("Answer speech ask {id}"), Vec::new()),
        Op::Lapse { id } => (format!("Speech ask {id} lapses"), Vec::new()),
        Op::Discuss => (
            "Register the names speech answers with conversations".to_owned(),
            Vec::new(),
        ),
    };
    describe::Description { title, fields }
}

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
            "SetOpeners",
            "Serve",
            "Relay",
            "Answer",
            "Lapse",
            "Discuss"
        ]
    );
}
