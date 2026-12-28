//! The model extension's ops: the accounts of one network pool, each added sealed to a node model
//! runs on and kept ready, lapsed or failed by that node, a model call harness asks in the harness
//! wire, and the answers, events, ends, limits and usage reads nodes send back.
mod asks;
mod evidence;
mod examples;
pub mod feed;
pub mod handed;
pub mod login;
pub mod sign_in;
mod standstill;
mod status;
pub mod usage;

use ::program::ProgramId;
use abi::BlobId;
use abi::open::Open;
pub use abi::role::halo::http::{Head, Response};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use evidence::*;
pub use halo_queue::{
    Answer, CUT, Call, Delivery, End, Event, NODE_LOST, OpenCall, Queued, REJOINED, Row, WITHDRAWN,
};
pub use standstill::{LimitReached, OutOfUse, Standstill};
pub use status::AccountStatus;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/model";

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
    "The network's AI accounts: every API key and subscription login (Claude, ChatGPT, Gemini and others) that answers its agents' model calls, in one pool. Use it to find one by name (Status), rename, order or remove it, or see which are ready or limited when agents stall (which models a provider has is harness's provider_models) and how much of a subscription is used up and when it fills up again (Usage: used is in millionths, so 130000 is 13% used and 87% left). To add an account by a plan's sign-in, or sign a lapsed one in again, send OpenSignIn, give the page it opens to whoever has the login and send FinishSignIn the code they bring back. An account belongs to whoever signs its op, so for a person's send OpenSignIn with helper naming you and ask them through approvals to sign it. A key goes by AddKey, sealed on its holder's own computer: never ask for a key in a message, which all can read. The guide's ## Adding an account has every step. Model calls answered from one network pool of provider accounts: an account is added to any node model is placed on, sealed to that node's key, and is of the provider its base calls; the node keeps it ready, lapsed or failed, and a login whose access the provider refused is ready again once its node holds a later one. harness asks a provider in the harness wire and model assigns the call at once to the node of the first account in the provider's order (each added at its end, moved by the owners group's Order) that may answer it now, whatever account the call names, so calls stay on one account until its provider limits it or reports a full account-wide usage window, and that node's answer, events and end answer the call; an account that cannot answer goes to the end of the order once another takes over, so one that comes back waits its turn and never takes the calls back; an account the provider limits is passed over until its reset, a later confirmed use or a later usage reading that shows room in the window it was limited by, and is given a call only when no unlimited account is ready and its limit ends soonest; a call arriving while no account may answer it but one is still being checked, a call a login gave back because its access was refused while it is being renewed, and a call its account gave back (limited, refused, lost before it delivered anything, or on a node that lost model's placement) while no other unlimited account is ready, waits on chain, named to no node, and model assigns it with the write that lets an account take it; a waiting call ends as no ready account once no account can take it, and otherwise a call stays open until its node answers, fails or loses it or its requester withdraws it, and no number of blocks ends it."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = later, description = "Add an account to a node model is placed on, or add one you added again, which replaces it and moves it to that node: its name, the base it calls (api.anthropic.com is anthropic; api.openai.com and chatgpt.com are openai; generativelanguage.googleapis.com is google), its kind, and the account itself (credential included) sealed to the node's key: an age file to that ed25519 key of the borsh of this program's id and the account's JSON bytes, `name` and `base` as here, `auth` (`\"none\"`, `{\"key\": {\"header\": .., \"value\": ..}}` or a login's `{\"grant\": ..}`, of the kind named) and, where every call carries more, `headers` as [name, value] pairs, and `owner`, the number of the account that sends this op, since sealed bytes are public and hold good for nobody else. OpenSignIn and AddKey make the account for you. A name another account added is refused. It joins the one pool once the node takes it; a replaced account takes no call until then, and calls that no account can take wait for one. Its end is the node's word: ready, or failed and why.", example = crate::examples::add)]
    Add {
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Remove an account: the account that added it alone. The node drops its credential.", example = crate::examples::remove)]
    Remove { provider: String, name: String },
    #[tool_op(ends = at_once, description = "A calling program asks a provider: an account it prefers, which model ignores and keeps only for the wire, the harness wire's head and body parts, how the answer is delivered, and a wait model no longer reads. The ask goes to the provider as the caller wrote it, with nothing about the pool's accounts added. The call answers with the provider's answer, or with how its node, its requester or halo ended it.", example = crate::examples::request)]
    Request {
        provider: String,
        prefer: Option<String>,
        head: Head,
        body: Vec<BlobId>,
        delivery: Delivery,
        wait: Option<u64>,
    } = 4,
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed, asks the nodes model is placed on to read each held account's usage from its provider, independently of the read-only account status.", example = crate::examples::ask_usage)]
    AskUsage = 13,
    #[tool_op(ends = at_once, description = "The program that asked a call ends it, as it no longer wants it, naming it by the delivery it asked for: each of its open calls delivered so answers it withdrawn, and what their nodes send for them later is dropped. A program that may want to end a call it is answered whole asks it with Named; one asked with Whole is named by nothing.", example = crate::examples::withdraw)]
    Withdraw { delivery: Delivery } = 15,
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed, for a node halo says holds model's placement no more: up to limit of the calls still named to it go to another unlimited ready account (or wait for one while an account is being checked), or, once one sent events or with none ready, end lost by their node. Refused while the node holds the placement, whose calls end by what it sends. It also does, for every provider, what Unroutable does once the node left, whether or not a call is still named to it. halo has the scheduler run it once a computer is off its list: then the accounts sealed to that computer go too, which no other can open, limit of them a run, and finding none is no failure.", example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 },
    #[tool_op(ends = at_once, description = "Give a node model is placed on the secret of the opener key, sealed to that node's key: another node model is placed on sends it with its own key, or the node's owner does. Refused unless key is the opener key now; the node keeps the secret only if it is that key's. While no node model runs on holds an opener key and the validators' vote names none, a node model is placed on gives itself one it drew, which is the opener key from then on.", example = crate::examples::opener)]
    Opener {
        node: Vec<u8>,
        key: [u8; 32],
        sealed: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Move an account to a place in its provider's order, 0 the first: a member of the owners group (Owners) alone, refused while none is named. model asks a provider's accounts in that order, each added at its end and keeping its place when added again; a place past the end is the end. model itself moves an account that cannot answer (limited, out of its usage window, lapsed, failed, or on a node that runs model no more) to the end once another behind it can, and it waits its turn there after it can answer again, so one moved ahead before then goes back to the end; a login whose renewal is under way keeps its place.", example = crate::examples::order)]
    Order {
        provider: String,
        name: String,
        at: u64,
    },
    #[tool_op(ends = at_once, description = "The program that asked a call waits on it again from this run, naming it by the delivery it asked for: the call answers this op as it would have answered Request, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so. A call answered whole is named only when it was asked with Named; one asked with Whole is named by nothing.", example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery } = 20,
    #[tool_op(ends = later, description = "Add sealed accounts on one node in order. Returns one result per input: added, kept (you already own this provider and name, nothing replaced), or rejected with the reason if that entry allows failure. A rejection without allow_failure refuses the whole request. Use Add to replace an account. It ends once the node said of each account added whether it is ready.", returns = Vec<Registration>, example = crate::examples::add_many)]
    AddMany {
        node: Vec<u8>,
        accounts: Vec<Addition>,
    },
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed, moves, a page at a time, the calls of a provider that wait on chain: each is assigned to the node of the account that may take it now (for a call an account gave back, an unlimited ready account other than that one). A call an account gave back is failed once no unlimited ready account but that one is left; every other call waits while its provider has an account registered, whatever its state, and is failed once none is. It books itself for the next block while more remain. Every op that changes an account, a usage reading or an attempt's end does the same, and so does Lost.", example = crate::examples::unroutable)]
    Unroutable { provider: String },
    #[tool_op(ends = later, description = "Add a new account with a public display name, without replacing an existing login. The name the device sealed stays the account's key. Never include a login address in the public label. Its end is the node's word: ready, or failed and why.", example = crate::examples::register)]
    Register {
        node: Vec<u8>,
        name: String,
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
        label: String,
    },
    #[tool_op(ends = at_once, description = "Change the public display name of a registration you added: provider and name as they stand in the account Status answers, and number that row's registration, or no number for the one that stands now. An empty label shows its original name. Does not replace the login or change the account order, limits or usage.", example = crate::examples::label)]
    Label { account: Registered, label: String },
    #[tool_op(ends = at_once, description = "The holding node reports up to one halo page of registrations it opened and checked against the declared provider, name and credential kind, ready or failed. A replaced registration is ignored.", example = crate::examples::checked)]
    Checked(Vec<(Registered, State)>),
    #[tool_op(ends = at_once, description = "The assigned node delivers one attempt's events (up to a halo page) or outcome, including what it learned about the account. Only this attempt can finish the call, and only the same registration can receive its evidence. Refused lapses the account until it is added again. RefusedAccess names the access of a login the provider refused by when it ends: while the login is being renewed, or once its node holds a later access, the call waits or goes on and the renewal decides, else the login lapses until its node holds a later one. Unsent says nothing was sent as this account, and why: the call goes to another ready account that has not said so of it, and fails with the reason when none is left; gone says the node holds the account no more, which fails it until it is added again.", example = crate::examples::report)]
    Report { attempt: Attempt, report: Report },
    #[tool_op(ends = at_once, description = "A holding node returns up to one halo page of the readings model asked for, with each registration and revision as assigned. Earlier readings do not replace later evidence.", example = crate::examples::measured)]
    Measured(Vec<Measurement>),
    #[tool_op(ends = at_once, description = "A calling program asks a provider for a call that requires a specific account capability (such as image generation): model routes the call only to accounts of that provider whose credential kind supports the capability, keeping the same queue and delivery rules as Request.", example = crate::examples::request_for)]
    RequestFor {
        provider: String,
        capability: Capability,
        head: Head,
        body: Vec<BlobId>,
        delivery: Delivery,
    },
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed: model names Lost to halo as the op it hears each node that stops running it by. model's placed code sends it when it loads and halo names no such op for model yet.", example = crate::examples::hear)]
    Hear = 30,
    #[tool_op(ends = at_once, description = "This program's own scheduled run alone, which Holds books: ask the login's node to check it, which renews its access and reads its usage.", example = crate::examples::renew)]
    Renew { account: Registered, at: u64 } = 32,
    #[tool_op(ends = at_once, description = "The node a login is on, with its own key, says its provider refused to renew it, and why: the account lapses at once, until it is added again, and the calls that wait go to another account. A replaced registration is ignored.", example = crate::examples::lapsed)]
    Lapsed { account: Registered, why: String },
    #[tool_op(ends = at_once, description = "The node a login is on, with its own key, says which access of that login it holds, by when it ends, and when it is to renew it (both ms since the epoch): model asks it to check the login in the first block past that moment, so no node watches blocks for it. A login that lapsed because its provider refused an earlier access is ready again. Said again, the later word stands. A replaced registration, or an account that lapsed until it is added again, is ignored.", example = crate::examples::holds)]
    Holds {
        account: Registered,
        ends: u64,
        renews_at: u64,
    },
    #[tool_op(
        ends = at_once,
        description = "The next page of what model's rows from earlier builds need. An upgrade starts it and model books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "Have model ask one account of a provider before another, both by name: a member of the owners group (Owners) alone, refused while none is named. Where name stands behind of, it moves to right before it and every other keeps its place; where it is asked before of already, nothing changes. So it says the same whatever moved since the order was read, where Order's place is one in the list its sender saw. Refused as not_found naming the one that is gone. Order says how model itself moves an account.", example = crate::examples::ahead)]
    Ahead {
        provider: String,
        name: String,
        of: String,
    },
    #[tool_op(ends = at_once, description = "Hand work to an account and be answered with it done: the prompt, the model that does it and, optionally, the commit it starts from. The account is one of a provider that is handed work and answers no turn (Google Antigravity, which WaysHanded lists), added by owner, the person who asked for the work: name only the person whose work this is, since it spends their plan's limits. The network takes your word for it, and everyone can see whom you named. The work is done on the account's node in a folder of its own, by the provider's own program, which may read and edit the files there but run nothing; the answer comes back with those edits as a patch. It takes as long as the model does. Refused at once when owner has no such account that can take it now, with why (none, limited until when, signed out), and never waits, moves to another account or is done twice: work whose node was lost fails and is handed over again only by whoever asked. The delivery is whole or named; Withdraw stops work asked with Named.", returns = crate::handed::Done, example = crate::examples::hand)]
    Hand {
        owner: u64,
        work: crate::handed::Work,
        delivery: Delivery,
    },
    #[tool_op(ends = later, description = "Start the sign-in of a plan (Claude, ChatGPT, Google Antigravity), to add an account by it (new: a way that Ways or WaysHanded lists with plan true, and what people call the account) or to sign in again one that lapsed (again: its name in Status; it keeps its label and its place). The node that will hold the login opens the page, which is this op's end and stands in SignIns too. Whoever has the login signs in there, and FinishSignIn takes what the page gives back. The account belongs to whoever signs this op. So for a person's account, new or lapsed, name yourself as helper and ask them through approvals to sign it; then read SignIns with them as the opener, give them the page, and finish it with the code they bring you. node is where the login will be held: left out, the account's own node, or the only one model runs on. Each opener's eight newest sign-ins are kept, and an older one is let go. Answers the sign-in's number.", returns = u64, example = crate::examples::open_sign_in)]
    OpenSignIn {
        provider: String,
        account: sign_in::Joining,
        node: Option<Vec<u8>>,
        helper: Option<u64>,
    },
    #[tool_op(ends = later, description = "Give back what a sign-in's page came to: the code it showed or, where it went on to an address of the signer's own computer that opens nothing, that whole address. From the sign-in's opener or helper alone. Its end is the node's word: the account is ready, or why it is not. A code its provider did not take leaves the page open, and signing in there once more gives another. The code is public here and worth nothing to anyone else, since the node trades it with a secret of its own.", example = crate::examples::finish_sign_in)]
    FinishSignIn { number: u64, returned: String },
    #[tool_op(ends = at_once, description = "The node of a sign-in alone, with its own key, says how it went on: its page, the account made and sealed to this node, why a code was not taken while the page still gives another, or why it is over. A sign-in let go meanwhile is ignored.", example = crate::examples::report_sign_in)]
    ReportSignIn {
        number: u64,
        report: sign_in::SignInReport,
    },
    #[tool_op(ends = later, description = "Add an API key as an account of whoever signs this op (new: a way that Ways lists with plan false, and what people call the account), or put it in the place of what one of their accounts holds (again: its name in Status). A key never stands in an op in the clear, so its holder seals it on their own computer, and nobody else asks for it or sees it: sealed is an age file to the key of node, one of those model runs on (halo's SlotsOf lists them), its ed25519 key read as X25519. Its plain bytes are the borsh of (this program's id, bytes), those bytes the borsh of (bound_to, the key's bytes), and bound_to is `<the number of the account that signs this op>/<provider>`, like 15/anthropic: sealed for another account it is refused. The node shows the key to its provider, which costs nothing, and its end is what came of that: ready, or failed where the provider refuses it. Ready is also the word where the provider gives no answer, and then the first call tells. Answers the account it became.", returns = Registered, example = crate::examples::add_key)]
    AddKey {
        provider: String,
        account: sign_in::Joining,
        node: Vec<u8>,
        sealed: Vec<u8>,
    },
    #[tool_op(ends = later, description = "Ask which login of its provider an account is, as the account that added it: its node asks the provider for the email and seals it, as an age file, to the X25519 key named here, whose holder alone can read it. Its end is that answer, which Login shows too. The key is of the asker's choosing and asking again puts another answer in its place, though the sealed bytes of each stay in the chain's history. number may be left out for the registration that stands now.", example = crate::examples::ask_login)]
    AskLogin { account: Registered, to: [u8; 32] },
    #[tool_op(ends = at_once, description = "The node an account is on, with its own key, answers AskLogin: the login's email sealed to the key asked with, or why its provider named none. An answer to a key that is asked with no more is ignored.", example = crate::examples::report_login)]
    ReportLogin {
        account: Registered,
        to: [u8; 32],
        named: login::Named,
    },
    #[tool_op(ends = at_once, description = "Any account, or a node an account claimed, opens model's own halo lane where halo does not list it yet: `<model>/live-model-feed`, over which an answer is heard as it forms, at class client. One already listed is left as it is. model opens it as a network founds, adds or upgrades it, and a node that places model sends this as it loads where halo lacks it.", example = crate::examples::open_lanes)]
    OpenLanes,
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
    #[tool_query(description = "Every account, by provider and name: its node, base, kind, the account that added it, whether it waits for its node, is ready, lapsed or failed, and the time in unix milliseconds it is limited until; a page at a time.", example = crate::asks::accounts)]
    Accounts { page: PageRequest },
    #[ask(Reply::Node(PageResponse<crate::Held>))]
    #[tool_query(description = "The accounts one node holds, as Accounts says them, a page at a time.", example = crate::asks::node)]
    Node { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Sealed(PageResponse<Sealed>))]
    #[tool_query(description = "The accounts added to a node that it has not taken yet, each sealed to its key, a page at a time: what its placement opens.", example = crate::asks::sealed)]
    Sealed { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Ready(u64))]
    #[tool_query(description = "How many of a provider's accounts a call to it may be named to now, each ready and held by a node model is placed on that has heard its calls: the unlimited ones, or with none, the one whose limit ends soonest; a call is taken from the queue while any is.", example = crate::asks::ready)]
    Ready { provider: String } = 6,
    #[ask(Reply::Usage(PageResponse<crate::AccountUse>))]
    #[tool_query(description = "Every account's usage as its provider last answered its node, or why the node could not read it, with when it read (0 for never): of each window, used is the share spent in millionths (1000000 is all of it) and reset the unix milliseconds it fills up again at (0 for none). And the original cumulative counters by name (historically 2xx answers, now confirmed successful uses, and provider limits); a page at a time.", example = crate::asks::usage)]
    Usage { page: PageRequest } = 9,
    #[ask(Reply::Answerers(PageResponse<Vec<u8>>))]
    #[tool_query(description = "The nodes that answer model calls now, each holding at least one account and with model placed on it, by key, a page at a time; a node whose accounts span two pages is answered on both.", example = crate::asks::answerers)]
    Answerers { page: PageRequest },
    #[ask(Reply::Calls(PageResponse<Call>))]
    #[tool_query(description = "The calls named to a node and not answered yet, a page at a time: what its placement answers.", example = crate::asks::calls)]
    Calls { node: Vec<u8>, page: PageRequest },
    #[ask(Reply::Opener(Option<[u8; 32]>))]
    #[tool_query(description = "The opener key: a picture meant for model is sealed to it, and only the nodes model is placed on hold its secret. The first node model runs on draws it, unless the validators' vote names one in model's params, which wins; null until one is drawn.", example = crate::asks::opener)]
    Opener,
    #[ask(Reply::Order(Vec<String>))]
    #[tool_query(description = "A provider's account names in the order model asks them, the first that can answer taking every call: each added at its end, moved by Order, and sent to the end by model once it cannot answer and another can; then any the order does not list, by name; at most the one page a call's pick reads.", example = crate::asks::order)]
    Order { provider: String },
    #[ask(Reply::Owners(Option<u64>))]
    #[tool_query(description = "The ownership group whose members alone order model's accounts: the network's owners (ownership's Owners); null while ownership names none.", example = crate::asks::owners)]
    Owners,
    #[ask(Reply::Availability(crate::Availability))]
    #[tool_query(description = "How many accounts can answer now; otherwise the opening or usage wait, earliest reset in Unix milliseconds (null if unknown), failure or empty pool. Known uses the last reading. Refresh requests a fresh check of logins: on NeedsUsage send AskUsage once and query with After that height, waiting on model writes while still needed.", example = crate::asks::availability)]
    Availability { provider: String, usage: UsageCheck },
    #[ask(Reply::Queued(PageResponse<halo_queue::Queued>))]
    #[tool_query(description = "The calls waiting in the queue, named to no node yet, oldest first, a page at a time: each call's id, its requester, its ask and delivery, and the height it began to wait at.", example = crate::asks::queued)]
    Queued { page: PageRequest },
    #[ask(Reply::Status(PageResponse<crate::AccountStatus>))]
    #[tool_query(description = "Shared account facts as of the query. Each row is one registration, not a promise to select it. Read Order for the order model asks them in. Named quota periods retain individual dates, extra provider fields are the last supplementary set. An inherited full-until has no matching old period left. Times are Unix milliseconds, zero reset and the maximum restriction mean unknown; usage is in millionths. Reading issues no provider requests. Which models a provider has is not here: harness's ProviderModels lists them.", example = crate::asks::status)]
    Status { page: PageRequest },
    #[ask(Reply::Limits(PageResponse<crate::LimitReason>))]
    #[tool_query(description = "Each account's limit as its provider stated it when it refused a call: until when the account is refused (unix milliseconds; null when it is not refused now) and which limit the provider said was hit (item: the window's name as its usage names it, null when the provider named none) with the provider's words; a page at a time. Null says only that nothing is refused now: how much is used up, and when it fills up again, is in Usage.", example = crate::asks::limits)]
    Limits { page: PageRequest },
    #[ask(Reply::AvailabilityFor(crate::Availability))]
    #[tool_query(description = "Same as Availability, filtered to accounts of provider whose credential kind supports capability (such as image generation).", example = crate::asks::availability_for)]
    AvailabilityFor {
        provider: String,
        capability: Capability,
        usage: UsageCheck,
    },
    #[ask(Reply::Ways(PageResponse<crate::sign_in::Offered>))]
    #[tool_query(description = "Every way a person gives model's pool an account, by provider: a key the provider issues (plan false) or a plan's browser sign-in (plan true, with the provider's terms when it names them), a page at a time. OpenSignIn starts a plan's sign-in, and AddKey adds a key.", example = crate::asks::ways)]
    Ways { page: PageRequest },
    #[ask(Reply::DeliveringCalls(PageResponse<halo_queue::OpenCall>))]
    #[tool_query(description = "The calls a program asked with this streaming delivery that are still open, a page at a time: each call's id, the node it is named to (null while it waits in the queue) and the height it was named to that node or began to wait at. Read by the delivery, so it costs the same however many calls other requesters have open; Delivering says only whether there is one, and Calls and Queued answer every requester's calls whole.", example = crate::asks::delivering_calls)]
    DeliveringCalls {
        requester: ProgramId,
        delivery: Delivery,
        page: PageRequest,
    } = 22,
    #[ask(Reply::Unreached(PageResponse<crate::Unreached>))]
    #[tool_query(description = "The accounts whose node could not send their last call, each with when (unix milliseconds) and why: its access expired, or no connection to its provider opened. Such an account keeps its place and is asked again; it leaves the list once its provider answers it. A page at a time.", example = crate::asks::unreached)]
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
    #[tool_query(description = "The ways a person adds an account that is handed work (Hand) and answers no agent's turn, worded as WaysIn words its own, which leaves these out. OpenSignIn starts one as any plan's sign-in, on a node whose model placement has the grant shell.", example = crate::asks::ways_handed)]
    WaysHanded {
        languages: Vec<String>,
        page: PageRequest,
    },
    #[ask(Reply::SignIns(Vec<crate::sign_in::SignIn>))]
    #[tool_query(description = "The sign-ins an account opened with OpenSignIn, the newest first and eight at most: each one's number, who may finish it beside its opener, the node and the account it is for, and its stage. Open holds the page to sign in on and, once a code was refused, why; signed_in names the account it became, whose own state is in Status.", example = crate::asks::sign_ins)]
    SignIns { opener: u64 },
    #[ask(Reply::Login(Option<crate::login::Login>))]
    #[tool_query(description = "What AskLogin last asked of an account: the key it is answered to and, once its node answered, the login's email as an age file to that key, or why its provider named none; null where nobody asked.", example = crate::asks::login)]
    Login { provider: String, name: String },
    #[ask(Reply::Panels(Vec<abi::open::Open<notifications_contract::Panel>>))]
    #[tool_query(description = "For the notifications role alone, which hands it to whoever may read the account it is for: how much is left of the network's accounts, as a phone's home screen shows it. Those that answer calls now come first, in the order calls take them, then the limited ones by when each is full again, then those that must be signed in again; the count is how many answer now, of how many. What is left is the window an account runs out of first. No panel where the network has no account.", example = crate::asks::panels)]
    Panels(notifications_contract::PanelsFor),
    #[ask(Reply::Standstill(Option<Open<crate::Standstill>>))]
    #[tool_query(description = "Why no account of a provider answers a call now, for whoever waits on one, and null while one can or soon may (it is being checked, or its sign-in renewed). limited is there where some account works and each that does has reached its limit: until is when the first may be asked again, in Unix milliseconds, and null where its provider didn't say. out is the accounts out of use until somebody acts, each with who added it (owner), its label, its kind and why: a grant that lapsed is signed out, a key that lapsed was refused, and one that failed runs on no node. With neither, the network has no account of that provider. Who added an account ends it with OpenSignIn for a grant and AddKey for a key, naming the account as again; anybody may add another by the same two ops (the guide's ## Adding an account). A call that waits goes on by itself once an account can take it. Which conversations wait is harness's WaitsOnProvider.", example = crate::asks::standstill)]
    Standstill { provider: String },
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as model reported it (to who added an account, while that account is out of use: which, why, and what ends it); null once it is in use again.", example = crate::asks::words)]
    Words {
        change: Box<notifications_contract::Reported>,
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
    SignIns(Vec<crate::sign_in::SignIn>),
    Login(Option<crate::login::Login>),
    Panels(Vec<abi::open::Open<notifications_contract::Panel>>),
    Standstill(Option<Open<crate::Standstill>>),
    Words(Option<Box<notifications_contract::Words>>),
    LiveFeed(Option<crate::feed::LiveFeed>),
    MayHear(Option<abi::Scheme>),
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
