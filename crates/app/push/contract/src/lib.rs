//! The push wire between a network's sender and the app publisher's relay (pushd): the batch the
//! sender signs, the token a device seals to the relay, and the receipt the relay answers: the
//! shapes both ends and the device build from, so each reads what the other wrote.
use abi::NetworkId;
pub use abi::carrier::crosspond::LinkId;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as URL};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use sha2::{Digest as _, Sha256};

pub const PROGRAM: &str = "ducktape-industries/push";
pub const PURPOSE: &str = "push-batch/v1";
pub const BATCH_TARGET: &str = "/v1/batch";
pub const BATCH_HEADER: &str = "push-batch";

const SENDER_QUERY: u8 = 1;
const AUTHORITY_REPLY: u8 = 1;

pub type Key = [u8; 32];

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct End {
    pub network: NetworkId,
    pub link: LinkId,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Path {
    Local { network: Vec<u8> },
    Linked { source: End, relay: End },
}

impl Path {
    pub fn received_on(&self) -> Option<LinkId> {
        match self {
            Self::Local { .. } => None,
            Self::Linked { relay, .. } => Some(relay.link),
        }
    }

    pub fn sending_network(&self) -> &[u8] {
        match self {
            Self::Local { network } => network,
            Self::Linked { source, .. } => &source.network,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relay {
    pub at: String,
    pub key: Key,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Authority {
    pub path: Path,
    pub key: Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Class {
    Alert,
    Ring,
    Withdraw,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Address {
    Apple {
        token: String,
        sandbox: bool,
        voip: Option<String>,
    },
    Android {
        token: String,
    },
    Web {
        endpoint: String,
        p256dh: Vec<u8>,
        auth: Vec<u8>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Token {
    pub network: Vec<u8>,
    pub address: Address,
}

impl Token {
    pub fn seal(
        &self,
        relay: &Key,
        random: &delivery::Seeds,
    ) -> Result<Vec<u8>, delivery::Refused> {
        delivery::seal(delivery::node_recipient(relay)?, random, &abi::encode(self))
    }

    pub fn open(seed: &[u8; 32], network: &[u8], sealed: &[u8]) -> Option<Address> {
        let plain = delivery::open_as_node(seed, sealed).ok()?;
        let token: Self = abi::decode(&plain).ok()?;
        (token.network == network).then_some(token.address)
    }

    pub fn same_address(&self) -> [u8; 32] {
        Sha256::digest(abi::encode(self)).into()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Wake {
    pub token: Vec<u8>,
    pub class: Class,
    pub locator: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Header {
    pub path: Path,
    pub destination: Key,
    pub sequence: u64,
    pub bytes: u64,
    pub digest: [u8; 32],
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Signed {
    pub header: Header,
    pub signature: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Receipt {
    pub gone: Vec<u32>,
}

pub fn statement(program: &str, header: &Header) -> Vec<u8> {
    abi::view_sign::statement(program, PURPOSE, &abi::encode(header))
}

pub fn sender_query(link: Option<LinkId>) -> Vec<u8> {
    [vec![SENDER_QUERY], abi::encode(&link)].concat()
}

pub fn sender_reply(reply: &[u8]) -> Option<Option<Authority>> {
    let (tag, authority) = reply.split_first()?;
    if *tag != AUTHORITY_REPLY {
        return None;
    }
    abi::decode(authority).ok()
}

pub fn header_value(signed: &Signed) -> String {
    URL.encode(abi::encode(signed))
}

pub fn read_header(value: &str) -> Option<Signed> {
    let bytes = URL.decode(value).ok()?;
    abi::decode(&bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signed_header_reads_back_from_its_http_header_and_nothing_else_does() {
        let signed = Signed {
            header: Header {
                path: Path::Local {
                    network: b"net".to_vec(),
                },
                destination: [1; 32],
                sequence: 4,
                bytes: 9,
                digest: [2; 32],
            },
            signature: vec![3; 64],
        };
        assert_eq!(read_header(&header_value(&signed)), Some(signed));
        assert_eq!(read_header("not base64!"), None);
        assert_eq!(read_header("AAAA"), None);
    }

    #[test]
    fn a_sealed_token_opens_only_at_the_relay_and_only_for_its_network() {
        let seed = [8; 32];
        let relay = ed25519_dalek::SigningKey::from_bytes(&seed)
            .verifying_key()
            .to_bytes();
        let token = Token {
            network: b"net".to_vec(),
            address: Address::Android { token: "t1".into() },
        };
        let random = delivery::Seeds {
            ephemeral: [1; delivery::KEY],
            file_key: [2; delivery::FILE_KEY],
            nonce: [3; delivery::PAYLOAD_NONCE],
        };
        let sealed = token.seal(&relay, &random).unwrap();
        assert_eq!(
            Token::open(&seed, b"net", &sealed),
            Some(token.address.clone())
        );
        assert_eq!(Token::open(&seed, b"other", &sealed), None);
        assert_eq!(Token::open(&[9; 32], b"net", &sealed), None);
        let moved = Token {
            network: b"other".to_vec(),
            ..token.clone()
        };
        assert_ne!(token.same_address(), moved.same_address());
    }
}
