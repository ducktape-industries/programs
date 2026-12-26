//! A credential made into the account a node holds, over the lane `<model's name>/sign-in`: what was
//! given (a key, or what a plan's sign-in page returned with its PKCE verifier) comes sealed to the
//! node, and the account goes back sealed to it. The ways and their pages: model's Ways, WaysIn and SignIn.
//! A way WaysHanded lists signs in on the node itself: Open asks its page, Finish gives that page's code.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use model_wire::sign_in as catalog;

use crate::Kind;

pub const DRAWN: usize = 4 * 32;
pub const SEALING: usize = delivery::KEY + delivery::FILE_KEY + delivery::PAYLOAD_NONCE;

pub fn lane(program: &str) -> String {
    format!("{program}/sign-in")
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Request {
    pub sealed: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Given {
    Key {
        provider: String,
        way: String,
        name: String,
        key: String,
    },
    Code {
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
    /// Open the sign-in page of a way that signs in on the node.
    Open { provider: String, way: String },
    /// The code that page showed, for the sign-in the node opened as `seat`.
    Finish {
        provider: String,
        way: String,
        name: String,
        seat: String,
        code: String,
    },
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
    /// The page Open asked for, and the seat its Finish names.
    Opened {
        url: String,
        seat: String,
    },
}

pub fn plain(program: &str, given: &Given) -> Vec<u8> {
    abi::encode(&(program.to_owned(), abi::encode(given)))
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
            verifier: catalog::drawn(verifier),
            state: catalog::drawn(state),
            nonce: catalog::drawn(nonce),
            proof,
        })
    }

    pub fn challenge(&self) -> String {
        catalog::challenge(&self.verifier)
    }

    pub fn given(
        &self,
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
    let short = || format!("a sign-in seals with {SEALING} random bytes");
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
    let sealed = delivery::seal(recipient, &seeds, &plain(program, given))
        .map_err(|refused| refused.to_string())?;
    Ok(abi::encode(&Request { sealed }))
}
