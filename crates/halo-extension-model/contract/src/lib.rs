//! The model extension's ops: the accounts each node holds for its placement, added sealed to the
//! node by the account they are for and kept ready, lapsed or failed by the node itself, a model
//! call harness asks in the harness wire, and the answers, events, ends and limits nodes send back.
use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use abi::role::halo::http::{Head, Response};
pub use halo_queue::{Answer, CUT, DEFAULT_WAIT, Delivery, EXPIRED, End, Event, NODE_LOST, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "model";
pub const LIMITED: &str = "model_limited";
pub const REFUSED: &str = "model_refused";

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Config {
    pub holders: Vec<(String, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    None,
    Key,
    Grant,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum State {
    Waiting,
    Ready,
    Lapsed(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Account {
    pub provider: String,
    pub name: String,
    pub node: Vec<u8>,
    pub base: String,
    pub kind: Kind,
    pub owner: Option<u64>,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub provider: String,
    pub name: String,
    pub owner: Option<u64>,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ask {
    pub account: String,
    pub provider: String,
    pub head: Head,
    pub body: Vec<BlobId>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Model calls answered by the nodes that hold a provider's accounts: an account is added to a node sealed to that node's key and kept ready, lapsed or failed by the node; harness asks a provider in the harness wire, model picks a ready account (the one asked for first), names its node, and that node's answer, events and end answer the call; an account the provider limits is passed over until its reset or a 2xx answer from its provider, and is asked again first among the limited ones when no unlimited account is ready and its limit ends soonest."
)]
pub enum Op {
    #[tool_op(description = "Add an account to a node model is placed on, or add one you added again, which replaces it and moves it to that node: its provider and name, the base it calls, its kind, and the account itself (credential included) sealed to the node's key. Any account adds to any provider; a name <provider>.<n> is account n's alone. It waits until the node takes it.", example = crate::examples::add)]
    Add {
        node: Vec<u8>,
        provider: String,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
    },
    #[tool_op(description = "Remove an account: the account that added it, or its node's owner. The node drops its credential.", example = crate::examples::remove)]
    Remove { provider: String, name: String },
    #[tool_op(description = "The node's owner sets its members switch, which no add reads now: any account adds to a node model runs on.", example = crate::examples::members)]
    Members { node: Vec<u8>, add: bool },
    #[tool_op(description = "The node an account is on, with its own key, says what became of it: ready once it took the sealed account, failed when the sealed account did not open or may not be served here, each with its reason; an account its provider refuses lapses by Refused instead.", example = crate::examples::account)]
    Account {
        provider: String,
        name: String,
        state: State,
    },
    #[tool_op(description = "harness alone asks a provider: the account it prefers, the harness wire's head and body parts, how the answer is delivered and how many blocks it may go unheard. The call answers with the provider's answer.", example = crate::examples::request)]
    Request {
        provider: String,
        prefer: Option<String>,
        head: Head,
        body: Vec<BlobId>,
        delivery: Delivery,
        wait: Option<u64>,
    },
    #[tool_op(description = "The node a call names answers it whole, or fails it.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer },
    #[tool_op(description = "The node a call names sends its events, delivered to harness in order.", example = crate::examples::events)]
    Events(Vec<Event>),
    #[tool_op(description = "The node a call names ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End },
    #[tool_op(description = "The node a call names says the provider limited its account until a time in unix milliseconds, the reset the provider named (with none, until the account is added again): model passes that account over until then or until its provider answers one of its calls with a 2xx, a call it is given only when no unlimited account is ready and its limit ends soonest, and hands this call to another unlimited ready account's node, or fails it when none is.", example = crate::examples::limited)]
    Limited { id: u64, until: Option<u64> },
    #[tool_op(description = "model's own scheduled run alone: a call unheard for its whole wait expires, refusing harness.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "The node a call names says the provider refused the call's account itself (its credential, its sign-in or its organization), in the provider's words: model marks the account lapsed until it is added again and hands the call to another ready account's node, or fails it when none is ready.", example = crate::examples::refused)]
    Refused { id: u64, why: String },
}
