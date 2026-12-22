//! The model extension's ops: the accounts of one network pool, each added sealed to a node model
//! runs on and kept ready, lapsed or failed by that node, a model call harness asks in the harness
//! wire, and the answers, events, ends, limits and usage reads nodes send back.
mod asks;
mod evidence;
mod examples;
pub mod login;
mod readings;
pub mod sign_in;
mod status;
pub mod usage;

use ::program::{Error, ProgramId, QueryCtx};
use abi::BlobId;
pub use abi::role::halo::http::{Head, Response};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use evidence::*;
pub use halo_queue::{
    Answer, CUT, Call, Delivery, End, Event, NODE_LOST, OpenCall, Queued, REJOINED, Row, WITHDRAWN,
};
pub use readings::{CHECKS, Check, EVIDENCE};
pub use status::{AccountStatus, Generation, LABELS, NUMBER};
use store::{Item, Map, Set};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/model";
pub const LIMITED: &str = "model_limited";
pub const REFUSED: &str = "model_refused";
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    None,
    Key,
    Grant,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Capability {
    Image,
}

impl Capability {
    pub const ALL: &[Self] = &[Self::Image];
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
pub struct Registered {
    pub provider: String,
    pub name: String,
    pub number: Option<u64>,
}

impl Registered {
    pub fn key(&self) -> (String, String) {
        (self.provider.clone(), self.name.clone())
    }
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
    "The pool of AI provider accounts that answers every agent's model calls. Use it to add a provider account, order them, or see which are ready or limited when agents stall. Model calls answered from one network pool of provider accounts: an account is added to any node model is placed on, sealed to that node's key, and is of the provider its base calls; the node keeps it ready, lapsed or failed. harness asks a provider in the harness wire and model assigns the call at once to the node of the first account in the provider's order (each added at its end, moved by the owners group's Order) that may answer it now, whatever account the call names, so calls stay on one account until its provider limits it or reports a full account-wide usage window, and that node's answer, events and end answer the call; an account the provider limits is passed over until its reset, a later confirmed use or a later usage reading that shows room in the window it was limited by, and is given a call only when no unlimited account is ready and its limit ends soonest; a call arriving while no account may answer it but one is still being checked, and a call its account gave back (limited, refused, lost before it delivered anything, or on a node that lost model's placement) while no other unlimited account is ready, waits on chain, named to no node, and model assigns it with the write that lets an account take it; a waiting call ends as no ready account once no account can take it, and otherwise a call stays open until its node answers, fails or loses it or its requester withdraws it, and no number of blocks ends it."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Add an account to a node model is placed on, or add one you added again, which replaces it and moves it to that node: its name, the base it calls (api.anthropic.com is anthropic; api.openai.com and chatgpt.com are openai; generativelanguage.googleapis.com is google), its kind, and the account itself (credential included) sealed to the node's key. It joins the one pool once the node takes it; a replaced account takes no call until then, and calls that no account can take wait for one.", example = crate::examples::add)]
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
    #[tool_op(description = "A calling program asks a provider: an account it prefers, which model ignores and keeps only for the wire, the harness wire's head and body parts, how the answer is delivered, and a wait model no longer reads. The ask goes to the provider as the caller wrote it, with nothing about the pool's accounts added. The call answers with the provider's answer, or with how its node, its requester or halo ended it.", example = crate::examples::request)]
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
    #[tool_op(description = "The node a call names says the provider limited its account until a time in unix milliseconds, the reset the provider named (with none, until the account is added again): model passes that account over until then, until a usage reading begun later shows room in the window it was limited by, or until its provider answers one of its calls with a 2xx, a call it is given only when no unlimited account is ready and its limit ends soonest, and gives this call to another unlimited ready account, keeps it waiting for one while an account is being checked, or fails it when none is.", example = crate::examples::limited)]
    Limited { id: u64, until: Option<u64> },
    #[tool_op(description = "model's own run that a call asked before calls waited with no expiry booked: the call goes on waiting for its node, now with no expiry. Anyone sending it does the same.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "The node a call names says the provider refused the call's account itself (its credential, its sign-in or its organization), in the provider's words: model marks the account lapsed until it is added again and gives the call to another unlimited ready account, keeps it waiting for one while an account is being checked, or fails it when none is.", example = crate::examples::refused)]
    Refused { id: u64, why: String },
    #[tool_op(description = "Retired and refused: model passes no node over, so no node says it serves again.", example = crate::examples::serving)]
    Serving,
    #[tool_op(description = "Anyone moves up to limit accounts kept before the one network pool into it: each goes under the provider its base calls, keeps its node, credential and limit, and names its adder (its node's owner where none was named); the room its page has left lets go of the switches and last picks the pool no longer reads. Run it again until it says none are left.", example = crate::examples::migrate)]
    Migrate { limit: u64 },
    #[tool_op(description = "Anyone asks the nodes model is placed on to read each held account's usage from its provider, independently of the read-only account status.", example = crate::examples::ask_usage)]
    AskUsage,
    #[tool_op(description = "A node model is placed on gives, with its own key, each of its accounts' usage as the provider answered it (each window's share in millionths and its reset in unix milliseconds, 0 for none) or why it could not read it, with when it read; model keeps the newest for each account on that node. A full account-wide window limits that account through its reset even before a call is refused.", example = crate::examples::usage)]
    Usage(Vec<Used>),
    #[tool_op(description = "The program that asked a call ends it, as it no longer wants it, naming it by the delivery it asked for: each of its open calls delivered so answers it withdrawn, and what their nodes send for them later is dropped. A program that may want to end a call it is answered whole asks it with Named; one asked with Whole is named by nothing.", example = crate::examples::withdraw)]
    Withdraw { delivery: Delivery },
    #[tool_op(description = "Anyone, for a node halo says holds model's placement no more: up to limit of the calls still named to it go to another unlimited ready account (or wait for one while an account is being checked), or, once one sent events or with none ready, end lost by their node. Refused while the node holds the placement, whose calls end by what it sends. It also does, for every provider, what Unroutable does once the node left, whether or not a call is still named to it.", example = crate::examples::lost)]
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
    #[tool_op(description = "The program that asked a call waits on it again from this run, naming it by the delivery it asked for: the call answers this op as it would have answered Request, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so. A call answered whole is named only when it was asked with Named; one asked with Whole is named by nothing.", example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery },
    #[tool_op(description = "Add sealed accounts on one node in order. Returns one result per input: added, kept (you already own this provider and name, nothing replaced), or rejected with the reason if that entry allows failure. A rejection without allow_failure refuses the whole request. Use Add to replace an account.", returns = Vec<Registration>, example = crate::examples::add_many)]
    AddMany {
        node: Vec<u8>,
        accounts: Vec<Addition>,
    },
    #[tool_op(description = "Anyone moves, a page at a time, the calls of a provider that wait on chain: each is assigned to the node of the account that may take it now (for a call an account gave back, an unlimited ready account other than that one). A call an account gave back is failed once no unlimited ready account but that one is left; every other call waits while its provider has an account registered, whatever its state, and is failed once none is. It books itself for the next block while more remain. Every op that changes an account, a usage reading or an attempt's end does the same, and so does Lost.", example = crate::examples::unroutable)]
    Unroutable { provider: String },
    #[tool_op(description = "Add a new account with a public display name, without replacing an existing login. The name the device sealed stays the account's key. Never include a login address in the public label.", example = crate::examples::register)]
    Register {
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
        label: String,
    },
    #[tool_op(description = "Change the public display name of a registration you added. An empty label shows its original name. Does not replace the login or change the account order, limits or usage.", example = crate::examples::label)]
    Label { account: Registered, label: String },
    #[tool_op(description = "The holding node reports up to one halo page of registrations it opened and checked against the declared provider, name and credential kind, ready or failed. A replaced registration is ignored.", example = crate::examples::checked)]
    Checked(Vec<(Registered, State)>),
    #[tool_op(description = "The assigned node delivers one attempt's events (up to a halo page) or outcome, including what it learned about the account. Only this attempt can finish the call, and only the same registration can receive its evidence.", example = crate::examples::report)]
    Report { attempt: Attempt, report: Report },
    #[tool_op(description = "A holding node returns up to one halo page of the readings model asked for, with each registration and revision as assigned. Earlier readings do not replace later evidence.", example = crate::examples::measured)]
    Measured(Vec<Measurement>),
    #[tool_op(description = "A calling program asks a provider for a call that requires a specific account capability (such as image generation): model routes the call only to accounts of that provider whose credential kind supports the capability, keeping the same queue and delivery rules as Request.", example = crate::examples::request_for)]
    RequestFor {
        provider: String,
        capability: Capability,
        head: Head,
        body: Vec<BlobId>,
        delivery: Delivery,
    },
    #[tool_op(description = "Anyone opens model's own halo lanes that halo does not list yet (`<model>/login`, which tells a registrant its login, and `<model>/sign-in`, where a node makes an account from a key or a plan sign-in's code), each at class client. A lane already listed is left as it is.", example = crate::examples::open_lanes)]
    OpenLanes,
    #[tool_op(description = "Anyone: model names Lost to halo as the op it hears each node that stops running it by. model's placed code sends it when it loads and halo names no such op for model yet.", example = crate::examples::hear)]
    Hear,
    #[tool_op(description = "The node a login is on, with its own key, says when it is to renew that login's access (`at`, ms since the epoch): model asks it to check the login in the first block past that moment, so no node watches blocks for it. Said again, the later word stands. A replaced registration is ignored.", example = crate::examples::renews)]
    Renews { account: Registered, at: u64 },
    #[tool_op(description = "This program's own scheduled run alone, which Renews books: ask the login's node to check it, which renews its access and reads its usage.", example = crate::examples::renew)]
    Renew { account: Registered, at: u64 },
    #[tool_op(description = "The node a login is on, with its own key, says its provider refused to renew it, and why: the account lapses at once, and the calls that wait go to another account. A replaced registration is ignored.", example = crate::examples::lapsed)]
    Lapsed { account: Registered, why: String },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Held {
    pub account: Account,
    pub limited: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AccountUse {
    pub provider: String,
    pub name: String,
    pub reading: Option<Reading>,
    pub at: u64,
    pub answered: u64,
    pub limited: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LimitReason {
    pub provider: String,
    pub name: String,
    pub until: Option<u64>,
    pub limit: Option<Limit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum UsageCheck {
    Known,
    Refresh,
    After(u64),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Availability {
    Available(u64),
    Waiting { after: u64 },
    NeedsUsage { after: u64 },
    Limited { until: Option<u64> },
    Unavailable(String),
    Missing,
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
#[answers]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[reads(ACCOUNTS, VERIFIED, WINDOWS, USAGE, LIMITS)]
    #[ask(Reply::Accounts(PageResponse<crate::Held>))]
    #[tool_query(description = "Every account, by provider and name: its node, base, kind, the account that added it, whether it waits for its node, is ready, lapsed or failed, and the time in unix milliseconds it is limited until; a page at a time.", example = crate::asks::accounts)]
    Accounts { page: PageRequest },
    #[reads(ACCOUNTS, ON_NODE, VERIFIED, WINDOWS, USAGE, LIMITS)]
    #[ask(Reply::Node(PageResponse<crate::Held>))]
    #[tool_query(description = "The accounts one node holds, as Accounts says them, a page at a time.", example = crate::asks::node)]
    Node { node: Vec<u8>, page: PageRequest },
    #[reads(ACCOUNTS, WAITING, SEALED)]
    #[ask(Reply::Sealed(PageResponse<Sealed>))]
    #[tool_query(description = "The accounts added to a node that it has not taken yet, each sealed to its key, a page at a time: what its placement opens.", example = crate::asks::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Pending(PageResponse<Row>))]
    #[tool_query(description = "The calls named to a node and not answered yet that were asked with an expiry, each with its expiry entry, a page at a time; Calls answers every call named to a node.", example = crate::asks::pending)]
    Pending { node: Vec<u8>, page: PageRequest } = 5,
    #[ask(Reply::Ready(u64))]
    #[tool_query(description = "How many of a provider's accounts a call to it may be named to now, each ready and held by a node model is placed on that has heard its calls: the unlimited ones, or with none, the one whose limit ends soonest; a call is taken from the queue while any is.", example = crate::asks::ready)]
    Ready { provider: String },
    #[ask(Reply::Delivering(bool))]
    #[tool_query(description = "Whether a call a program asked with this streaming delivery is still open: its events still come as they are sent.", example = crate::asks::delivering)]
    Delivering {
        requester: ProgramId,
        delivery: Delivery,
    },
    #[ask(Reply::Call(Option<Row>))]
    #[tool_query(description = "A call asked with an expiry and still open, with its expiry entry; null once it ended or when it was asked without one. Calls answers every call named to a node.", example = crate::asks::call)]
    Call { id: u64 },
    #[reads(ACCOUNTS, USAGE, COUNTS)]
    #[ask(Reply::Usage(PageResponse<crate::AccountUse>))]
    #[tool_query(description = "Every account's usage as its provider last answered its node, or why the node could not read it, with when it read (0 for never), and the original cumulative counters by name (historically 2xx answers, now confirmed successful uses, and provider limits); a page at a time.", example = crate::asks::usage)]
    Usage { page: PageRequest },
    #[ask(Reply::Answerers(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The nodes that answer model calls now, each holding at least one account and with model placed on it, by key, a page at a time; a node whose accounts span two pages is answered on both.", example = crate::asks::answerers)]
    Answerers { page: PageRequest },
    #[ask(Reply::Calls(PageResponse<Call>))]
    #[tool_query(description = "The calls named to a node and not answered yet, a page at a time: what its placement answers.", example = crate::asks::calls)]
    Calls { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Opener(Option<[u8; 32]>))]
    #[tool_query(description = "The opener key model's params name, set by the validators' vote: a picture meant for model is sealed to it, and only the nodes model is placed on hold its secret; null while the params name none.", example = crate::asks::opener)]
    Opener,
    #[reads(ACCOUNTS, ORDER)]
    #[ask(Reply::Order(Vec<String>))]
    #[tool_query(description = "A provider's account names in the order model asks them: the order Order sets, each added at its end, then any it does not list, by name; at most the one page a call's pick reads.", example = crate::asks::order)]
    Order { provider: String },
    #[reads(OWNERS)]
    #[ask(Reply::Owners(Option<u64>))]
    #[tool_query(description = "The ownership group SetOwners named, whose members alone order model's accounts; null while none is named.", example = crate::asks::owners)]
    Owners,
    #[ask(Reply::Availability(crate::Availability))]
    #[tool_query(description = "How many accounts can answer now; otherwise the opening or usage wait, earliest reset in Unix milliseconds (null if unknown), failure or empty pool. Known uses the last reading. Refresh requests a fresh check of logins: on NeedsUsage send AskUsage once and query with After that height, waiting on model writes while still needed.", example = crate::asks::availability)]
    Availability { provider: String, usage: UsageCheck },
    #[ask(Reply::Queued(PageResponse<halo_queue::Queued>))]
    #[tool_query(description = "The calls waiting in the queue, named to no node yet, oldest first, a page at a time: each call's id, its requester, its ask and delivery, and the height it began to wait at.", example = crate::asks::queued)]
    Queued { page: PageRequest },
    #[reads(
        ACCOUNTS, NUMBER, LABELS, VERIFIED, WINDOWS, USAGE, LIMITS, COUNTS, CHECKS, EVIDENCE
    )]
    #[ask(Reply::Status(PageResponse<crate::AccountStatus>))]
    #[tool_query(description = "Shared account facts as of the query. Each row is one registration, not a promise to select it. Read Order for configured order. Named quota periods retain individual dates, extra provider fields are the last supplementary set. An inherited full-until has no matching old period left. Times are Unix milliseconds, zero reset and the maximum restriction mean unknown; usage is in millionths. Reading issues no provider requests.", example = crate::asks::status)]
    Status { page: PageRequest },
    #[reads(ACCOUNTS, LIMITS, REASONS)]
    #[ask(Reply::Limits(PageResponse<crate::LimitReason>))]
    #[tool_query(description = "Each account's limit as its provider stated it when it refused a call: until when the account is refused (unix milliseconds; null when it is not refused now) and which limit the provider said was hit (item: the window's name as its usage names it, null when the provider named none) with the provider's words; a page at a time.", example = crate::asks::limits)]
    Limits { page: PageRequest },
    #[ask(Reply::AvailabilityFor(crate::Availability))]
    #[tool_query(description = "Same as Availability, filtered to accounts of provider whose credential kind supports capability (such as image generation).", example = crate::asks::availability_for)]
    AvailabilityFor {
        provider: String,
        capability: Capability,
        usage: UsageCheck,
    },
    #[ask(Reply::Ways(PageResponse<crate::sign_in::Offered>))]
    #[tool_query(description = "Every way a person gives model's pool an account, by provider: a key the provider issues (plan false) or a plan's browser sign-in (plan true, with the provider's terms when it names them), a page at a time. SignIn opens a plan's sign-in page; the account is then made on the sign-in lane of the node that will hold it.", example = crate::asks::ways)]
    Ways { page: PageRequest },
    #[ask(Reply::SignIn(Option<crate::sign_in::Opening>))]
    #[tool_query(description = "The page a plan's sign-in opens for the PKCE challenge (base64url SHA-256 of the verifier), state and nonce its signer drew, and the loopback address it returns to on the signer's computer (empty: the page shows a code to paste instead); null for a way that is no plan. The returned address or pasted code goes, sealed with the verifier, to the node's sign-in lane.", example = crate::asks::sign_in)]
    SignIn {
        provider: String,
        way: String,
        challenge: String,
        state: String,
        nonce: String,
    },
    #[ask(Reply::DeliveringCalls(PageResponse<halo_queue::OpenCall>))]
    #[tool_query(description = "The calls a program asked with this streaming delivery that are still open, a page at a time: each call's id, the node it is named to (null while it waits in the queue) and the height it was named to that node or began to wait at. Read by the delivery, so it costs the same however many calls other requesters have open; Delivering says only whether there is one, and Calls and Queued answer every requester's calls whole.", example = crate::asks::delivering_calls)]
    DeliveringCalls {
        requester: ProgramId,
        delivery: Delivery,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Accounts(PageResponse<Held>),
    Node(PageResponse<Held>),
    Sealed(PageResponse<Sealed>),
    Pending(PageResponse<Row>) = 5,
    Ready(u64),
    Delivering(bool),
    Call(Option<Row>),
    Usage(PageResponse<AccountUse>),
    Answerers(PageResponse<Vec<u8>>),
    Calls(PageResponse<Call>),
    Opener(Option<[u8; 32]>),
    Order(Vec<String>),
    Owners(Option<u64>),
    Availability(Availability),
    Queued(PageResponse<halo_queue::Queued>),
    Status(PageResponse<AccountStatus>),
    Limits(PageResponse<LimitReason>),
    AvailabilityFor(Availability),
    Ways(PageResponse<crate::sign_in::Offered>),
    SignIn(Option<crate::sign_in::Opening>),
    DeliveringCalls(PageResponse<halo_queue::OpenCall>),
}

pub type Key = (String, String);

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Kept {
    pub node: Vec<u8>,
    pub base: String,
    pub kind: Kind,
    pub owner: u64,
    pub state: State,
}

impl Kept {
    pub fn owner(&self) -> u64 {
        self.owner
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn state(&self) -> &State {
        &self.state
    }
}

pub const ACCOUNTS: Map<Key, Kept> = Map::new("held/");

pub const VERIFIED: Set<Key> = Set::new("verified/");

pub const ON_NODE: Set<(Vec<u8>, Key)> = Set::new("on/");

pub const SEALED: Map<Key, Vec<u8>> = Map::new("sealed/");

pub const WAITING: Set<(Vec<u8>, Key)> = Set::new("waiting/");

pub const LIMITS: Map<Key, u64> = Map::new("limited/");

pub const REASONS: Map<Key, Limit> = Map::new("limit-reason/");

pub const WINDOWS: Map<Key, Window> = Map::new("window/");

pub const USAGE: Map<Key, LastRead> = Map::new("usage/");

pub const COUNTS: Map<Key, Counts> = Map::new("counts/");

pub const ORDER: Map<String, Vec<String>> = Map::new("order/");

pub const OWNERS: Item<u64> = Item::new("owners");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct LastRead {
    pub reading: Reading,
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Window {
    pub reported: u64,
    pub full_until: Option<u64>,
    pub answered_at: Option<u64>,
}

impl Window {
    pub fn of(ctx: &QueryCtx, key: &Key) -> Result<Self, Error> {
        if let Some(window) = WINDOWS.get(ctx, key)? {
            return Ok(window);
        }
        let mut window = Self::default();
        if let Some(last) = USAGE.get(ctx, key)? {
            window.read(&last, 0, ctx.env().time);
        }
        Ok(window)
    }

    pub fn read(&mut self, last: &LastRead, height: u64, now: u64) {
        self.reported = height;
        if self.answered_at.is_some_and(|at| at >= last.at) {
            return;
        }
        let Reading::Windows(windows) = &last.reading else {
            return;
        };
        if windows.iter().any(usage::account_wide) {
            self.full_until = usage::full_until(windows, now);
            self.answered_at = None;
        }
    }

    pub fn limit(&self, ctx: &QueryCtx, key: &Key) -> Result<Option<u64>, Error> {
        Ok(self.full_until.max(LIMITS.get(ctx, key)?))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Counts {
    pub answered: u64,
    pub limited: u64,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
