//! How notices leave a network, as its people read it: what wakes a phone, the route that was asked for,
//! and the batch handed to the relay last.
use abi::NetworkId;
use abi::carrier::crosspond::LinkId;
use abi::open::{Later, Open};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Key, LimitReached, RelayAt};

/// How notices reach devices whose app is closed, while they do: the sending key, held by a computer
/// this program runs on, the network whose relay they go through, none for a relay of this network's
/// own, and the limit of today where that network set one and it is reached.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Waking {
    pub key: Key,
    pub through: Option<NetworkId>,
    pub limit_reached: Later<Option<LimitReached>>,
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

/// Through which notice a device of an account's showed them last, and that device's key, where one signed
/// it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Received {
    pub through: u64,
    pub on: Option<Vec<u8>>,
}
