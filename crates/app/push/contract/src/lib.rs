//! The push wire between a network's sender and the app publisher's relay (pushd): the batch the
//! sender signs, the token a device seals to the relay, and the receipt the relay answers: the
//! shapes both ends and the device build from, so each reads what the other wrote.
pub mod devices;

pub use abi::carrier::crosspond::LinkId;
use abi::{BlobId, NetworkId};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as URL;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use devices::{DEVICES, Device, Registration, Retired};
use sha2::{Digest as _, Sha256};
use store::{Item, Map, PageRequest, PageResponse};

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

pub const ROLE: &str = "push";

pub const ROUTE: Item<Route> = Item::new("route");

pub const PEERS: Map<LinkId, Key> = Map::new("peer/");

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Route {
    pub link: Option<LinkId>,
    pub key: Key,
    pub relay: Relay,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "A network's sender of sealed push batches and the authority its push role delegates to a relay. Only delegation and revocation use crosspond, not notifications."
)]
pub enum Op {
    #[tool_op(description = "The vote or this program's name holder selects the route: the link to the network that keeps the relay's trusted sending keys (none where this network keeps them), the sending key, where the relay is reached (its URL, asked through egress's `http`, or the name of an egress service whose base is that URL) and the relay's key, which devices seal their provider tokens to. Null clears the route. Returns the status of any revocation and the crosspond sequence of a new grant, not delivery receipts.", returns = Update, example = set_example)]
    SetSender { route: Option<Route> },
    #[tool_op(description = "Only a verified peer push role, delivered through crosspond, can set or revoke its sending key.", example = delegated_example)]
    Delegated { key: Option<Key> },
    #[tool_op(description = "A device key signs its own fresh sealed enrollment to this network's sender. The seal replaces its previous one.", example = register_example)]
    Register { sender: Key, sealed: Vec<u8> },
    #[tool_op(description = "The device signing this frame removes its own registration.", example = unregister_example)]
    Unregister,
    #[tool_op(description = "The sending node hands the relay a batch: its signed header, a blob holding the body's wakes, and, in the body's order, the registration each wake was built from. Push posts the body through egress to the route's relay with the header in `push-batch` and removes each registration whose wake the relay's receipt calls gone, unless it was replaced since. Only a frame signed by the route's sending key.", example = send_example)]
    Send {
        signed: Signed,
        body: BlobId,
        wakes: Vec<Retired>,
    },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Route(Option<Route>))]
    #[reads(ROUTE)]
    #[tool_query(description = "The home network's selected relay and sending key, if set.", example = route_example)]
    Route,
    #[ask(Reply::Authority(Option<Authority>))]
    #[reads(ROUTE, PEERS)]
    #[tool_query(description = "The effective sender and path here, for an open peer link or null for local delivery. Null answer means no permission.", example = sender_example)]
    Sender { link: Option<LinkId> },
    #[ask(Reply::Authority(Option<Authority>))]
    #[reads(ROUTE)]
    #[tool_query(description = "The path and key the home sender signs with, or null if there is no active route.", example = outbound_example)]
    Outbound,
    #[ask(Reply::Devices(PageResponse<Device>))]
    #[reads(ROUTE, DEVICES)]
    #[tool_query(description = "A page of the account's sealed registrations still active for the home sender. Follow next even after an empty page.", example = devices_example)]
    Devices { account: u64, page: PageRequest },
    #[ask(Reply::Registration(Option<Registration>))]
    #[reads(DEVICES)]
    #[tool_query(description = "One device key's sealed registration on an account as it is kept, or null. A device reads its own to see whether its enrollment still stands: null once the sender retired it, and another sender or generation than the current ones once the route or the key's membership moved.", example = registration_example)]
    Registration { account: u64, key: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Route(Option<Route>),
    Authority(Option<Authority>),
    Devices(PageResponse<Device>),
    Registration(Option<Registration>),
}

fn set_example() -> Op {
    Op::SetSender {
        route: Some(Route {
            link: Some(1),
            relay: Relay {
                at: "https://push.example.org".into(),
                key: [3; 32],
            },
            key: [1; 32],
        }),
    }
}

fn delegated_example() -> Op {
    Op::Delegated { key: None }
}

fn route_example() -> Query {
    Query::Route
}

fn sender_example() -> Query {
    Query::Sender { link: Some(1) }
}

fn outbound_example() -> Query {
    Query::Outbound
}

fn register_example() -> Op {
    Op::Register {
        sender: [1; 32],
        sealed: vec![],
    }
}

fn unregister_example() -> Op {
    Op::Unregister
}

fn send_example() -> Op {
    Op::Send {
        signed: Signed {
            header: crate::Header {
                path: Path::Local {
                    network: b"network".to_vec(),
                },
                destination: [3; 32],
                sequence: 1,
                bytes: 0,
                digest: [0; 32],
            },
            signature: vec![],
        },
        body: BlobId::Sha256([0; 32]),
        wakes: vec![],
    }
}

fn devices_example() -> Query {
    Query::Devices {
        account: 15,
        page: PageRequest {
            after: None,
            limit: None,
        },
    }
}

fn registration_example() -> Query {
    Query::Registration {
        account: 15,
        key: vec![1; 32],
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Revocation {
    Sent { link: LinkId, seq: u64 },
    Disconnected { link: LinkId },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Update {
    pub revocation: Option<Revocation>,
    pub grant: Option<u64>,
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
