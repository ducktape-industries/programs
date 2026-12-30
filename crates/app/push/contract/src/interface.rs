//! What the push role keeps of a network's route and of each enrolled device, as a device reads it
//! back. Whatever program a network seats at the role answers with these.
use abi::NetworkId;
use abi::carrier::crosspond::LinkId;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::Key;

pub const ROLE: &str = notifications_contract::CARRIER;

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

/// How notices reach devices whose app is closed, while they do: the sending key, held by a computer
/// this program runs on, and the network whose relay they go through, none for a relay of this
/// network's own.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waking {
    pub key: Key,
    pub through: Option<NetworkId>,
}

/// What a peer told a sending key answers: its relay as another network reaches it, by its URL, or
/// why it has none to say.
pub type RelaySaid = Result<Open<RelayAt>, String>;

/// The route a network asked for through another's relay, until that relay is known.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RouteAsked {
    pub network: NetworkId,
    pub key: Key,
    pub stands: Asking,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Asking {
    /// Asked as a link to the network is open.
    ForALink = 0,
    /// Its push was told the key over this link, in the packet of this number.
    ForItsAnswer { link: LinkId, seq: u64 } = 1,
    /// Nothing came of it.
    Ended { why: String } = 2,
}

/// The batch of notices handed to the relay last: by which sending key, under which number of that key's,
/// and at which block, that of its newest try.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Handed {
    pub key: Key,
    pub sequence: u64,
    pub at: u64,
    pub stands: Stands,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Stands {
    /// On its way: the relay has not answered.
    Out = 0,
    /// The relay took it, or will never take it.
    Over = 1,
    /// It came back with no answer that ends it, so its sender hands it again.
    Failed { why: String } = 2,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Registration {
    pub generation: u64,
    pub sender: Key,
    pub order: u64,
    pub sealed: Vec<u8>,
}
