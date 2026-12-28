//! The `speech` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;
pub mod told;

use ::program::{AccountNumber, Principal};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use halo_queue::Row;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/speech";

pub const SEALED: &[u8] = b"age-encryption.org/v1\n";

pub const RECIPIENT: usize = 32;

pub const HANG_UP: &str = "hang_up";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Lets one person talk with one agent by voice, live, from their app. A call among people, or one an agent starts and rings them into, is huddle's Start and never opened here; an agent that wants a person to talk with itself sends Ring. What the network decides about its voice calls is set here, by speech's owners: who may start one (SetOpeners), what money was put in for them (SetBudget; Spent answers what they cost so far), and how agents speak in them, such as their language and their greeting (RewordSetup). A person who says one of these wants it set, so ask an owner to sign it. Voice sessions with a full-duplex voice model whose backend is an agent: open hands the app's WebRTC offer, sealed to a node its owners name, to that node's placement, which opens the session and seals its answer to the app; Ring calls a person back."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "A person's app sends this, with a WebRTC offer and a key only an app makes, so no agent does: an agent rings a person to talk with itself with Ring, and rings people into a call with each other with huddle's Start, {\"start\":{\"call\":\"call-7f3a\",\"invited\":[18]}}. Open a voice session under an id you choose: offer is your WebRTC offer sealed to node, one Serving names, for this program; the node opens it, creates the session with the setup the program holds, naming the agent it talks with, and the program's data-channel events, and the session's row keeps its answer sealed to to (a 32-byte X25519 key of yours) or the refusal. room is the chat room the call is made from: a call from a direct room, or from a huddle in one or in an encrypted room, is written at the session's own place (kind session, id the session's), and one from a huddle in any other room in that room. with is the agent it talks with, who may close it too: a session never talks with a person, so any other account is refused. answers names the ring this session answers, which must ring you. You have one session at a time: opening one closes the one you had open. Speech's owners, or an account SetOpeners names; any account while they name no openers.", example = crate::examples::open)]
    Open {
        session: String,
        room: String,
        with: AccountNumber,
        node: Vec<u8>,
        offer: Vec<u8>,
        to: Vec<u8>,
        answers: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Mark a session closed: the app ends its call when it reads it. One closed while it is still connecting takes back what its node was asked, and one already closed or refused stays as it is. The person who opened it, or the agent it talks with (ending the call the person asked it to end).", example = crate::examples::close)]
    Close { session: String },
    #[tool_op(ends = later, description = "Ring a person under an id you choose, with no /: their app rings with reason until they answer it (opening a session that names the ring) or decline it, for 45 seconds, after which the program's own scheduled Expire marks it run out. room is the chat room the person calls back in: your direct room with them, dm-<the lower account>-<the higher>. An agent alone, since a person's ring could not be answered, and only a person who could answer: refused while Serving names no node, or where the person may not open a session. Its end says whether they answered, declined or did not answer.", example = crate::examples::ring)]
    Ring {
        ring: String,
        to: AccountNumber,
        room: String,
        reason: String,
    },
    #[tool_op(ends = at_once, description = "Decline a ring that rings you. Declined or run out already, nothing changes; one you answered, from another device, is refused saying so. The person rung.", example = crate::examples::decline)]
    Decline { ring: String },
    #[tool_op(ends = at_once, description = "Replace the session setup whatever stands there now, so it puts away what another owner wrote since you read it: use WriteSetup, which tells you of that instead. A JSON object the service takes as the session's config (model, instructions, voice, delegation); the program sets client itself, and writes the name of the agent a session talks with wherever a text says {agent}. A function the setup declares hands the agent an ask, with question, intent and opinion, and one named hang_up ends the call. Speech's owners alone.", example = crate::examples::set_setup)]
    SetSetup { setup: String },
    #[tool_op(ends = at_once, description = "Mark a ring still unanswered 45 seconds after it rang as run out. This program's own scheduled run alone, which Ring books.", example = crate::examples::expire)]
    Expire { ring: String },
    #[tool_op(ends = at_once, description = "Record a session's billed audio seconds as the service last reported them (its cumulative usage), replacing what was recorded for it before; the program keeps the total over every session. The person who opened it.", example = crate::examples::bill)]
    Bill { session: String, seconds: u64 },
    #[tool_op(ends = at_once, description = "Set the budget, in cents, that spending is shown against (what was put on the service's account), or clear it with null. Speech's owners alone.", example = crate::examples::set_budget)]
    SetBudget { cents: Option<u64> },
    #[tool_op(ends = at_once, description = "Name the accounts, beside speech's owners, that may open a session, replacing the list whatever another owner put in it since you read it; an empty list leaves the owners alone. SetOpener adds or takes off one. Speech's owners alone.", example = crate::examples::set_openers)]
    SetOpeners { accounts: Vec<AccountNumber> },
    #[tool_op(ends = at_once, description = "Name a node that opens sessions, with the url sessions are created at and the service's key sealed to that node for this program, replacing what it had; null names it no more. Speech's owners alone.", example = crate::examples::serve)]
    Serve {
        node: Vec<u8>,
        endpoint: Option<Endpoint>,
    },
    #[tool_op(ends = at_once, description = "This program's own call from Open alone: hands a session's ask to the node, whose answer answers Open.", example = crate::examples::relay)]
    Relay { node: Vec<u8>, asked: Asked },
    #[tool_op(ends = at_once, description = "The node a session's ask was handed to answers it with the session it created, or fails it.", example = crate::examples::answer)]
    Answer { id: u64, answer: halo_queue::Answer },
    #[tool_op(ends = at_once, description = "This program's own scheduled run alone, ending an ask made while asks still had a wait. An ask made since has none: it ends by its node's answer, by Close, or as its node leaves (Lost).", example = crate::examples::lapse)]
    Lapse { id: u64 },
    #[tool_op(ends = at_once, description = "halo has the scheduler run it on speech when a node stops running it or takes less of its work (speech named it with Hear), and any account, or a node an account claimed, may send it, once a node holds speech's placement no more: up to limit of the session asks named to it end refused queue_node_lost, refusing their sessions. A computer off halo's list is no longer named to open sessions (Serve). Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 14,
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed: speech names Lost to halo as the op it hears each node that stops running it by. speech's placed code sends it when it loads and halo names no such op for speech yet.", example = crate::examples::hear)]
    Hear,
    #[tool_op(ends = at_once, description = "Write the session setup: a JSON object the service takes as the session's config (model, instructions, voice, delegation); the program sets client itself, and writes the name of the agent a session talks with wherever a text says {agent}. A function the setup declares hands the agent an ask, with question, intent and opinion, and one named hang_up ends the call. over is the setup you wrote it over, whole, as Setup answered it: where another owner wrote one since, this is refused stale; read Setup again, put your change into what it says now and send that. The setup that stands there already writes nothing. Speech's owners alone.", example = crate::examples::write_setup)]
    WriteSetup { setup: String, over: String },
    #[tool_op(ends = at_once, description = "Let one more account open a session (may true), or no longer (may false), whoever else the list holds. One who may already, or may not already, changes nothing. While speech's owners name no openers any account may open one, and taking one account off is refused: SetOpeners names who may. Speech's owners alone.", example = crate::examples::set_opener)]
    SetOpener { account: AccountNumber, may: bool },
    #[tool_op(ends = at_once, description = "Change some words of the session setup and leave the rest as it stands: the language agents speak, how they greet, their manner. Read Setup first: find is the words that change, copied from one of its texts, and with is what stands there instead, in plain words; to add a sentence, find the one before it and send that sentence and the new one. Refused where no text of the setup says find, or where it says it more than once: give more of the words around the ones you mean. The next session opened speaks by it. Speech's owners alone.", example = crate::examples::reword_setup)]
    RewordSetup { find: String, with: String },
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Spent {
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
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Session(Option<Session>))]
    #[tool_query(description = "One session: who opened it, the room it was called from, the ring it answers, when, and its standing (connecting, open with the service's session id and answer, refused with why, or closed); or null.", example = crate::examples::session)]
    Session { id: String },
    #[ask(Reply::Ring(Option<Ring>))]
    #[tool_query(description = "One ring: who rang whom, its room and reason, when, and its answer; or null.", example = crate::examples::ring_of)]
    Ring { id: String },
    #[ask(Reply::Rings(PageResponse<Listed>))]
    #[tool_query(description = "The rings ringing an account now, oldest first, a page at a time: next resumes after the page.", example = crate::examples::ringing)]
    Ringing {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Setup(String))]
    #[tool_query(description = "The session setup the program sends with each offer, before it sets client.", example = crate::examples::setup)]
    Setup,
    #[ask(Reply::Spending(Spending))]
    #[tool_query(description = "On a network that named one account to manage speech as it started: that account, the budget in cents (null when unset), and the billed audio seconds recorded over every session. Refused where no account was named: ask Spent.", example = crate::examples::spending)]
    Spending,
    #[ask(Reply::Openers(Option<Vec<AccountNumber>>))]
    #[tool_query(description = "The accounts beside speech's owners that may open a session, or null while they name none and anyone may.", example = crate::examples::openers)]
    Openers,
    #[ask(Reply::Serving(PageResponse<Served>))]
    #[tool_query(description = "The nodes that open sessions, each with the url it creates them at and the key sealed to it, a page at a time: an offer is sealed to one of them.", example = crate::examples::serving)]
    Serving { page: PageRequest },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The session asks handed to a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "The plain-text label of each speech link path a reader shows, a page at a time: a ring's link (<room>/<ring>) reads as its reason, and a session's (<room>/<session>) as who talked with whom.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: the access of a session's own place (kind session, id the session's), where a call made from a direct room, or from a huddle in an encrypted one, is written: read by the person and the agent it is between, and posted in by them alone, after it ended too; null for anything else.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: a ring that rings (kind ring, id the ring's) as a notice names it, its reason, and its link path, [<room>, <ring>], null once it was answered, declined or ran out; or a session (kind session, id the session's), as who talks with whom, and its link path, [<room>, <session>].", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a ring: who calls and why, and the link that answers it); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    },
    #[ask(Reply::Spent(Spent))]
    #[tool_query(description = "The budget in cents (null when unset) and the billed audio seconds recorded over every session.", example = crate::examples::spent)]
    Spent,
    #[ask(Reply::Manages(bool))]
    #[tool_query(description = "Whether an account manages speech: the account named as it started or, where none was, a member of the network's owners (ownership's Owners).", example = crate::examples::manages)]
    Manages { account: AccountNumber },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post at a session's own place: the person who opened it or the agent it talks with.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: who hears a session's own place by default, the agent it talks with at level all, so what the person writes there gives the agent the turn without a tag; null where there is no such session.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String },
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
    Discussable(Option<conversations_contract::Access>),
    Label(Option<conversations_contract::Label>),
    Words(Option<Box<notifications_contract::Words>>),
    Spent(Spent),
    Manages(bool),
    MayPost(bool),
    Hearing(Option<conversations_contract::Hearing>),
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
            "-",
            "Lost",
            "Hear",
            "WriteSetup",
            "SetOpener",
            "RewordSetup"
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
