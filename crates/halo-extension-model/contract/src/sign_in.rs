//! A credential made into the account a node holds, over the lane `<model's name>/sign-in`: what was
//! given (a key, or what a plan's sign-in page returned with its PKCE verifier) comes sealed to the
//! node, and the account goes back sealed to it, good for its `owner` alone: the account of whoever gave
//! it, which adds it. The ways and their pages: model's WaysToAdd and SignIn.
use abi::open::Open;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::{Digest as _, Sha256};

use crate::Kind;

pub const DRAWN: usize = 4 * 32;
pub const SEALING: usize = delivery::KEY + delivery::FILE_KEY + delivery::PAYLOAD_NONCE;

pub fn lane(program: &str) -> String {
    format!("{program}/sign-in")
}

/// Whether model takes a way an adapter names, on the chain and on the node that makes the account. A way
/// that asks more of its person than a key or a plan's sign-in is held back, and passed over as a model
/// older than these passes it over: one with a part of its address to fill in (`KeyAt`), a sign-in that
/// hands over a key (`KeyPage`), or terms to read first.
pub fn takes(way: &model_adapter_trait::Way) -> bool {
    use model_adapter_trait::Entry;
    let asks_no_more = matches!(way.entry, Entry::Nothing | Entry::Key(_) | Entry::Plan(_));
    asks_no_more && way.terms.0.is_empty()
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Request {
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Given {
    Key {
        owner: u64,
        provider: String,
        way: String,
        name: String,
        key: String,
    },
    Code {
        owner: u64,
        provider: String,
        way: String,
        name: String,
        returned: String,
        state: String,
        verifier: String,
        /// Drawn by the asker and read by no node now, as `proof` is: no plan binds its tokens to them.
        nonce: String,
        proof: [u8; 32],
    },
    /// A key, with what fills each blank the way asks for, by the blank's name.
    KeyAt {
        owner: u64,
        provider: String,
        way: String,
        name: String,
        key: String,
        blanks: Vec<(String, String)>,
    },
}

impl Given {
    /// A key with what fills each blank its way asks for. Where it asks for none, as the computers of a
    /// model that knew no blanks read it too.
    pub fn key(
        owner: u64,
        provider: &str,
        way: &str,
        name: &str,
        key: &str,
        blanks: Vec<(String, String)>,
    ) -> Given {
        let (provider, way) = (provider.to_owned(), way.to_owned());
        let (name, key) = (name.to_owned(), key.to_owned());
        match blanks.is_empty() {
            true => Given::Key {
                owner,
                provider,
                way,
                name,
                key,
            },
            false => Given::KeyAt {
                owner,
                provider,
                way,
                name,
                key,
                blanks,
            },
        }
    }
}

/// A way to add an account, as whoever adds one takes it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WayToAdd {
    pub provider: String,
    pub provider_name: String,
    pub way: String,
    pub name: String,
    pub gives: Gives,
    /// What whoever takes it is told first.
    pub terms: Option<String>,
    /// What it asks for beside the key.
    pub blanks: Vec<Open<Blank>>,
}

abi::words! {
    /// What whoever adds an account by a way gives.
    pub enum Gives {
        /// A key its provider issued.
        Key = 0,
        /// A sign-in to a plan they pay the provider for.
        Subscription = 1,
        /// A sign-in at the provider, which then makes a key for the network.
        Account = 2,
    }
}

/// A part of the account's address that whoever adds it says, in letters, digits and hyphens.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Blank {
    pub name: String,
    /// What the provider's own page calls it, like `Resource name`.
    pub label: String,
    pub example: String,
}

impl WayToAdd {
    /// As `Ways` and `WaysIn` say it. None: whoever asks one of them could not take it.
    pub fn offered(self) -> Option<Offered> {
        let plan = self.signs_in();
        self.blanks.is_empty().then_some(Offered {
            provider: self.provider,
            provider_name: self.provider_name,
            way: self.way,
            name: self.name,
            plan,
            terms: self.terms,
        })
    }

    /// Whether it opens a page to sign in on.
    pub fn signs_in(&self) -> bool {
        self.gives != Gives::Key
    }

    pub fn blanks(&self) -> Vec<Blank> {
        self.blanks.iter().filter_map(Open::read).collect()
    }
}

impl From<Offered> for WayToAdd {
    fn from(offered: Offered) -> WayToAdd {
        WayToAdd {
            provider: offered.provider,
            provider_name: offered.provider_name,
            way: offered.way,
            name: offered.name,
            gives: match offered.plan {
                true => Gives::Subscription,
                false => Gives::Key,
            },
            terms: offered.terms,
            blanks: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Offered {
    pub provider: String,
    pub provider_name: String,
    pub way: String,
    pub name: String,
    pub plan: bool,
    pub terms: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opening {
    pub url: String,
    pub back: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Answer {
    Made {
        base: String,
        kind: Kind,
        sealed: Vec<u8>,
    },
    Failed(String),
}

pub fn plain(program: &str, given: &Given) -> Vec<u8> {
    for_program(program, abi::encode(given))
}

fn for_program(program: &str, value: Vec<u8>) -> Vec<u8> {
    abi::encode(&abi::role::halo::Sealed {
        program: program.to_owned(),
        value,
    })
}

/// What the page of a sign-in is told of its verifier, by PKCE.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Begun {
    pub verifier: String,
    pub state: String,
    pub nonce: String,
    pub proof: [u8; 32],
}

impl Begun {
    pub fn new(drawn: &[u8]) -> Result<Begun, String> {
        let part = |at: usize| drawn.get(at * 32..at * 32 + 32);
        let (Some(verifier), Some(state), Some(nonce), Some(proof)) =
            (part(0), part(1), part(2), part(3))
        else {
            return Err(format!("a sign-in draws {DRAWN} random bytes"));
        };
        let proof = proof
            .try_into()
            .map_err(|_| format!("a sign-in draws {DRAWN} random bytes"))?;
        Ok(Begun {
            verifier: URL_SAFE_NO_PAD.encode(verifier),
            state: URL_SAFE_NO_PAD.encode(state),
            nonce: URL_SAFE_NO_PAD.encode(nonce),
            proof,
        })
    }

    pub fn challenge(&self) -> String {
        challenge(&self.verifier)
    }

    pub fn given(
        &self,
        owner: u64,
        provider: &str,
        way: &str,
        name: &str,
        returned: &str,
    ) -> Result<Given, String> {
        let returned = returned.trim();
        if returned.is_empty() {
            return Err("Paste the code the sign-in page showed.".to_owned());
        }
        Ok(Given::Code {
            owner,
            provider: provider.to_owned(),
            way: way.to_owned(),
            name: name.to_owned(),
            returned: returned.to_owned(),
            state: self.state.clone(),
            verifier: self.verifier.clone(),
            nonce: self.nonce.clone(),
            proof: self.proof,
        })
    }
}

pub fn request(program: &str, node: &[u8], given: &Given, drawn: &[u8]) -> Result<Vec<u8>, String> {
    let sealed = to_node(program, node, abi::encode(given), drawn)?;
    Ok(abi::encode(&Request { sealed }))
}

/// `value` sealed to the key `node` has as a computer of the network, whose halo opens it for `program`
/// alone, by the [`SEALING`] random bytes `drawn`.
pub fn to_node(
    program: &str,
    node: &[u8],
    value: Vec<u8>,
    drawn: &[u8],
) -> Result<Vec<u8>, String> {
    let short = || format!("what is sealed to a node takes {SEALING} random bytes");
    let (ephemeral, rest) = drawn
        .split_first_chunk::<{ delivery::KEY }>()
        .ok_or_else(short)?;
    let (file_key, rest) = rest
        .split_first_chunk::<{ delivery::FILE_KEY }>()
        .ok_or_else(short)?;
    let nonce = rest
        .first_chunk::<{ delivery::PAYLOAD_NONCE }>()
        .ok_or_else(short)?;
    let seeds = delivery::Seeds {
        ephemeral: *ephemeral,
        file_key: *file_key,
        nonce: *nonce,
    };
    let node: [u8; delivery::KEY] = node
        .try_into()
        .map_err(|_| format!("a node's key is {} bytes", delivery::KEY))?;
    let recipient = delivery::node_recipient(&node).map_err(|refused| refused.to_string())?;
    delivery::seal(recipient, &seeds, &for_program(program, value))
        .map_err(|refused| refused.to_string())
}
