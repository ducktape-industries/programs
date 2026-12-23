//! The `connect` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod examples;

pub use ::program::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/connect";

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

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How an outside AI agent product (Claude, ChatGPT or any other that speaks remote MCP with OAuth) works on this network as an agent account of its own, which a person approved once. A node that places connect serves the OAuth endpoints and MCP at its HTTP door on lane ducktape-industries/connect/mcp: it registers the product, asks the person through approvals, and issues tokens whose hashes this program keeps. Each request and its code and tokens belong to the node that took the request: no other node may use them, so a hash read from a public frame is no credential, and a node takes a request only from a person who owns it and uses its tokens only while its owner manages the account. The door reads as the connected account by a reader key the node keeps, never as the node. The person approves the request themselves, which makes the agent account (or reuses one they manage) with connect as its script, so connect alone acts as it, and only with a live token. The account's manager disconnects it, voiding every token and unused code at once. A person's connections are identity's Managed accounts whose script calls connect."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "From a node that places connect only: register an outside product by OAuth dynamic client registration, its name and the redirect URIs it may be sent back to. Returns its client id.", returns = String, example = crate::examples::register_client)]
    RegisterClient {
        name: String,
        redirect_uris: Vec<String>,
    } = 0,
    #[tool_op(description = "From a node that places connect only: a person asks, from the door's page, to connect a product as a new agent account or one they manage that connect already runs. The redirect URI must be one the client registered, or one its metadata document names. Asks the user through approvals to run approve, naming the client's verified host and the confirm code the page shows. A request never changes once made, so approve names exactly what its card says: the very same asking sent again answers the request it made while that waits and is refused once it is answered, and one that differs in anything is a request of its own. The node must be one the user owns, as halo says. Returns the request's number.", returns = u64, example = crate::examples::request)]
    Request(Asking) = 1,
    #[tool_op(description = "The request's user only, from the approvals link: approve connection request id. A new agent is made with connect as its script and handed to the user as its manager; an existing one must be the user's own with connect as its script. Returns the agent account.", returns = AccountNumber, example = crate::examples::approve)]
    Approve { id: u64 } = 2,
    #[tool_op(description = "From the node that took the request only: trade an approved request's code for an access and a refresh token, by their SHA-256 hashes. The code's hash, client and redirect URI must be the request's, and the PKCE verifier must hash to its challenge (base64url of the verifier's SHA-256); a code is used once, and one approved before a disconnect is void.", example = crate::examples::issue)]
    Issue(Issuing) = 3,
    #[tool_op(description = "From the node that took the connection's request only: swap a live refresh token's pair for a new access and refresh token, by their hashes; the client must be the one it was issued to.", example = crate::examples::refresh)]
    Refresh {
        refresh: Vec<u8>,
        client: String,
        access: Vec<u8>,
        new_refresh: Vec<u8>,
    } = 4,
    #[tool_op(description = "From the node that took the connection's request only: send payload to target as the account a live access token (by its hash, live while that node's owner manages the account) connects, for the resource it was issued to. Its output is the target's own.", example = crate::examples::act)]
    Act {
        token: Vec<u8>,
        resource: String,
        target: String,
        payload: Vec<u8>,
    } = 5,
    #[tool_op(description = "The account's manager, as identity says at this block: disconnect an agent account, voiding every token and unused code issued for it and, while connect runs the account, taking away every reader key identity holds for it, whoever added it; the account and its script stay, so connecting again reuses it.", example = crate::examples::disconnect)]
    Disconnect { account: AccountNumber } = 6,
    #[tool_op(description = "From the node that took the connection's request only: revoke a token by its hash, with the other token of its pair; a token no longer held is revoked already.", example = crate::examples::revoke)]
    Revoke { token: Vec<u8> } = 7,
    #[tool_op(description = "From the node that took the connection's request only: make key, the door's own Ed25519 key for the account a live access token (by its hash) connects, a reader key of that account (identity AddReaderKey, as the account), so the door's queries read as the account and never as the node. A key identity already reads as the account changes nothing; one it reads as another account is refused.", example = crate::examples::reader)]
    Reader {
        token: Vec<u8>,
        resource: String,
        key: Vec<u8>,
    } = 8,
    #[tool_op(description = "Anyone opens the halo lane connect's door answers on (`<connect>/mcp`), unless halo lists it already. connect opens it as a network founds or adds it, and a node that places connect sends this as it loads where halo lists none.", example = crate::examples::open_lanes)]
    OpenLanes = 9,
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
    #[tool_query(description = "A client registered by dynamic registration: its name and redirect URIs; null for none.", example = crate::examples::client)]
    Client { id: String } = 0,
    #[ask(Reply::Request(Option<Box<RequestRow>>))]
    #[tool_query(description = "A connection request: its client, the host its card shows, its user, the agent asked for, its approval's number, and whether it waits, was approved for an account, or is closed; null for none.", example = crate::examples::request_of)]
    Request { id: u64 } = 1,
    #[ask(Reply::Token(Option<TokenView>))]
    #[tool_query(description = "The account, client and resource a live access token connects, by the token's SHA-256 hash, asked by the node that took its request; null for a refresh token, a revoked one, one its account's disconnect voided, or any token another node or an unsigned query asks for.", example = crate::examples::token)]
    Token { hash: Vec<u8> } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Client(Option<ClientRow>) = 0,
    Request(Option<Box<RequestRow>>) = 1,
    Token(Option<TokenView>) = 2,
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
