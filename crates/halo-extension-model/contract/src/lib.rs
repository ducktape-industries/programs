//! The model extension's ops: the accounts of one network pool, each added sealed to a node model
//! runs on and kept ready, lapsed or failed by that node, a model call harness asks in the harness
//! wire, and the answers, events, ends, limits and usage reads nodes send back.
pub mod usage;

use abi::BlobId;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub use abi::role::halo::http::{Head, Response};
pub use halo_queue::{
    Answer, CUT, Call, Delivery, End, Event, NODE_LOST, REJOINED, Row, WITHDRAWN,
};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "ducktape-industries/model";
pub const LIMITED: &str = "model_limited";
pub const REFUSED: &str = "model_refused";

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
    pub owner: u64,
    pub state: State,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub provider: String,
    pub name: String,
    pub owner: u64,
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct UsageWindow {
    pub name: String,
    pub used: u64,
    pub reset: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reading {
    Windows(Vec<UsageWindow>),
    Unread(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Used {
    pub provider: String,
    pub name: String,
    pub reading: Reading,
    pub at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ask {
    pub account: String,
    pub provider: String,
    pub head: Head,
    pub body: Vec<BlobId>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Addition {
    pub name: String,
    pub base: String,
    pub kind: Kind,
    pub sealed: Vec<u8>,
    pub allow_failure: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Registration {
    Added,
    Kept,
    Rejected(String),
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Model calls answered from one network pool of provider accounts: an account is added to any node model is placed on, sealed to that node's key, and is of the provider its base calls; the node keeps it ready, lapsed or failed. harness asks a provider in the harness wire, model picks the first ready account in its provider's order (each added at its end, moved by the owners group's Order), whatever account the call names, so calls stay on one account until its provider limits it or reports a full account-wide usage window, names its node, and that node's answer, events and end answer the call; an account the provider limits is passed over until its reset or a 2xx answer from its provider, and is asked again first among the limited ones when no unlimited account is ready and its limit ends soonest; a call stays open until its node answers, fails or loses it, its requester withdraws it, or halo says its node holds model's placement no more, and no number of blocks ends it."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Add an account to a node model is placed on, or add one you added again, which replaces it and moves it to that node: its name, the base it calls (api.anthropic.com is anthropic; api.openai.com and chatgpt.com are openai), its kind, and the account itself (credential included) sealed to the node's key. It joins the one pool once the node takes it.", example = crate::examples::add)]
    Add {
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
    },
    #[tool_op(description = "Remove an account: the account that added it alone. The node drops its credential.", example = crate::examples::remove)]
    Remove { provider: String, name: String },
    #[tool_op(description = "The node an account is on, with its own key, says what became of it: ready once it took the sealed account, failed when the sealed account did not open, each with its reason; an account its provider refuses lapses by Refused instead.", example = crate::examples::account)]
    Account {
        provider: String,
        name: String,
        state: State,
    } = 3,
    #[tool_op(description = "harness alone asks a provider: an account it prefers, which model ignores and keeps only for the wire, the harness wire's head and body parts, how the answer is delivered, and a wait model no longer reads. The call answers with the provider's answer, or with how its node, its requester or halo ended it.", example = crate::examples::request)]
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
    #[tool_op(description = "model's own run that a call asked before calls waited with no expiry booked: the call goes on waiting for its node, now with no expiry. Anyone sending it does the same.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "The node a call names says the provider refused the call's account itself (its credential, its sign-in or its organization), in the provider's words: model marks the account lapsed until it is added again and hands the call to another ready account's node, or fails it when none is ready.", example = crate::examples::refused)]
    Refused { id: u64, why: String },
    #[tool_op(description = "Retired and refused: model passes no node over, so no node says it serves again.", example = crate::examples::serving)]
    Serving,
    #[tool_op(description = "Anyone moves up to limit accounts kept before the one network pool into it: each goes under the provider its base calls, keeps its node, credential and limit, and names its adder (its node's owner where none was named); the room its page has left lets go of the switches and last picks the pool no longer reads. Run it again until it says none are left.", example = crate::examples::migrate)]
    Migrate { limit: u64 },
    #[tool_op(description = "Anyone asks the nodes model is placed on to read each held account's usage from its provider, as the accounts screen does when it opens.", example = crate::examples::ask_usage)]
    AskUsage,
    #[tool_op(description = "A node model is placed on gives, with its own key, each of its accounts' usage as the provider answered it (each window's share in millionths and its reset in unix milliseconds, 0 for none) or why it could not read it, with when it read; model keeps the newest for each account on that node. A full account-wide window limits that account through its reset even before a call is refused.", example = crate::examples::usage)]
    Usage(Vec<Used>),
    #[tool_op(description = "The program that asked a call ends it, as it no longer wants it, naming it by the delivery it asked for: each of its open calls delivered so answers it withdrawn, and what their nodes send for them later is dropped. A call delivered whole is named by no delivery.", example = crate::examples::withdraw)]
    Withdraw { delivery: Delivery },
    #[tool_op(description = "Anyone, for a node halo says holds model's placement no more: up to limit of the calls still named to it go to another ready account's node, or, once one sent events or with none ready, end lost by their node. Refused while the node holds the placement, whose calls end by what it sends.", example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 },
    #[tool_op(description = "Give a node model is placed on the secret of the opener key, sealed to that node's key: a node model is placed on sends it with its own key, or the node's owner does. Refused unless key is the opener key model's params name now; the node keeps the secret only if it is that key's.", example = crate::examples::opener)]
    Opener {
        node: Vec<u8>,
        key: [u8; 32],
        sealed: Vec<u8>,
    },
    #[tool_op(description = "Move an account to a place in its provider's order, 0 the first: a member of the owners group SetOwners names alone, refused while none is named. model asks a provider's accounts in that order, each added at its end and keeping its place when added again; a place past the end is the end.", example = crate::examples::order)]
    Order {
        provider: String,
        name: String,
        at: u64,
    },
    #[tool_op(description = "Name the ownership group whose members alone order model's accounts (Order): the validators' vote or the holder of model's name. Refused unless ownership holds the group.", example = crate::examples::set_owners)]
    SetOwners { group: u64 },
    #[tool_op(description = "The program that asked a call waits on it again from this run, naming it by the delivery it asked for: the call answers this op as it would have answered Request, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so; a call delivered whole is named by no delivery.", example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery },
    #[tool_op(description = "Add sealed accounts on one node in order. Returns one result per input: added, kept (you already own this provider and name, nothing replaced), or rejected with the reason if that entry allows failure. A rejection without allow_failure refuses the whole request. Use Add to replace an account.", returns = Vec<Registration>, example = crate::examples::add_many)]
    AddMany {
        node: Vec<u8>,
        accounts: Vec<Addition>,
    },
}
