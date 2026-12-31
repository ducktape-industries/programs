//! The model extension's ops: the accounts of one network pool, each added sealed to a node model
//! runs on and kept ready, lapsed or failed by that node, a model call harness asks in the harness
//! wire, and the answers, events, ends, limits and usage reads nodes send back.
#![allow(deprecated)]

mod adapters;
pub mod address;
mod asks;
mod evidence;
mod examples;
pub mod feed;
pub mod handed;
mod in_short;
pub mod login;
pub mod on_chain;
pub mod sign_in;
mod standstill;
mod status;
pub mod talk;
mod under_way;
pub mod usage;

use ::program::ProgramId;
use abi::BlobId;
use abi::open::{Later, Open};
pub use abi::role::halo::http::{Head, Response};
use abi::role::halo::{Capability as Grant, Given, Servers};
pub use adapters::{Adapter, AdapterOf, Chosen, Needs, WayIn};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use evidence::*;
pub use halo_queue::{
    Answer, CUT, Call, Delivery, End, Event, NODE_LOST, OpenCall, Queued, REJOINED, Row, WITHDRAWN,
};
pub use in_short::{AccountInShort, Standing};
pub use standstill::{LimitReached, OutOfUse, Standstill};
pub use status::AccountStatus;
pub use store::{PageRequest, PageResponse, PageRows};
pub use under_way::CallUnderWay;

pub const PROGRAM: &str = "ducktape-industries/model";

/// The halo lanes model opens for its placed code, each at class client.
pub fn lanes(program: &str) -> [String; 4] {
    [
        login::lane(program),
        sign_in::lane(program),
        feed::lane(program),
        talk::lane(program),
    ]
}

pub const LIMITED: &str = "model_limited";
pub const REFUSED: &str = "model_refused";
/// The kind of object, and the reason, its adder is told of an account by while it is out of use.
pub const OUT_OF_USE: &str = "account-out-of-use";
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    None,
    Key,
    Grant,
}

/// What a computer lets model do there to hold a key or a login of a provider, whose server is outside it.
pub const HOLDS_A_KEY: &[Grant] = &[Grant::Http, Grant::Secrets];

/// What a computer's owner has to give model there for it to hold an account: a way to its server, which
/// `base` says is outside that computer or the one it names inside it, and a place to keep what the account
/// was sealed with, where it holds anything.
pub fn takes(base: &str, kind: Kind) -> Given {
    let reaches = match address::is_outside(base) {
        true => Grant::Http,
        false => Grant::Loopback,
    };
    let keeps = (kind != Kind::None).then_some(Grant::Secrets);
    let server = address::inside(base);
    Given {
        powers: std::iter::once(reaches).chain(keeps).collect(),
        servers: Open::of(&Servers::These(server.into_iter().collect())),
        ..Given::default()
    }
}

pub use harness_provider_trait::Capability;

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
pub struct Ask {
    pub account: String,
    pub provider: String,
    pub head: Head,
    pub body: Vec<BlobId>,
    /// None for a request that says its words in the clear, which its node answers as it is given it.
    pub own: Later<Option<OwnAsk>>,
}

/// A request whose words are encrypted. Its node answers it once it has them: an app of the person's told
/// them to it, for this request or an earlier one of the talk.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OwnAsk {
    pub own: sealed_asks_trait::Own,
    /// What it looks up. None: it asks a model, as any other does.
    pub looks_up: Option<sealed_asks_trait::Lookup>,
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
    "The network's AI accounts, the API keys and logins (Claude, ChatGPT, Gemini and others) that answer every agent here, in one pool. Reach for it when somebody wants to add theirs or to use a provider or a model server of their own that is not here yet, when agents fall silent all at once, or to see how much is left and when it fills up again. Standstill says why no account of a provider answers and what ends that, Usage how much of each window is used (in millionths: 130000 is 13%), Status whose each account is and how it stands. An account is added, and signed in again, only by the person whose it is, on their own screen: answer with the link duck://<network>/@ducktape-industries/harness/accounts/<provider>, or .../<provider>/<name> for one out of use, and never ask for a key, a password or a code, since every message is public. Which model an agent uses is its settings' (harness). A program of its own calls each provider, its adapter, so a new provider needs no new model: Adapters lists them. The guide has ## Adding an account, ## See how much is left, ## When no account answers and ## Write an adapter."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Sent by the screen or client that signs an account in: add an account to a computer model runs on, or add one of the sender's own again, which replaces it and moves it to that computer. It takes the account sealed to that computer, credential included, which the computer itself makes of the key or the sign-in it was handed over model's sign-in lane, never through an op; the guide's ## Add an account from a client of your own has the steps. base says the provider, by its address or its server (Adapters has the address of each); Join names it instead. A name another account added is refused. Its end is the computer's word: ready, or failed and why; Status says how it stands. A replaced account takes no call until then.", example = crate::examples::add)]
    Add {
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Take an account out of the pool: the account that added it alone, so for a person's, they sign it. The computer forgets the credential; at the provider the key or login lives on until its owner ends it there. Calls go on to the next account, and wait where none is left.", example = crate::examples::remove)]
    Remove { provider: String, name: String },
    #[tool_op(ends = at_once, description = "For a program alone, such as harness, as a call it awaits: ask a provider, in the harness wire. model picks the account, whatever prefer names, and reads no wait. The ask goes on as the caller wrote it and answers with the provider's answer, or with how its node, its requester or halo ended it. An agent's own turns are asked by harness; there is nothing here for an agent to send.", example = crate::examples::request)]
    Request {
        provider: String,
        prefer: Option<String>,
        head: Head,
        body: Vec<BlobId>,
        delivery: Delivery,
        wait: Option<u64>,
    } = 4,
    #[tool_op(ends = at_once, description = "Have every login's usage read again at its provider now, so Usage answers what is left this minute. Any account, or a node an account claimed.", example = crate::examples::ask_usage)]
    AskUsage = 13,
    #[tool_op(ends = at_once, description = "For the program that asked a call alone, which names it by the delivery it asked for: end it. Each of its open calls delivered so answers it withdrawn, and what their nodes send later is dropped. A program that may want to end a call it is answered whole asks it with Named; one asked with Whole is named by nothing.", example = crate::examples::withdraw)]
    Withdraw { delivery: Delivery } = 15,
    #[tool_op(ends = at_once, description = "Sent by itself: once a computer stopped running model or is off halo's list, model goes through what it had been handed, a page a block. Any account, or a node an account claimed, may send it for a node that holds model's placement no more: at most limit of the calls still named to it go to another ready account, or wait for one while an account is being checked, or, once one sent events or with none ready, end lost with their node. Of a computer off halo's list the accounts sealed to it go too, which no other can open. Refused while the node holds the placement, whose calls end by what it sends.", example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 },
    #[deprecated(
        note = "no picture is sealed to the computers that answer models, so no key opens one"
    )]
    #[tool_op(ends = at_once, description = "Refused: no picture is sealed to the computers that answer models, so no key opens one.")]
    Opener {
        node: Vec<u8>,
        key: [u8; 32],
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Move an account to a place in its provider's order, 0 the first: a member of the network's owners group alone (Owners). Ahead does the same by the account it passes, which is safer where somebody else may move one at the same time. model asks the accounts of a provider in that order, each until it can't answer or is in its last percent; one that is, or that is limited, signed out or without its computer, goes to the end by itself once another can answer, and waits its turn there after it can answer again. A conversation that an account still holds goes on there until it is summarized or was left for too long, so one moved behind another empties by and by. A place past the end is the end.", example = crate::examples::order)]
    Order {
        provider: String,
        name: String,
        at: u64,
    },
    #[tool_op(ends = at_once, description = "For the program that asked a call alone: wait on it again from this run, naming it by the delivery it asked for. The call answers this op as it would have answered Request, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so; one asked with Whole is named by nothing.", example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery } = 20,
    #[tool_op(ends = later, description = "Sent by a client that brings several accounts at once, such as a founding: add sealed accounts on one computer, in order, each as Add takes it. Returns one result per input: added, kept (the sender already has this provider and name, nothing replaced), or rejected with the reason where that entry allows failure; a rejection without allow_failure refuses the whole request. It ends once the computer said of each account added whether it is ready; Status says how each stands.", returns = Vec<Registration>, example = crate::examples::add_many)]
    AddMany {
        node: Vec<u8>,
        accounts: Vec<Addition>,
    },
    #[tool_op(ends = at_once, description = "Sent by itself: moves the calls of a provider that wait on chain, a page at a time, to the account that may take each now, and ends those no account is left for. Every op that changes an account, a reading or a call's end does the same, and it books itself while more remain. Any account, or a node an account claimed, may.", example = crate::examples::unroutable)]
    Unroutable { provider: String },
    #[tool_op(ends = later, description = "Sent by the screen or client that signs an account in: add a new account with a name everybody reads, never replacing one that stands. It takes the account sealed as Add does, and the name the computer sealed stays the account's key. Keep a login's email out of label, since it is public. Its end is the computer's word: ready, or failed and why; Status says how it stands.", example = crate::examples::register)]
    Register {
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
        label: String,
    },
    #[tool_op(ends = at_once, description = "Change the name everybody reads of an account the sender added: provider and name as Status answers them, and number that row's registration, or no number for the one that stands now. An empty label shows its first name again. The login, the order, the limits and the usage stay.", example = crate::examples::label)]
    Label { account: Registered, label: String },
    #[tool_op(ends = at_once, description = "The node an account is on alone, by its key: up to a page of accounts it opened and checked against the provider, name and kind declared, each ready or failed. A replaced registration is ignored.", example = crate::examples::checked)]
    Checked(Vec<(Registered, State)>),
    #[tool_op(ends = at_once, description = "The node a call was given to alone, by its key: one attempt's events, up to a page, or its outcome, with what it learned of the account. Only this attempt finishes the call, and only the same registration takes its evidence. Refused lapses the account until it is added again. RefusedAccess names a login’s first access by when it ends, RefusedRenewal a replacement by its renewal number. Model asks for renewal at once on a refusal, unless already renewing or the provider has yet to accept the replacement. A refusal of a superseded access leaves the login alone and the call goes on. Unsent says nothing was sent as this account, and why: the call goes to another ready account that has not said so of it, and fails with the reason when none is left; gone says the node holds the account no more, which fails the account until it is added again. Returns whether whoever asked has had enough of the answer, which only events say: its node then ends it after the call that landed last, by Rested.", returns = bool, example = crate::examples::report)]
    Report { attempt: Attempt, report: Report },
    #[tool_op(ends = at_once, description = "A node model runs on alone, by its key, of its own accounts: up to a page of the readings model asked for, each with the registration and revision as given. An earlier reading never replaces a later one.", example = crate::examples::measured)]
    Measured(Vec<Measurement>),
    #[tool_op(ends = at_once, description = "Request for a call that needs what only some accounts can do, such as drawing a picture: model asks only accounts whose kind can. A program alone.", example = crate::examples::request_for)]
    RequestFor {
        provider: String,
        capability: Capability,
        head: Head,
        body: Vec<BlobId>,
        delivery: Delivery,
    },
    #[deprecated(
        note = "send nothing: halo tells model by itself of a computer that runs it no more or takes less of its work"
    )]
    #[tool_op(ends = at_once, description = "Does nothing. Code of model on a computer from before halo told it of its computers sent this as it loaded.")]
    Hear = 30,
    #[tool_op(ends = at_once, description = "Sent by itself: model's own scheduled run alone, which the login’s node books when it says what it holds. It asks the login's node to check it, which renews its access and reads its usage.", example = crate::examples::renew)]
    Renew { account: Registered, at: u64 } = 32,
    #[tool_op(ends = at_once, description = "The node a login is on alone, by its key: the provider refused to renew it, and why. The account is out of use at once until it is added again, and the calls that wait go to another. A replaced registration is ignored.", example = crate::examples::lapsed)]
    Lapsed { account: Registered, why: String },
    #[tool_op(ends = at_once, description = "The node a login is on alone, by its key: which access of that login it holds, by when it ends, and when to renew it, both in Unix milliseconds. model asks it to check the login in the first block past that moment. A login that lapsed because its provider refused an earlier access is ready again. Ignored once a numbered renewal stands, for a replaced registration or for an account that lapsed until added again.", example = crate::examples::holds)]
    Holds {
        account: Registered,
        ends: u64,
        renews_at: u64,
    },
    #[tool_op(
        ends = at_once,
        description = "Sent by itself: the next page of what model's rows from earlier builds need. An upgrade starts it and model books each next page. Writes nothing once every move is done. Any account, or a node an account claimed, may."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Have model ask one account of a provider before another, both by name: a member of the network's owners group alone (Owners). It moves to right before of and every other keeps its place; where it is asked before of already, nothing changes. It moves new conversations alone: one that another account still holds goes on there until it is summarized or was left for too long, so calls still go to that account for a while. An account that cannot answer now, or is in its last percent, goes back to the end at the next call, so move it once it is ready again. Refused as not_found naming the one that is gone.", example = crate::examples::ahead)]
    Ahead {
        provider: String,
        name: String,
        of: String,
    },
    #[deprecated(note = "model runs no program and hands no work to one")]
    #[tool_op(ends = at_once, description = "Refused: model runs no program and hands no work to one.", returns = crate::handed::Done)]
    Hand {
        owner: u64,
        work: crate::handed::Work,
        delivery: Delivery,
    },
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_op(ends = at_once, description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account.", returns = u64)]
    OpenSignIn {
        provider: String,
        account: on_chain::Joining,
        node: Option<Vec<u8>>,
        helper: Option<u64>,
    },
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_op(ends = at_once, description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account.")]
    FinishSignIn { number: u64, returned: String },
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_op(ends = at_once, description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account.")]
    ReportSignIn {
        number: u64,
        report: on_chain::SignInReport,
    },
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_op(ends = at_once, description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account.", returns = Registered)]
    AddKey {
        provider: String,
        account: on_chain::Joining,
        node: Vec<u8>,
        sealed: Vec<u8>,
    },
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_op(ends = at_once, description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account.")]
    AskLogin { account: Registered, to: [u8; 32] },
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_op(ends = at_once, description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account.")]
    ReportLogin {
        account: Registered,
        to: [u8; 32],
        named: on_chain::Named,
    },
    #[tool_op(ends = at_once, description = "Sent by itself: opens model's own halo lanes where halo does not list them yet, each at class client: `<model>/sign-in`, where a computer makes an account of what its holder sealed to it; `<model>/login`, where it tells whoever added an account which login it is; `<model>/live-model-feed`, over which an answer is heard as it forms; and `<model>/talk`, where a person's app tells a computer the words of a request that stands encrypted. model opens them as a network founds, adds or upgrades it, and a computer that starts running model where halo lacks one. Any account, or a node an account claimed, may.", example = crate::examples::open_lanes)]
    OpenLanes,
    #[tool_op(ends = later, description = "Add an account to a computer model runs on, naming its provider, a word Adapters lists: as Add does, or as Register does where label is given, which refuses a name that is taken. base is one of the addresses Adapters has for that provider. Where it has none, as for a model server on a computer of your own, base is that server's address as the account's computer calls it, and that computer's owner alone sends this, as for any address inside that computer. An account that needs nothing has the kind none and an empty sealed, so this op is the whole of it (the guide's ### A model on a computer of your own); any other is sealed as Add says. Its end is the computer's word: ready, or failed and why; Status says how it stands.", example = crate::examples::join)]
    Join {
        provider: String,
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
        label: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Choose the program that calls a provider for the network's accounts of it, its adapter: a member of the owners group (Owners) alone, refused while none is named. chosen names the program and the code it runs now, as programs Program answers it, which you read before you turn it on: an adapter is shown no key and sends nothing itself, but it reads every conversation asked of that provider and writes what its model is heard to say. An update of a program held by anyone but model's own holder turns it off until an owner chooses its new code. chosen null goes back to the one of model's own publisher, <publisher>/model-adapter-<provider>, which is on wherever it runs and has the holder model has. The guide's ## Write an adapter says how one is made.", example = crate::examples::adapt)]
    Adapt {
        provider: String,
        chosen: Option<Chosen>,
    },
    #[tool_op(ends = at_once, description = "The node a login is on alone: which renewal it holds, numbered from one on this registration, when its access ends and when to renew it, both in Unix milliseconds. A newer renewal replaces the refused access even when it expires sooner. Older renewals and replaced registrations are ignored.", example = crate::examples::renewed)]
    Renewed {
        account: Registered,
        number: u64,
        ends: u64,
        renews_at: u64,
    },
    #[tool_op(ends = at_once, description = "The node a login is on alone: its early renewal ended without a new access token or a refusal of the refresh token. Name the access still held by its renewal number (null before the first), its expiry and its ordinary renewal time in Unix milliseconds. Only the matching early refusal on this registration stands. The owner is told and calls refused on that access go to another account or fail. The ordinary renewal can still bring the login back.", example = crate::examples::unrenewed)]
    Unrenewed {
        account: Registered,
        number: Option<u64>,
        ends: u64,
        renews_at: u64,
    },
    #[tool_op(ends = at_once, description = "Sent by itself, by the computer a request was given to whose words stand encrypted: an app of the person's told it them, and it answers this request and the later ones of the same talk by them until OwnForgotten, or until whoever asks says that the talk rests. upto says that it was told what the person said since the request was asked, that many of it from the first, beside what it has; null: all of the talk's words. Refused where it has them already. The words wait in a file on that computer's disk until its run that answers takes them, under a key that key holds sealed to that computer alone.", example = crate::examples::own_told)]
    OwnTold {
        attempt: Attempt,
        key: Vec<u8>,
        upto: Option<u64>,
    },
    #[tool_op(ends = at_once, description = "Sent by itself, by a computer that was told the words of an agent's talk at the block since: it has them no more, as once the talk rests, after it started again, or where a request holds words it was not told. files is how many of the files OwnDue names it has removed. Where it was told more meanwhile all of them stay named, and it says so again once it removed that too. An app of the person's tells the next request, and those that are open, anew.", example = crate::examples::own_forgotten)]
    OwnForgotten {
        agent: abi::AccountNumber,
        talk: String,
        since: u64,
        files: u64,
    },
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unreached {
    pub provider: String,
    pub name: String,
    pub at: u64,
    pub why: String,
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
    #[ask(Reply::Accounts(PageResponse<crate::Held>))]
    #[tool_query(description = "Every account, by provider and name: its computer, base, kind, who added it, whether it waits for its computer, is ready, lapsed (signed out, or its key refused) or failed, and until when it is limited, in Unix milliseconds. Status says more of each. A page at a time.", example = crate::asks::accounts)]
    Accounts { page: PageRequest },
    #[ask(Reply::Node(PageResponse<crate::Held>))]
    #[tool_query(description = "The accounts one computer holds, by its key, as Accounts says them: what stops answering when that computer is off. A page at a time.", example = crate::asks::node)]
    Node { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Sealed(PageResponse<Sealed>))]
    #[tool_query(description = "The accounts added to a node that it has not taken yet, each sealed to its key, a page at a time: what its placed code opens.", example = crate::asks::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Ready(u64))]
    #[tool_query(description = "How many of a provider's accounts a call to it may be named to now: the unlimited ones, or with none, the one whose limit ends soonest. 0 with a call waiting is what Standstill explains.", example = crate::asks::ready)]
    Ready { provider: String } = 6,
    #[ask(Reply::Usage(PageResponse<crate::AccountUse>))]
    #[tool_query(description = "How much of each account is used up, as its provider last said it: of each window, used in millionths (130000 is 13% used, 1000000 all of it) and reset, the Unix milliseconds it fills up again at (0 for none); or why it could not be read, and when it was read (0 for never). A key paid by the call has no window. AskUsage has them read again. The counters by name count confirmed uses and limits. A page at a time.", example = crate::asks::usage)]
    Usage { page: PageRequest } = 9,
    #[ask(Reply::Answerers(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The computers that answer model calls now, by key, a page at a time: each runs model and holds at least one account. Empty means no agent can answer. A computer whose accounts span two pages is answered on both.", example = crate::asks::answerers)]
    Answerers { page: PageRequest },
    #[ask(Reply::Calls(PageResponse<Call>))]
    #[tool_query(description = "The calls named to a computer and not answered yet, a page at a time. Calls that stay here belong to a computer that is off or gone.", example = crate::asks::calls)]
    Calls { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Opener(Option<[u8; 32]>))]
    #[deprecated(
        note = "no picture is sealed to the computers that answer models, so no key opens one"
    )]
    #[tool_query(
        description = "Refused: no picture is sealed to the computers that answer models, so no key opens one."
    )]
    Opener,
    #[ask(Reply::Order(Vec<String>))]
    #[tool_query(description = "A provider's account names in the order model asks them, the first that can answer taking every call but those of conversations another still holds. Order and Ahead move one, and model sends one that cannot answer, or is in its last percent, to the end; any the order does not list come last, by name.", example = crate::asks::order)]
    Order { provider: String },
    #[ask(Reply::Owners(Option<u64>))]
    #[tool_query(description = "The ownership group whose members alone order model's accounts: the network's owners (ownership's Owners); null while ownership names none.", example = crate::asks::owners)]
    Owners,
    #[ask(Reply::Availability(crate::Availability))]
    #[tool_query(description = "For a program that asks a provider, before it asks: how many accounts can answer now; otherwise an account still opening, a usage reading to wait for, the earliest reset in Unix milliseconds (null if unknown), a failure or an empty pool. Known goes by the last reading. Refresh asks for a fresh check of logins: on NeedsUsage send AskUsage once and query with After that height. Standstill answers the same question in words for whoever waits.", example = crate::asks::availability)]
    Availability { provider: String, usage: UsageCheck },
    #[ask(Reply::Queued(PageResponse<halo_queue::Queued>))]
    #[tool_query(description = "The calls no computer has yet, oldest first, a page at a time: each call's id, its requester, its ask and delivery, and the height it began to wait at. They go on by themselves once an account can take them.", example = crate::asks::queued)]
    Queued { page: PageRequest },
    #[ask(Reply::Status(PageResponse<crate::AccountStatus>))]
    #[tool_query(description = "Everything known of each account: who added it (owner), its public name, how it stands, until when it is refused, when it was last used and read, and its windows of usage. Times are Unix milliseconds, 0 or the largest number for unknown; usage is in millionths. registration is the number Label takes. Order says which is asked first, and harness's ProviderModels which models a provider has. Reading it asks no provider. A page at a time.", example = crate::asks::status)]
    Status { page: PageRequest },
    #[ask(Reply::Limits(PageResponse<crate::LimitReason>))]
    #[tool_query(description = "Which accounts their provider refuses now, until when (Unix milliseconds) and which window it said was full (item, as Usage names it; null where it named none), with its words. null says only that nothing is refused now: how much is left is in Usage. A page at a time.", example = crate::asks::limits)]
    Limits { page: PageRequest },
    #[ask(Reply::AvailabilityFor(crate::Availability))]
    #[tool_query(description = "Availability of the accounts whose kind can do one thing, such as drawing a picture.", example = crate::asks::availability_for)]
    AvailabilityFor {
        provider: String,
        capability: Capability,
        usage: UsageCheck,
    },
    #[ask(Reply::Ways(PageResponse<crate::sign_in::Offered>))]
    #[tool_query(description = "How a person can give the network an account, by provider: a key the provider issues (plan false) or a subscription they sign in to (plan true, with the provider's terms where it names any). WaysToAdd has those too that ask for more than a key. The provider here is the one an AI accounts link names. A page at a time.", example = crate::asks::ways)]
    Ways { page: PageRequest },
    #[ask(Reply::DeliveringCalls(PageResponse<halo_queue::OpenCall>))]
    #[tool_query(description = "For the program that asked: its calls with this streaming delivery that are still open, a page at a time, each with its id, the node it is named to (null while it waits in the queue) and the height it was named or began to wait at.", example = crate::asks::delivering_calls)]
    DeliveringCalls {
        requester: ProgramId,
        delivery: Delivery,
        page: PageRequest,
    } = 22,
    #[ask(Reply::Unreached(PageResponse<crate::Unreached>))]
    #[tool_query(description = "The accounts whose computer could not send their last call, each with when (Unix milliseconds) and why: its access expired, or no connection to its provider opened, which is mostly that computer's own internet. Such an account is asked again and leaves the list once its provider answers it. A page at a time.", example = crate::asks::unreached)]
    Unreached { page: PageRequest },
    #[ask(Reply::WaysIn(PageResponse<crate::sign_in::Offered>))]
    #[tool_query(description = "Ways, with each way's name and terms in the first of languages (tags such as ko-KR, most wanted first) that model is written in, and as Ways words them where it is written in none.", example = crate::asks::ways_in)]
    WaysIn {
        languages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::LinkGlances(::store::glance::Glances))]
    #[tool_query(description = "What stands now, for whoever reads it, at what a reader's links name, a page at a time: with an empty path, the accounts whose access lapsed, which the one who added each signs in again, as the few words that fit beside this program's name, whether a person's hand is wanted (due), something goes on (works) or neither (rests), and the accounts the words count; null for every other path and when there is nothing to say. An omitted limit returns one reference.", example = crate::asks::link_glances)]
    LinkGlances(::store::glance::LinkGlances),
    #[ask(Reply::WaysHanded(PageResponse<crate::sign_in::Offered>))]
    #[deprecated(note = "model hands no work to a program, so no account is added for it")]
    #[tool_query(description = "Always empty: model hands no work to a program.")]
    WaysHanded {
        languages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::SignIns(Vec<crate::on_chain::SignIn>))]
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_query(
        description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account."
    )]
    SignIns { opener: u64 },
    #[ask(Reply::Login(Option<crate::on_chain::Login>))]
    #[deprecated(
        note = "a key is added, and a login signed in or in again, in Agents under AI accounts. The app hands it to its node over halo"
    )]
    #[tool_query(
        description = "Refused: the account holder adds a key, and signs a login in or in again, in Agents under AI accounts. The app hands it to its computer without the chain. Send them the link in the guide's ## Adding an account."
    )]
    Login { provider: String, name: String },
    #[ask(Reply::Panels(Vec<abi::open::Open<notifier_trait::Panel>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to whoever may read the account it is for: how much is left of the network's accounts, as a phone's home screen shows it. Those that answer calls now come first, in the order calls take them, then the limited ones by when each is full again, then those that must be signed in again; the count is how many answer now, of how many. What is left is the window an account runs out of first. No panel where the network has no account.", example = crate::asks::panels)]
    Panels(notifier_trait::PanelsFor),
    #[ask(Reply::Standstill(Option<Open<crate::Standstill>>))]
    #[tool_query(description = "Why no account of a provider answers a call now, and what ends it: ask it first when agents fall silent together. null while one answers or soon may (it is being checked, or its login renewed). limited is there where some account works and each that does is full: until is when the first may be asked again, in Unix milliseconds, null where its provider didn't say. out is the accounts out of use until somebody acts, each with who added it (owner), its label, its kind and why: a login that lapsed is signed out, a key that lapsed was refused, and one that failed never worked or runs on no computer. With neither, the network has no account of that provider. Whoever added an account puts it back in use, and anybody may add another, by the links in the guide's ## Adding an account. Calls that wait go on by themselves once an account can take them; which conversations wait is harness's WaitsOnProvider.", example = crate::asks::standstill)]
    Standstill { provider: String },
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as model reported it (to who added an account, while that account is out of use: which, why, and what ends it); null once it is in use again.", example = crate::asks::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::LiveFeed(Option<crate::feed::LiveFeed>))]
    #[tool_query(description = "Where the answer to a program's open call is heard as it forms: the lane, the node that answers, and what to ask it there, as a view's lane.follow takes them. The call is named by its streaming delivery, as DeliveringCalls names it. Null while none is named to a node, or where the one that is lets nobody hear it (its ask's header x-harness-forming says who may). Ask it of the program whose answer it is: harness's LiveFeeds.", example = crate::asks::live_feed)]
    LiveFeed {
        requester: ProgramId,
        delivery: Delivery,
    },
    #[ask(Reply::MayHear(Option<abi::Scheme>))]
    #[tool_query(description = "Whether the account a key acts as may hear one attempt at a call on one node: the key's scheme, by which the node checks its signature, or null, also once the call ended or went to another node. What a node asks before it lets a listener in.", example = crate::asks::may_hear)]
    MayHear {
        call: u64,
        turn: u64,
        node: Vec<u8>,
        key: Vec<u8>,
    },
    #[ask(Reply::SignIn(Option<crate::sign_in::Opening>))]
    #[tool_query(description = "For a client that signs a person in: the page a plan's sign-in opens for the PKCE challenge (base64url SHA-256 of the verifier), state and nonce it drew, and the loopback address it returns to on their computer (empty: the page shows a code to paste); null for a way that is no plan. The address or code that comes back goes, sealed with the verifier, to the computer's sign-in lane and never into an op or a message.", example = crate::asks::sign_in)]
    SignIn {
        provider: String,
        way: String,
        challenge: String,
        state: String,
        nonce: String,
    },
    #[ask(Reply::InShort(PageRows<Open<crate::AccountInShort>>))]
    #[tool_query(description = "Each account in one line of plain values: how it stands (full is ready and refused until a window is full again), how much is used of the window it runs out of first, in millionths, when that one is full again, in Unix milliseconds, how many answers and refusals there have been of it, and when the answer of it that is open longest was asked of its computer (open_since), in Unix milliseconds, null while none is open. What a figure of the accounts is read from; Status says all there is of each. A page at a time.", example = crate::asks::in_short)]
    InShort { page: PageRequest },
    #[ask(Reply::HowManyWait(u64))]
    #[tool_query(description = "How many calls no computer has yet, however many that is. Queued answers them.", example = crate::asks::how_many_wait)]
    HowManyWait,
    #[ask(Reply::Adapters(PageResponse<Open<Adapter>>))]
    #[tool_query(description = "Every AI provider a program of this network calls, or was chosen to call, a page at a time: the provider's word, the program its calls go by, whose name an agent's settings give as the provider, or null and in off why none does and what ends that, what people know its models by (product), how the ids of its models tell which is the newest (naming), and the ways to have an account of it, each with its address (null where whoever adds one says it) and what the account holds: nothing, a key or a sign_in.", example = crate::asks::adapters)]
    Adapters { page: PageRequest },
    #[ask(Reply::AdapterOf(AdapterOf))]
    #[tool_query(description = "The program that calls a provider and the code it may do it as, or why none does. The node that holds an account runs that very code beside itself, and asks it to put each call in the provider's words and to read what comes back.", example = crate::asks::adapter_of)]
    AdapterOf { provider: String },
    #[ask(Reply::UnderWay(PageRows<Open<crate::CallUnderWay>>))]
    #[tool_query(description = "The answers that are open right now, account by account and each one's oldest first: which account each is asked of, and the account it is for (asker), an agent most often. It says which accounts are at work and for whom; an account that is ready and not here has nothing to do. A list of models or a login's name is read by a call too, and is no answer. Calls that wait for an account are Queued's. Empty while no call is under way. A page at a time.", example = crate::asks::under_way)]
    UnderWay { page: PageRequest },
    #[ask(Reply::WaysToAdd(PageResponse<Open<crate::sign_in::WayToAdd>>))]
    #[tool_query(description = "Every way a person can give the network an account, by provider, in the first of languages (tags such as ko-KR, most wanted first) that it is said in. gives is what they give: a key the provider issues, or a sign-in on its page, to a subscription or to an account there that makes a key. terms is what the provider holds whoever adds one to, said to them before they add it. blanks is what the way asks for beside the key, since that provider gives each customer an address of their own: each with what the provider's page calls it and an example. The provider here is the one an AI accounts link names. A page at a time.", example = crate::asks::ways_to_add)]
    WaysToAdd {
        languages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::OwnRounds(PageRows<Open<crate::talk::OwnRound>>))]
    #[tool_query(description = "The requests of a person's agents that wait for an app of that person's to tell a computer their words, since those stand encrypted: which agent asks (own.agent), what the words were said in (own.of), and at, the computer that answers, null while every account that may is at its limit. An app of the person's that is open does the rest by itself, and the computer answers the later requests of the same talk by what it was told: is_told says that it has the words. So one that stays here with a computer named and is not told waits for the person to open their app. A page at a time.", example = crate::asks::own_rounds)]
    OwnRounds {
        person: abi::AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::MayTell(Option<crate::talk::Telling>))]
    #[tool_query(description = "Whether the account a key acts as may tell one attempt's words to one node: the key's scheme, by which the node checks its signature, with the call and the attempt, or null, also once the call ended or went to another node. What a node asks before it takes a request's words.", example = crate::asks::may_tell)]
    MayTell {
        call: u64,
        turn: u64,
        node: Vec<u8>,
        key: Vec<u8>,
    },
    #[ask(Reply::OwnDue(crate::talk::Now))]
    #[tool_query(description = "What a computer that was told the words of an agent's talk at the block since has to answer of it now: due is each open request of the talk given to it, with the attempt and the key its answer is encrypted for, and null once it has to let go of the words: the talk rests, they were told anew, or the program that asked runs the agent no more, as while the agent is paused. files is the key of each file it was told them by, in that order, as OwnTold has it, until it says by OwnForgotten that it removed them.", example = crate::asks::own_due)]
    OwnDue {
        node: Vec<u8>,
        agent: abi::AccountNumber,
        talk: String,
        since: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Accounts(PageResponse<Held>),
    Node(PageResponse<Held>),
    Sealed(PageResponse<Sealed>),
    Ready(u64) = 6,
    Usage(PageResponse<AccountUse>) = 9,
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
    DeliveringCalls(PageResponse<halo_queue::OpenCall>) = 22,
    Unreached(PageResponse<Unreached>),
    WaysIn(PageResponse<crate::sign_in::Offered>),
    LinkGlances(::store::glance::Glances),
    WaysHanded(PageResponse<crate::sign_in::Offered>),
    SignIns(Vec<crate::on_chain::SignIn>),
    Login(Option<crate::on_chain::Login>),
    Panels(Vec<abi::open::Open<notifier_trait::Panel>>),
    Standstill(Option<Open<crate::Standstill>>),
    Words(Option<Box<notifier_trait::Words>>),
    LiveFeed(Option<crate::feed::LiveFeed>),
    MayHear(Option<abi::Scheme>),
    SignIn(Option<crate::sign_in::Opening>),
    InShort(PageRows<Open<AccountInShort>>),
    HowManyWait(u64),
    Adapters(PageResponse<Open<Adapter>>),
    AdapterOf(AdapterOf),
    UnderWay(PageRows<Open<CallUnderWay>>),
    WaysToAdd(PageResponse<Open<crate::sign_in::WayToAdd>>),
    OwnRounds(PageRows<Open<talk::OwnRound>>),
    MayTell(Option<talk::Telling>),
    OwnDue(talk::Now),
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
