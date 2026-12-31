//! What an adapter says of its provider before any call: what it is called, how a person gives the
//! network an account of it, and what else whoever asks its models has to know. Every part may gain
//! fields at its end, as `Later` ones, and a list a kind its reader passes over.
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::naming::Naming;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct About {
    /// The word its accounts, models and prices are kept by, like `anthropic`: the last part of the
    /// adapter's own name, `model-adapter-anthropic`, by which an agent's settings name it. They may name
    /// it by the word too.
    pub provider: String,
    /// What people call who runs it, like `Anthropic`, and what they know its models by, like `Claude`.
    pub name: String,
    pub product: String,
    /// The ways an account of it is had, the first the one most people have.
    pub ways: Vec<Open<Way>>,
    /// None where its models are shown by the names it gives them.
    pub naming: Option<Naming>,
    pub seals: Seals,
    /// The model a picture is drawn with where the asker names none. None: it draws none.
    pub draws_with: Option<String>,
    /// How long, in milliseconds, it holds a conversation it was sent, so that sending it again costs
    /// less. None: as long as nobody knows.
    pub remembers: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Way {
    /// Its name for good: an account that came by it is signed in again by the same one.
    pub id: String,
    /// What such an account is of, as its provider calls it: a `Claude` subscription, an `OpenAI` key.
    pub brand: String,
    /// The address its accounts are called at. None: whoever adds one says where it answers, as for a
    /// server of their own. Of a `KeyAt`, one with blanks.
    pub base: Option<String>,
    pub entry: Entry,
    /// What whoever adds such an account is told first, where its provider holds them to something they
    /// wouldn't expect: in each language the adapter has it in, by the language's tag, English first.
    pub terms: Later<Vec<(String, String)>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Entry {
    /// Nothing is shown to it.
    Nothing = 0,
    Key(Keyed) = 1,
    Plan(Plan) = 2,
    KeyPage(KeyPage) = 3,
    KeyAt(KeyAt) = 4,
}

/// The header a key rides in, and what stands before the key there.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Keyed {
    pub header: String,
    pub prefix: String,
}

/// A key for an address that differs from one customer to the next, which the way's `base` leaves blank, a
/// name in braces: `https://{resource}.example.com/v1`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyAt {
    pub keyed: Keyed,
    /// Each of them, in the order a person is asked.
    pub blanks: Vec<Open<Blank>>,
}

/// A part of an address that whoever adds an account fills, with letters, digits and hyphens alone, so
/// that no answer leads to another's server.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Blank {
    pub name: String,
    /// What the provider's own page calls it, like `Resource name`.
    pub label: String,
    pub example: String,
}

/// A sign-in on the provider's own page, by OAuth's authorization code with PKCE.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Plan {
    pub authorize_url: String,
    /// Where a code is traded for the login, and the login renewed.
    pub token_url: String,
    pub client_id: String,
    pub scopes: Vec<String>,
    pub redirect_uri: String,
    /// Whether the token address takes a form rather than JSON.
    pub form: bool,
    /// What the page's address holds beside what every such page's does.
    pub params: Vec<(String, String)>,
    /// What each call by such a login says beside it.
    pub headers: Vec<(String, String)>,
    /// The headers whose value the login's ID token holds, each with the JSON pointer to it.
    pub claims: Vec<(String, String)>,
}

/// A page of the provider's on which a person lets the network in, and which has a key made for it: by
/// PKCE as a plan's page is, but what the code is traded for is a key that nobody renews.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeyPage {
    /// Opened with `callback_url`, `code_challenge` and `code_challenge_method`.
    pub page_url: String,
    /// Takes `code`, `code_verifier` and `code_challenge_method` as JSON, and answers `key`.
    pub key_url: String,
    pub redirect_uri: String,
    pub keyed: Keyed,
}

abi::words! {
    /// Who reads what the provider sealed of a model's reasoning, when it is sent again.
    pub enum Seals {
        /// It seals none, or takes none back.
        Nobody = 0,
        /// The model that wrote it, by whichever account.
        Model = 1,
        /// The model that wrote it, asked by the account that had it written.
        Account = 2,
    }
}
