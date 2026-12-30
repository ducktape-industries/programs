//! The `speech` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]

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
    "A person and an agent talking by voice, live. Use it to call somebody back when they asked for that or when talking is quicker than writing (Ring), to give them the link that calls you, and to set how agents speak here, their language and their greeting (RewordSetup), who may call and what it has cost (Spent). While Serving is empty nobody can call: the guide's ## Let this network talk says what it takes, a paid key of a voice service among it. Calls between people are huddle's; the words of a recording are transcripts'."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a person's app: start talking with an agent. No agent sends it, since it takes a microphone and a key only the app makes: to talk with a person send Ring, and to have them call you give them the link of ## Links. Refused for an account that is no agent, for a person who is not let (Openers), and with `answers` where that ring no longer rings. A person has one session at a time, and the next closes the one before.", example = crate::examples::open)]
    Open {
        session: String,
        room: String,
        with: AccountNumber,
        node: Vec<u8>,
        offer: Vec<u8>,
        to: Vec<u8>,
        answers: Option<String>,
    },
    #[tool_op(ends = at_once, description = "End a session: from the person who opened it, or the agent they talk with, once they asked to hang up. Ended already, nothing changes.", example = crate::examples::close)]
    Close { session: String },
    #[tool_op(ends = later, description = "From an agent: call a person so that they talk with you by voice. Their phone and app ring for 45 seconds, showing `reason`, so say there what it is about. `ring` is an id you make up, with no /; `room` is your direct room with them, `dm-` and the two account numbers, the lower first. Its end says whether they answered, declined or let it ring out, as the query Ring does. Refused where nothing here can answer (Serving names no computer) or where that person may not open a session (Openers). For people to talk with each other, huddle's Start.", example = crate::examples::ring)]
    Ring {
        ring: String,
        to: AccountNumber,
        room: String,
        reason: String,
    },
    #[tool_op(ends = at_once, description = "From the person a ring rings: say no to it. Declined or over already, nothing changes. Refused once they answered on another device.", example = crate::examples::decline)]
    Decline { ring: String },
    #[tool_op(ends = at_once, description = "WriteSetup with no look at what stood there, so another owner's change since is lost. From speech's owners.", example = crate::examples::set_setup)]
    SetSetup { setup: String },
    #[tool_op(ends = at_once, description = "From this program's own booked run alone: a ring nobody answered is over.", example = crate::examples::expire)]
    Expire { ring: String },
    #[tool_op(ends = at_once, description = "From the app of the person who opened a session: how many seconds of it the voice service has billed so far.", example = crate::examples::bill)]
    Bill { session: String, seconds: u64 },
    #[tool_op(ends = at_once, description = "Write down what was put in for calls, in cents, or take it back with null. Spending is shown beside it and nothing stops at it: SetOpeners limits who calls. From speech's owners.", example = crate::examples::set_budget)]
    SetBudget { cents: Option<u64> },
    #[tool_op(ends = at_once, description = "Say who may call agents by voice beside speech's owners, the whole list; empty leaves the owners alone. From speech's owners. Calls are paid for by the second, which is what the list is for.", example = crate::examples::set_openers)]
    SetOpeners { accounts: Vec<AccountNumber> },
    #[tool_op(ends = at_once, description = "Let a computer connect calls, or no longer with null: the address calls are made at and the voice service's key, sealed to that computer for speech. From speech's owners. The key's holder seals it themselves; the guide's ## Let this network talk says how.", example = crate::examples::serve)]
    Serve {
        node: Vec<u8>,
        endpoint: Option<Endpoint>,
    },
    #[tool_op(ends = at_once, description = "From this program's own Open alone: hand a call to the computer that connects it.", example = crate::examples::relay)]
    Relay { node: Vec<u8>, asked: Asked },
    #[tool_op(ends = at_once, description = "From the computer a call was handed to: it is connected, or why not.", example = crate::examples::answer)]
    Answer { id: u64, answer: halo_queue::Answer },
    #[tool_op(ends = at_once, description = "From this program's own booked run alone: ends an ask from before asks had no wait.", example = crate::examples::lapse)]
    Lapse { id: u64 },
    #[tool_op(ends = at_once, description = "Sent by itself, once a computer stopped running this program: the calls it was connecting end. Anyone may send it once that computer is gone.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 14,
    #[deprecated(
        note = "send nothing: halo tells speech by itself of a computer that runs it no more or takes less of its work"
    )]
    #[tool_op(ends = at_once, description = "Does nothing. Code of speech on a computer from before halo told it of its computers sent this as it loaded.")]
    Hear,
    #[tool_op(ends = at_once, description = "Replace the whole setup of the voice, a JSON object with model, instructions, voice and delegation. `over` is the setup you read it from, whole: refused as stale where another owner wrote one since. {agent} in any text becomes the name of the agent called; of the functions it declares, `hang_up` ends the call and any other hands the agent what was asked. From speech's owners. For a sentence or two RewordSetup is safer.", example = crate::examples::write_setup)]
    WriteSetup { setup: String, over: String },
    #[tool_op(ends = at_once, description = "Let one account call agents by voice, or no longer, and leave the rest of the list. From speech's owners. Refused for taking somebody off while no list is set, since then anyone may: SetOpeners.", example = crate::examples::set_opener)]
    SetOpener { account: AccountNumber, may: bool },
    #[tool_op(ends = at_once, description = "Change some words of how agents speak here and leave the rest: their language, their greeting, their manner. Read Setup first. `find` is a passage copied from one of its texts and `with` what stands there instead; to add a sentence, find the one before it and send both. Refused where no text says `find`, or more than one does. The next call speaks by it. From speech's owners (Manages), so ask one to sign it.", example = crate::examples::reword_setup)]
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
    #[tool_query(description = "One session: who talks with whom, from which room, since when, and whether it is connecting, open, refused with why, or closed; null for none.", example = crate::examples::session)]
    Session { id: String },
    #[ask(Reply::Ring(Option<Ring>))]
    #[tool_query(description = "One ring: who rang whom, why, when, and how it was answered; null for none.", example = crate::examples::ring_of)]
    Ring { id: String },
    #[ask(Reply::Rings(PageResponse<Listed>))]
    #[tool_query(description = "What rings an account now, oldest first, a page at a time.", example = crate::examples::ringing)]
    Ringing {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Setup(String))]
    #[tool_query(description = "How agents speak here, whole: the model, the instructions, the voice, and what is handed to the agent.", example = crate::examples::setup)]
    Setup,
    #[ask(Reply::Spending(Spending))]
    #[tool_query(description = "As Spent, on a network that named one account as speech's owner. Refused elsewhere.", example = crate::examples::spending)]
    Spending,
    #[ask(Reply::Openers(Option<Vec<AccountNumber>>))]
    #[tool_query(description = "Who may call agents by voice beside speech's owners; null while no list is set and anyone may.", example = crate::examples::openers)]
    Openers,
    #[ask(Reply::Serving(PageResponse<Served>))]
    #[tool_query(description = "The computers that connect calls, a page at a time. Empty means nobody can talk with an agent here yet: ## Let this network talk.", example = crate::examples::serving)]
    Serving { page: PageRequest },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The calls one computer was handed and has not connected yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "For whoever shows a link to a ring or a session: why it rang, or who talked with whom.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: whether something has a conversation, which a session has and a ring has not.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: a ring by its reason, a session by who talks with whom.", example = crate::examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone: the words of a ring's notice.", example = crate::examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::Spent(Spent))]
    #[tool_query(description = "The seconds of talk billed so far and the budget in cents, null for none set. It counts calls made here alone; the voice service's account may be used elsewhere too.", example = crate::examples::spent)]
    Spent,
    #[ask(Reply::Manages(bool))]
    #[tool_query(description = "Whether an account is one of speech's owners: whoever was named as it was founded, else the network's owners group.", example = crate::examples::manages)]
    Manages { account: AccountNumber },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether an account may post at a session, which the two it is between may.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Hearing(Option<resource_trait::Hearing>))]
    #[tool_query(description = "For conversations: the agent of a session hears all that is written there, with no tag.", example = crate::examples::hearing)]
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
    Discussable(Option<resource_trait::before::Access>),
    Label(Option<resource_trait::Label>),
    Words(Option<Box<notifier_trait::Words>>),
    Spent(Spent),
    Manages(bool),
    MayPost(bool),
    Hearing(Option<resource_trait::Hearing>),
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
