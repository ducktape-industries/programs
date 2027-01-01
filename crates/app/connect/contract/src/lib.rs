//! The `connect` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]
pub mod examples;
mod guards;

pub use ::program::AccountNumber;
use abi::open::Open;
use awaits_role::{Answer, CallBrought, WorkEnd};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use guards::counts;
pub use store::{PageRequest, PageRows};

pub const PROGRAM: &str = "ducktape-industries/connect";

pub const LANE: &str = "ducktape-industries/connect/mcp";

pub fn issuer(origin: &str) -> String {
    format!("{}/v1/lane/{LANE}/http", origin.trim_end_matches('/'))
}

pub fn resource(issuer: &str) -> String {
    format!("{issuer}/mcp")
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Client {
    Registered {
        id: String,
    },
    Document {
        url: String,
        name: String,
        redirect_uris: Vec<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Agent {
    New { name: String, bio: Option<String> },
    Existing { account: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Asking {
    pub client: Client,
    pub redirect_uri: String,
    pub user: AccountNumber,
    pub agent: Agent,
    pub challenge: String,
    pub code: Vec<u8>,
    pub confirm: String,
    pub resource: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Issuing {
    pub request: u64,
    pub code: Vec<u8>,
    pub client: String,
    pub redirect_uri: String,
    pub verifier: String,
    pub access: Vec<u8>,
    pub refresh: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ClientRow {
    pub name: String,
    pub redirect_uris: Vec<String>,
}

const CARRIED: &str = "dcr.";

impl ClientRow {
    pub fn id(&self) -> String {
        format!("{CARRIED}{}", URL_SAFE_NO_PAD.encode(abi::encode(self)))
    }

    pub fn carried(id: &str) -> Option<ClientRow> {
        let bytes = URL_SAFE_NO_PAD.decode(id.strip_prefix(CARRIED)?).ok()?;
        let row: ClientRow = abi::decode(&bytes).ok()?;
        (!row.redirect_uris.is_empty()).then_some(row)
    }
}

/// An outside product by the name it gives itself and the host it was verified from.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Product {
    pub name: String,
    pub host: String,
}

/// An agent account a person manages that outside products act as now, and which products.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Connection {
    pub account: AccountNumber,
    pub name: String,
    pub products: Vec<Open<Product>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum RequestState {
    Pending,
    Approved {
        account: AccountNumber,
        generation: u64,
    },
    Closed,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RequestRow {
    pub client: String,
    pub name: String,
    pub host: String,
    pub redirect_uri: String,
    pub user: AccountNumber,
    pub agent: Agent,
    pub challenge: String,
    pub code: Vec<u8>,
    pub confirm: String,
    pub resource: String,
    pub approval: u64,
    pub door: Vec<u8>,
    pub state: RequestState,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TokenRow {
    pub account: AccountNumber,
    pub client: String,
    pub resource: String,
    pub generation: u64,
    pub refresh: bool,
    pub partner: Vec<u8>,
    pub door: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TokenView {
    pub account: AccountNumber,
    pub client: String,
    pub resource: String,
}

impl TokenView {
    pub fn of(row: TokenRow) -> TokenView {
        TokenView {
            account: row.account,
            client: row.client,
            resource: row.resource,
        }
    }
}

/// An op of which more comes than its own run answered; `op` is its tag, by which its output reads.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallRow {
    pub program: String,
    pub op: Vec<u8>,
    pub since: u64,
    pub stands: Stands,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stands {
    /// It has no answer yet.
    Open,
    /// It was answered and the work it started goes on, at the address `about` (`ducklink::path`).
    GoesOn {
        output: Vec<u8>,
        about: Option<String>,
    },
    /// Nothing more comes: its answer, and the end of its work where that came after it.
    Over {
        answer: Answer,
        end: Option<WorkEnd>,
    },
}

/// One of a connection's calls without what it answered.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct CallGlance {
    pub call: u64,
    pub program: String,
    pub since: u64,
    pub about: Option<String>,
    pub over: bool,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Lets an AI agent product somebody uses outside this network (Claude, ChatGPT, Claude Code, Codex or any other that speaks remote MCP with OAuth) work here too, as an agent account of its own. Reach for it when a person asks to use this network from such a product, what they have connected, or to end that. The product signs in at a computer of the person's own that runs this program; they approve it once in their app, and from then on it does what that account may and nothing more. What an op of it answers stands in connect's rows until the product has read it, where whoever reads this network's rows can read it. It opens nothing encrypted, and no message wakes it: an agent that answers by itself is made in harness. You find the computer and hand over the line to paste; signing in and approving are the person's. The guide has the steps: ## Let a product in, ## Give a cloud product an https address, ## See what is connected, and end it, ## When it does not connect."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a node that places connect only, one the user owns: a person asks, on the door's page, to connect a product as a new agent account or one they manage that connect already runs. The redirect URI is one the client registered or its metadata document names. It asks the user through approvals to Approve or Decline, and until they did, the node takes no other request: whoever reaches the door can cause one. A request never changes once made: the very same asking sent again answers the request it made while that waits, and is refused once it is approved. Returns the request's number.", returns = u64, example = crate::examples::request)]
    Request(Asking) = 1,
    #[tool_op(ends = at_once, description = "The person a connection request names, from their card in approvals, which sends this: let that product work here as an agent account they manage. A new name makes the account; where they manage one active account of that name that connect runs, the product goes on as it, and where they manage several it is refused. Approved already, as from another device, it answers the same account and changes nothing. Returns the agent account.", returns = AccountNumber, example = crate::examples::approve)]
    Approve { id: u64 } = 2,
    #[tool_op(ends = at_once, description = "From the node that took the request only: trade an approved request's code for an access and a refresh token, by their SHA-256 hashes. The code's hash, client and redirect URI must be the request's, and the PKCE verifier must hash to its challenge (base64url of the verifier's SHA-256); a code is used once, since the request goes with it, and one approved before a disconnect is void.", example = crate::examples::issue)]
    Issue(Issuing) = 3,
    #[tool_op(ends = at_once, description = "From the node that took the connection's request only: swap a live refresh token's pair for a new access and refresh token, by their hashes; the client must be the one it was issued to.", example = crate::examples::refresh)]
    Refresh {
        refresh: Vec<u8>,
        client: String,
        access: Vec<u8>,
        new_refresh: Vec<u8>,
    } = 4,
    #[deprecated(
        note = "it says nothing of an answer that comes in a later run: Send does what it did, and Called answers what comes of it after that"
    )]
    #[tool_op(
        ends = at_once,
        description = "From the node that took the connection's request only: send payload to target as the account a live access token (by its hash, live while that node's owner manages the account) connects, for the resource it was issued to. The target sees who sent it as it does in Send. Its output is the target's own, and nothing where the target answers in a later run."
    )]
    Act {
        token: Vec<u8>,
        resource: String,
        target: String,
        payload: Vec<u8>,
    } = 5,
    #[tool_op(ends = at_once, description = "The agent account's manager alone, so ask them through approvals: end what every outside product may do as that account, at once. It voids each token and unused code issued for it, and takes away every reader key its connections gave it. The account and all it wrote stay, and connecting under its name again goes on with it. A suspended account that holds a reader key is refused until its manager resumes it.", example = crate::examples::disconnect)]
    Disconnect { account: AccountNumber } = 6,
    #[tool_op(ends = at_once, description = "From the node that took the connection's request only: revoke a token by its hash, with the other token of its pair; a token no longer held is revoked already.", example = crate::examples::revoke)]
    Revoke { token: Vec<u8> } = 7,
    #[tool_op(ends = at_once, description = "From the node that took the connection's request only: make key, the door's own Ed25519 key for the account a live access token (by its hash) connects, a reader key of that account (identity AddReaderKey, as the account), so the door's queries read as the account and never as the node. A key identity already reads as the account changes nothing; one it reads as another account is refused.", example = crate::examples::reader)]
    Reader {
        token: Vec<u8>,
        resource: String,
        key: Vec<u8>,
    } = 8,
    #[tool_op(ends = at_once, description = "Nobody has to send it: it opens the halo lane connect's door answers on, which connect does by itself, unless halo lists it already. Any account, or a node an account claimed.", example = crate::examples::open_lanes)]
    OpenLanes = 9,
    #[tool_op(ends = at_once, description = "The person a connection request names, from their card in approvals, which sends this: drop the request. The product is told access was denied once they come back to the page. Refused once it was approved, naming the account it connects: Disconnect ends that.", example = crate::examples::decline)]
    Decline { id: u64 } = 10,
    #[tool_op(ends = at_once, description = "From the node that took the connection's request only: send payload to target as the account a live access token (by its hash, live while that node's owner manages the account) connects, for the resource it was issued to. The target sees the account and no program behind it, so it takes only what the account may send itself; an op it answers whole in a later run, such as a command on a computer, connect sends on for the account under a name of its own, and the target sends connect nothing but the answer. Its output is the target's own, and it is refused where the target refuses at once. Where that is not all that comes of it, since the target answers in a later run or says that the work goes on past its answer, the query Called answers what came by call, a number the node draws that names none of the connection's kept calls yet.", example = crate::examples::send)]
    Send {
        token: Vec<u8>,
        resource: String,
        target: String,
        payload: Vec<u8>,
        call: u64,
    } = 11,
    #[tool_op(ends = at_once, description = "From the node that took the connection's request only: the product has read what the call came to, so what is kept of it goes. The access token's hash names the connection. Refused while more of the call comes; one no longer kept changes nothing.", example = crate::examples::handed)]
    Handed { token: Vec<u8>, call: u64 } = 12,
    #[tool_op(ends = at_once, description = "awaits only: what came of a call connect sent on, its answer where the run that waited for it was ended by connect's new code, or the end of the work it started.", example = crate::examples::brought)]
    Brought { brought: CallBrought } = 13,
    #[tool_op(ends = at_once, description = "connect sends it to itself right behind each op it sends on. It does nothing: its answer reaches connect first only where the op before it has none yet.", example = crate::examples::beside)]
    Beside = 14,
    #[tool_op(ends = at_once, description = "For connect itself after an upgrade: the next page of taking older rows over. Nobody has to send it.")]
    CarryOn = 15,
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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Client(Option<ClientRow>))]
    #[tool_query(description = "A client registered by dynamic registration, by its id: its name and redirect URIs, which the id itself carries; null for an id that carries none.", example = crate::examples::client)]
    Client { id: String } = 0,
    #[ask(Reply::Request(Option<Box<RequestRow>>))]
    #[tool_query(description = "A connection request still waiting, or approved and not yet traded for tokens: its client, the host its card shows, its user, the agent asked for, its approval's number, and where it stands; null for none, and once it was declined, traded or voided by a disconnect.", example = crate::examples::request_of)]
    Request { id: u64 } = 1,
    #[ask(Reply::Token(Option<TokenView>))]
    #[tool_query(description = "The account, client and resource a live access token connects, by the token's SHA-256 hash, asked by the node that took its request; null for a refresh token, a revoked one, one its account's disconnect voided, or any token another node or an unsigned query asks for.", example = crate::examples::token)]
    Token { hash: Vec<u8> } = 2,
    #[ask(Reply::Connected(PageRows<Open<Connection>>))]
    #[tool_query(description = "What a person has connected now, by being that person's account number: an agent's own number answers an empty page, whatever its person connected. It is each agent account they manage that an outside product may act as, by its name, with each product's own name and the host it was verified from. A suspended account is left out until it is resumed. Answers anyone. A page holds fewer than asked for only once there are no more.", example = crate::examples::connected)]
    Connected {
        by: AccountNumber,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Called(Option<Open<CallRow>>))]
    #[tool_query(description = "What came so far of an op Send sent as call, asked by the node that took the connection's request with the hash of its live access token, and refused for anyone else: the program, the op's tag, and its answer once it came. Null where nothing is kept: all that came of it was Send's own output, or the product has read it, or this connection sent no such call.", example = crate::examples::called)]
    Called { token: Vec<u8>, call: u64 } = 4,
    #[ask(Reply::Calls(PageRows<Open<CallGlance>>))]
    #[tool_query(description = "The calls kept for a connection, those still open and those the product has not read, by number and without what they answered: asked as Called is.", example = crate::examples::calls)]
    Calls { token: Vec<u8>, page: PageRequest } = 5,
    #[ask(Reply::Waits(Option<u64>))]
    #[tool_query(description = "The connection request that waits for its person's answer at a computer, by that node's key: until they approve or decline it, the door there takes no other. Null where none waits.", example = crate::examples::waits)]
    Waits { door: Vec<u8> } = 6,
    #[ask(Reply::Holds(bool))]
    #[tool_query(description = "Whether the node that asks holds a token with this SHA-256 hash, an access or a refresh one, so that its door lands no op for a token nobody was given. False for a token another node holds and for an unsigned query.", example = crate::examples::holds)]
    Holds { token: Vec<u8> } = 7,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Client(Option<ClientRow>) = 0,
    Request(Option<Box<RequestRow>>) = 1,
    Token(Option<TokenView>) = 2,
    Connected(PageRows<Open<Connection>>) = 3,
    Called(Option<Open<CallRow>>) = 4,
    Calls(PageRows<Open<CallGlance>>) = 5,
    Waits(Option<u64>) = 6,
    Holds(bool) = 7,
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
