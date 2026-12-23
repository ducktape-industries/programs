//! The push wire between a network's sender, the app publisher's relay (pushd) and a device: the
//! batch the sender signs and the receipt the relay answers, what a device and the sender seal to
//! each other (`device`), and what a device asks of the push role (`interface`).
mod device;
pub mod devices;
mod interface;
#[cfg(test)]
mod tests;

pub use abi::carrier::crosspond::LinkId;
use abi::open::Open;
use abi::{BlobId, NetworkId};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as URL;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use device::*;
use devices::{Device, Retired};
pub use interface::*;
use store::{PageRequest, PageResponse};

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

/// What the relay asks a provider to wake a device for, since it cannot open the letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Class {
    Alert,
    Ring,
    /// A notice is over: it may arrive whenever the device is next awake.
    Withdraw,
    /// A ring is over: a device ringing now has to hear it now.
    RingOver,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Token {
    pub network: Vec<u8>,
    pub address: Address,
}

impl Token {
    pub fn seal(
        &self,
        relay: &Key,
        random: &delivery::Seeds,
    ) -> Result<Sealed<Open<Token>>, delivery::Refused> {
        let recipient = delivery::node_recipient(relay)?;
        delivery::seal(recipient, random, &abi::encode(&Open::of(self))).map(Sealed::new)
    }

    pub fn open(seed: &[u8; 32], network: &[u8], sealed: &[u8]) -> Option<Address> {
        let plain = delivery::open_as_node(seed, sealed).ok()?;
        let token: Self = match abi::decode::<Open<Self>>(&plain) {
            Ok(token) => token.read()?,
            Err(_) => abi::decode(&plain).ok()?,
        };
        (token.network == network).then_some(token.address)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Wake {
    pub token: Vec<u8>,
    pub class: Class,
    /// A `Letter`, sealed to the device.
    pub letter: Vec<u8>,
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

/// Whether the relay's answer is for good: a batch it calls malformed or another relay's stays so,
/// while one it could not check or whose sender it does not know yet is taken when handed again.
pub fn never_taken(status: u16) -> bool {
    matches!(status, 400 | 421)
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
    "How a network's notices and calls reach a phone or browser whose app is closed. Read Routed when someone asks why their phone stays quiet: null means this network has no push yet, and SetRoute gives it one, by the validators' vote or the holder of this program's name. It holds the network's route (the key of the node that sends, and the app publisher's relay, trusted over a crosspond link or here) and each device's sealed enrollment, and its placement on the sending node wakes one device of an account for each notice the notifications role rings or alerts, and again when that notice is over. Neither the relay nor the chain reads what a notice says."
)]
pub enum Op {
    #[tool_op(description = "Refused: SetRoute selects the sender, with the relay's web key beside its address, and only a phone that reads today's letters enrolls with it.", returns = Update, example = set_example)]
    SetSender { route: Option<Route> },
    #[tool_op(description = "Only a verified peer push role, delivered through crosspond, can set or revoke its sending key.", example = delegated_example)]
    Delegated { key: Option<Key> },
    #[tool_op(description = "Refused: Enroll registers a device that reads today's letters.", example = register_example)]
    Register { sender: Key, sealed: Vec<u8> },
    #[tool_op(description = "The device signing this frame removes its own registration.", example = unregister_example)]
    Unregister,
    #[tool_op(description = "The sending node hands the relay a batch: its signed header, a blob holding the body's wakes, and, in the body's order, the registration each wake was built from. Push posts the body through egress to the route's relay with the header in `push-batch` and removes each registration whose wake the relay's receipt calls gone, unless it was replaced since. Only a frame signed by the route's sending key.", example = send_example)]
    Send {
        signed: Signed,
        body: BlobId,
        wakes: Vec<Retired>,
    },
    #[tool_op(description = "Give this network its push sender, so notices reach phones and browsers: the validators' vote or the holder of this program's name sets the route. key is the node key of the node this program is placed on, which signs every batch. relay is the app publisher's relay: at where it is reached (its https URL, asked through egress's http, or the name of an egress service on this network whose base is that URL), key the key devices seal their provider tokens to, web the key a browser subscribes with (null where it reaches no browser). link is the crosspond link to the network that keeps the sending keys this relay trusts, or null where this network keeps them itself; a network that already sends through a relay answers its relay in Routed, so read it from the network you link to; an at that is a name there is that network's own, and its URL is the base its egress answers in Endpoint. Null clears the route and stops push here. Returns the status of any revocation and the crosspond sequence of a new grant, not delivery receipts.", returns = Update, example = set_route_example)]
    SetRoute { route: Option<Routed> },
    #[tool_op(description = "A device key signs its own fresh enrollment, sealed to this network's sender: how to wake it, and the key its letters are sealed to. The seal replaces its previous one.", example = enroll_example)]
    Enroll {
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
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
    #[tool_query(description = "Null: Routed answers this network's route.", example = route_example)]
    Route,
    #[ask(Reply::Authority(Option<Authority>))]
    #[tool_query(description = "The effective sender and path here, for an open peer link or null for local delivery. Null answer means no permission.", example = sender_example)]
    Sender { link: Option<LinkId> },
    #[ask(Reply::Authority(Option<Authority>))]
    #[tool_query(description = "The path and key the home sender signs with, or null if there is no active route.", example = outbound_example)]
    Outbound,
    #[ask(Reply::Devices(PageResponse<Device>))]
    #[tool_query(description = "A page of the account's sealed registrations still active for the home sender. Follow next even after an empty page.", example = devices_example)]
    Devices { account: u64, page: PageRequest },
    #[ask(Reply::Registration(Option<Registration>))]
    #[tool_query(description = "Kept for apps built before Registered, which answers the same and is the one to read.", example = registration_example)]
    Registration { account: u64, key: Vec<u8> },
    #[ask(Reply::Routed(Option<Open<Routed>>))]
    #[tool_query(description = "This network's push route: the link its sender is trusted over, its sending key, and the relay's address, seal key and web push key. Null while no notice can reach a phone here, until SetRoute.", example = routed_example)]
    Routed,
    #[ask(Reply::Registered(Option<Open<Registration>>))]
    #[tool_query(description = "One device key's sealed registration on an account as it is kept, or null. A device reads its own to see whether its enrollment still stands: null once the sender retired it, and another sender or generation than the current ones once the route or the key's membership moved.", example = registered_example)]
    Registered { account: u64, key: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Route(Option<Route>),
    Authority(Option<Authority>),
    Devices(PageResponse<Device>),
    Registration(Option<Registration>),
    Routed(Option<Open<Routed>>),
    Registered(Option<Open<Registration>>),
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

fn set_route_example() -> Op {
    Op::SetRoute {
        route: Some(Routed {
            link: Some(1),
            key: [1; 32],
            relay: RelayAt {
                at: "https://push.example.org".into(),
                key: [3; 32],
                web: Some(vec![4; 65]),
            },
        }),
    }
}

fn enroll_example() -> Op {
    Op::Enroll {
        sender: [1; 32],
        sealed: Sealed::new(vec![]),
    }
}

fn routed_example() -> Query {
    Query::Routed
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

fn registered_example() -> Query {
    Query::Registered {
        account: 15,
        key: vec![1; 32],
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
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
