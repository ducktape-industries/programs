//! How an account joins the pool, all of it by ops. A plan's sign-in is a row on chain: OpenSignIn has
//! the node that will hold the account open the page, and FinishSignIn gives back the code the page
//! showed. A key goes by AddKey, sealed to that node by its holder: anything else in an op is public.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Registered;

pub const RANDOM: usize = delivery::KEY + delivery::FILE_KEY + delivery::PAYLOAD_NONCE;

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offered {
    pub provider: String,
    pub provider_name: String,
    pub way: String,
    pub name: String,
    pub plan: bool,
    pub terms: Option<String>,
}

/// The account a sign-in or a key is for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Joining {
    /// One the pool does not hold yet: a way the provider offers, and what people call the account.
    New { way: String, label: String },
    /// One its signer added before, by its name in Status.
    Again { name: String },
}

/// The page to sign in on, and the address of its reader's computer it goes on to: empty, it shows a code.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opening {
    pub url: String,
    pub back: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SignIn {
    pub number: u64,
    pub opener: u64,
    pub helper: Option<u64>,
    pub node: Vec<u8>,
    pub provider: String,
    pub way: String,
    pub name: String,
    pub stage: Stage,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Stage {
    Opening,
    /// The page waits for a code; refused says why the last one was not taken.
    Open {
        page: Opening,
        refused: Option<String>,
    },
    /// Its node trades what came back for the login.
    Finishing {
        page: Opening,
        returned: String,
    },
    /// The login is in the pool as this registration, and Status says how it stands.
    SignedIn(Registered),
    Failed(String),
}

/// What the node of a sign-in says of it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum SignInReport {
    Opened(Opening),
    /// The account made, sealed to this node.
    SignedIn(Vec<u8>),
    /// The code was not taken, and the page still gives another.
    Refused(String),
    Failed(String),
}

/// A sealed value and what alone it holds good for, so nobody adds sealed bytes read here as their own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Bound {
    pub bound_to: String,
    pub value: Vec<u8>,
}

pub fn bound_to(owner: u64, provider: &str) -> String {
    format!("{owner}/{provider}")
}

pub fn sealed_key(
    program: &str,
    node: &[u8],
    bound_to: String,
    key: &str,
    random: &[u8],
) -> Result<Vec<u8>, String> {
    let short = || format!("a key is sealed with {RANDOM} random bytes");
    let (ephemeral, rest) = random.split_first_chunk().ok_or_else(short)?;
    let (file_key, rest) = rest.split_first_chunk().ok_or_else(short)?;
    let nonce = rest.first_chunk().ok_or_else(short)?;
    let seeds = delivery::Seeds {
        ephemeral: *ephemeral,
        file_key: *file_key,
        nonce: *nonce,
    };
    let node: [u8; delivery::KEY] = node
        .try_into()
        .map_err(|_| format!("a node's key is {} bytes", delivery::KEY))?;
    let bound = Bound {
        bound_to,
        value: key.trim().as_bytes().to_vec(),
    };
    let plain = abi::encode(&(program.to_owned(), abi::encode(&bound)));
    delivery::node_recipient(&node)
        .and_then(|recipient| delivery::seal(recipient, &seeds, &plain))
        .map_err(|refused| refused.to_string())
}
