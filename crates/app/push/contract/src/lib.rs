//! The push wire between a network's sender, the app publisher's relay (pushd) and a device: the
//! batch the sender signs and the receipt the relay answers, what a device and the sender seal to
//! each other (`device`), what its person saw (`seen`), the cards it shows (`cards`), and what it
//! asks of the push role (`interface`).
pub mod cards;
mod device;
pub mod devices;
mod interface;
mod seen;
#[cfg(test)]
mod tests;

pub use abi::carrier::crosspond::LinkId;
use abi::open::Open;
use abi::{BlobId, NetworkId};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as URL;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use cards::{Card, Shown};
pub use device::*;
use devices::{Device, Retired};
pub use interface::*;
pub use seen::*;
use store::progress::ProgressAsk;
use store::{PageRequest, PageResponse};
use subscriptions_contract::Announcement;

pub const PROGRAM: &str = "ducktape-industries/push";
pub const PURPOSE: &str = "push-batch/v1";
pub const BATCH_TARGET: &str = "/v1/batch";
pub const BATCH_HEADER: &str = "push-batch";

const SENDER_QUERY: u8 = 1;
const AUTHORITY_REPLY: u8 = 1;
const ADDRESS: &str = "@ducktape-industries/task/1961";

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
    /// A card the device shows moves on; its letter is a `Progress`, sealed to the card.
    Card(Shown),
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
    /// One Live Activity of an Apple device.
    AppleCard {
        token: String,
        sandbox: bool,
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
    "How a network's notices and calls reach a phone or browser whose app is closed. Read Routed when someone asks why their phone stays quiet: null means this network has no push yet, and SetRoute gives it one, by the validators' vote or the holder of this program's name. It holds the network's route (the key of the node that sends, and the app publisher's relay, trusted over a crosspond link or here) and each device's sealed enrollment, and its placement on the sending node wakes one device of an account for each notice the notifications role rings or alerts, and again when that notice is over. Where another of the account's devices is up, an alert waits a minute for its person to see it there first, and goes to no phone if they did. A device also raises a card of one thing (a task, a call) to its lock screen, and the placement moves it as that thing's program announces that it moved on, until it is over. Neither the relay nor the chain reads what a notice or a card says."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Refused: SetRoute selects the sender, with the relay's web key beside its address, and only a phone that reads today's letters enrolls with it.", returns = Update, example = set_example)]
    SetSender { route: Option<Route> },
    #[tool_op(ends = at_once, description = "Only a verified peer push role, delivered through crosspond, can set or revoke its sending key.", example = delegated_example)]
    Delegated { key: Option<Key> },
    #[tool_op(ends = at_once, description = "Refused: Enroll registers a device that reads today's letters.", example = register_example)]
    Register { sender: Key, sealed: Vec<u8> },
    #[tool_op(ends = at_once, description = "The device signing this frame removes its own registration and every card it raised.", example = unregister_example)]
    Unregister,
    #[tool_op(ends = at_once, description = "SendBatch with the body in a blob the network holds already, as senders built before SendBatch hand it. Only a frame signed by the route's sending key.", example = send_example)]
    Send {
        signed: Signed,
        body: BlobId,
        wakes: Vec<Retired>,
    },
    #[tool_op(ends = at_once, description = "Give this network its push sender, so notices reach phones and browsers: the validators' vote or the holder of this program's name sets the route. key is the node key of the node this program is placed on, which signs every batch and reads what each notice says to write its letter, all but a message said sealed, so name a node that may read them. relay is the app publisher's relay: at where it is reached (its https URL, asked through egress's http, or the name of an egress service on this network whose base is that URL), key the key devices seal their provider tokens to, web the key a browser subscribes with (null where it reaches no browser). link is the crosspond link to the network that keeps the sending keys this relay trusts, or null where this network keeps them itself; a network that already sends through a relay answers its relay in Routed, so read it from the network you link to; an at that is a name there is that network's own, and its URL is the base its egress answers in Endpoint. Null clears the route and stops push here. Returns the status of any revocation and the crosspond sequence of a new grant, not delivery receipts.", returns = Update, example = set_route_example)]
    SetRoute { route: Option<Routed> },
    #[tool_op(ends = at_once, description = "A device key signs its own fresh enrollment, sealed to this network's sender: how to wake it, and the key its letters are sealed to. The seal replaces its previous one.", example = enroll_example)]
    Enroll {
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
    },
    #[tool_op(ends = at_once, description = "A device key puts a card of the thing at address (a duck:// path without the network, like @ducktape-industries/task/1961) on its own lock screen: asks is how that thing's program is asked its progress, the tags its link_progress query and that query's reply open with (network_encode shows the first byte of the query), and sealed is the card's enrollment, sealed to this network's sender. From here the card moves each time the program announces at address, and goes once the thing is over, or once nothing can be sent to it any more. Raising it again replaces its seal. Refused where the program answers no progress that anyone may read, or answers that it is over.", example = raise_example)]
    RaiseCard {
        address: String,
        asks: ProgressAsk,
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
    },
    #[tool_op(ends = at_once, description = "The device signing this frame took down its card of address, as Cards answers it: nothing is sent to it any more.", example = lower_example)]
    LowerCard { address: String },
    #[tool_op(ends = at_once, description = "From the program at the subscriptions role: something happened at an address a card shows, so the sender moves the cards of that address. Not for people or agents.", example = announced_example)]
    Announced(Announcement),
    #[tool_op(ends = at_once, description = "The sending node names the cards it can send nothing to: raised to another sender or by a key whose membership moved since, or under a seal that does not open or a key nothing seals to. Each is dropped, unless it was raised again since, and its device raises it anew when it sees it gone. Only a frame signed by the route's sending key.", example = drop_example)]
    DropCards { cards: Vec<Retired> },
    #[tool_op(ends = at_once, description = "The sending node names the devices whose enrollment it cannot read: sealed in a shape an older app wrote, to another key, or as another device's. Each is dropped, unless it enrolled again since, and its app enrolls it anew when it sees it gone. Only a frame signed by the route's sending key.", example = drop_devices_example)]
    DropDevices { devices: Vec<Retired> },
    #[tool_op(ends = at_once, description = "A device key says which notices its person saw on it: the numbers of their changes at the notifications role, as a Saw sealed to this network's sender, which reads a page of them (100) from one op and passes over the rest. One that still waits goes to no phone, and one that went is taken down there. It is kept until the sender took it in. Ask SeenTo first: where that answers null nothing is kept, since no other device of the account is woken.", example = seen_example)]
    Seen {
        sender: Key,
        sealed: Sealed<Open<Saw>>,
    },
    #[tool_op(ends = at_once, description = "The sending node took in what these devices said was seen, so it is kept no more. Only a frame signed by the route's sending key.", example = drop_seen_example)]
    DropSeen { seen: Vec<SeenAt> },
    #[tool_op(ends = at_once, description = "The sending node keeps back alerts to accounts another of whose devices is up: a minute on, this program's own scheduled run says with Waited that each account's alerts up to a change waited long enough. Only a frame signed by the route's sending key.", example = wait_example)]
    Wait { waits: Vec<Waiting> },
    #[tool_op(ends = at_once, description = "What Wait booked: these alerts waited long enough, so the sender sends the ones nobody saw. This program's own scheduled run alone.", example = waited_example)]
    Waited { waits: Vec<Waiting> },
    #[tool_op(ends = at_once, description = "The sending node hands the relay a batch: its signed header, the body itself (the wakes, encoded, as the header's digest binds them) and, in the body's order, the registration each wake was built from. Push posts the body through egress to the route's relay with the header in `push-batch` and removes each registration or card whose wake the relay's receipt calls gone, unless it was replaced since. Only a frame signed by the route's sending key.", example = send_batch_example)]
    SendBatch {
        signed: Signed,
        body: Vec<u8>,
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
    #[ask(Reply::Cards(PageResponse<Open<Card>>))]
    #[tool_query(description = "The cards one device key raised on an account, by address. stands is false once the route's sender or the key's membership moved, and then the device raises the card again.", example = cards_example)]
    Cards {
        account: u64,
        key: Vec<u8>,
        page: PageRequest,
    },
    #[ask(Reply::Cards(PageResponse<Open<Card>>))]
    #[tool_query(description = "The cards that show the thing at address (a duck:// path without the network), every device's.", example = cards_at_example)]
    CardsAt { address: String, page: PageRequest },
    #[ask(Reply::SeenTo(Option<Key>))]
    #[tool_query(description = "The key one device of an account seals a Seen to, this network's sending key, while another of the account's devices is registered with it. Null where none is, and then nobody is to be told what was seen on this one.", example = seen_to_example)]
    SeenTo { account: u64, key: Vec<u8> },
    #[ask(Reply::Says(Option<Open<Says>>))]
    #[tool_query(description = "What the notice of one change at the notifications role says: the notice, its words and what it is made of as that role's Told answers them, and the name, picture and kind of the account that said it. The sender puts it in the letter that wakes a phone, so the phone shows it with no network asked. Null for a notice taken back and for one its program has nothing left to say of. Answered only to the route's sending key: anyone else reads a notice of theirs with Told.", example = says_example)]
    Says { change: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Route(Option<Route>),
    Authority(Option<Authority>),
    Devices(PageResponse<Device>),
    Registration(Option<Registration>),
    Routed(Option<Open<Routed>>),
    Registered(Option<Open<Registration>>),
    Cards(PageResponse<Open<Card>>),
    SeenTo(Option<Key>),
    Says(Option<Open<Says>>),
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

fn raise_example() -> Op {
    Op::RaiseCard {
        address: ADDRESS.into(),
        asks: ProgressAsk {
            query: 33,
            reply: 25,
        },
        sender: [1; 32],
        sealed: Sealed::new(vec![]),
    }
}

fn lower_example() -> Op {
    Op::LowerCard {
        address: ADDRESS.into(),
    }
}

fn announced_example() -> Op {
    Op::Announced(Announcement {
        n: 1,
        addresses: vec![ADDRESS.into()],
        kind: "progress".into(),
        by: None,
        height: 7,
        text: "task 1961 moved on".into(),
        settles: false,
        asks: false,
        closed: false,
        related: Vec::new(),
        event: Vec::new(),
    })
}

fn cards_example() -> Query {
    Query::Cards {
        account: 15,
        key: vec![1; 32],
        page: PageRequest::default(),
    }
}

fn cards_at_example() -> Query {
    Query::CardsAt {
        address: ADDRESS.into(),
        page: PageRequest::default(),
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

fn signed_example() -> Signed {
    Signed {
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
    }
}

fn send_example() -> Op {
    Op::Send {
        signed: signed_example(),
        body: BlobId::Sha256([0; 32]),
        wakes: vec![],
    }
}

fn send_batch_example() -> Op {
    Op::SendBatch {
        signed: signed_example(),
        body: vec![],
        wakes: vec![],
    }
}

fn drop_devices_example() -> Op {
    Op::DropDevices {
        devices: vec![Retired {
            account: 15,
            key: vec![1; 32],
            sealed: [0; 32],
        }],
    }
}

fn drop_example() -> Op {
    Op::DropCards {
        cards: vec![Retired {
            account: 15,
            key: vec![1; 32],
            sealed: [0; 32],
        }],
    }
}

fn seen_example() -> Op {
    Op::Seen {
        sender: [1; 32],
        sealed: Sealed::new(vec![]),
    }
}

fn drop_seen_example() -> Op {
    Op::DropSeen {
        seen: vec![SeenAt {
            account: 15,
            order: 3,
        }],
    }
}

fn wait_example() -> Op {
    Op::Wait {
        waits: vec![Waiting {
            account: 15,
            through: 42,
        }],
    }
}

fn waited_example() -> Op {
    Op::Waited {
        waits: vec![Waiting {
            account: 15,
            through: 42,
        }],
    }
}

fn seen_to_example() -> Query {
    Query::SeenTo {
        account: 15,
        key: vec![1; 32],
    }
}

fn says_example() -> Query {
    Query::Says { change: 42 }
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
