//! What a phone or a browser asks of whatever program fills the role `push`, so that it is woken while
//! its app is closed: whether and how notices leave this network, its own enrollment, the cards on its
//! lock screen, and what its person saw. What it and its network's sender seal to each other is in
//! `device` and `seen`.
mod device;
mod seen;
#[cfg(test)]
mod tests;

pub use abi::NetworkId;
use abi::carrier::crosspond::LinkId;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use device::*;
use program::{AccountNumber, Feature};
pub use seen::*;
use store::progress::ProgressAsk;
use store::{PageRequest, PageResponse};

pub const ROLE: &str = notifications_role::CARRIER;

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
pub struct Authority {
    pub path: Path,
    pub key: Key,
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

/// The app publisher's relay as a route names it: where it answers, the key a device seals its
/// provider token to, and the key a browser subscribes with, none where it reaches no browser.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RelayAt {
    pub at: String,
    pub key: Key,
    pub web: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Routed {
    pub link: Option<LinkId>,
    pub key: Key,
    pub relay: RelayAt,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub generation: u64,
    pub sender: Key,
    pub order: u64,
    pub sealed: Vec<u8>,
}

/// What a device shows of one thing's progress outside its app.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Card {
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub address: String,
    pub asks: ProgressAsk,
    pub registration: Registration,
    /// Whether the sender still moves it: the route's sender and the key's membership are those it was raised with.
    pub stands: bool,
}

/// Each is a device's own to send, for itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    /// Wake it no more, and take down every card it raised.
    Unregister = 3,
    /// How to wake it, sealed to the sending computer. Again replaces it.
    Enroll {
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
    } = 6,
    /// It shows a card of the thing at `address`, a `duck://` path without the network, whose program
    /// is asked by `asks` how far along the thing is. Again replaces it.
    RaiseCard {
        address: String,
        asks: ProgressAsk,
        sender: Key,
        sealed: Sealed<Open<Enrollment>>,
    } = 7,
    /// It took the card of `address` down.
    LowerCard { address: String } = 8,
    /// What its person saw there, sealed to the sending computer.
    Seen {
        sender: Key,
        sealed: Sealed<Open<Saw>>,
    } = 12,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    /// The key this network sends with and the way to its relay, or none while nothing is sent.
    #[ask(Reply::Authority(Option<Authority>))]
    Outbound = 2,
    /// The sending computer's key and the relay a device enrolls with, or none while no device of this
    /// network is woken.
    #[ask(Reply::Routed(Option<Open<Routed>>))]
    Routed = 5,
    /// One device's own enrollment, by the key it signs with.
    #[ask(Reply::Registered(Option<Open<Registration>>))]
    Registered {
        account: AccountNumber,
        key: Vec<u8>,
    } = 6,
    /// The cards one device shows, by address.
    #[ask(Reply::Cards(PageResponse<Open<Card>>))]
    Cards {
        account: AccountNumber,
        key: Vec<u8>,
        page: PageRequest,
    } = 7,
    /// The key a device seals what its person saw to, or none where no other device of the account
    /// would be told.
    #[ask(Reply::SeenTo(Option<Key>))]
    SeenTo {
        account: AccountNumber,
        key: Vec<u8>,
    } = 9,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Authority(Option<Authority>) = 1,
    Routed(Option<Open<Routed>>) = 4,
    Registered(Option<Open<Registration>>) = 5,
    Cards(PageResponse<Open<Card>>) = 6,
    SeenTo(Option<Key>) = 7,
}

pub struct Contract;

impl program::Interface for Contract {
    const NAME: &'static str = env!("CARGO_PKG_NAME");
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const BY_ROLE: bool = true;
    const ROUTES: &'static [u8] = Query::ANSWERS.routes;
    const OPTIONAL: &'static [Feature] = &[Feature {
        name: "seen",
        without: "a device cannot tell the account's other devices here what its person saw",
        asked: &["op Seen", "query SeenTo"],
    }];
}
