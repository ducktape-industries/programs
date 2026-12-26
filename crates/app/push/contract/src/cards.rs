//! A card a device shows of one thing's progress outside its app: how it is kept and read back, and
//! what the relay is told of each move of it, since it reads none of the words.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::AccountNumber;
use store::progress::ProgressAsk;

use crate::Registration;
use crate::devices::Device;

/// The bytes every letter takes before it is sealed, and the most a card's words take whatever room its
/// device has, so that the push that carries them stays within the 4 KB a phone maker takes of one.
pub const ROOM: usize = 2600;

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

impl Card {
    pub fn device(&self) -> Device {
        Device {
            key: self.key.clone(),
            registration: self.registration.clone(),
        }
    }
}

/// One move of a card, in the clear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub struct Shown {
    /// In seconds. A device passes over a move older than the one it shows.
    pub time: u64,
    /// The stage under way, counted from 0, or as many as there are once all are behind.
    pub at: u32,
    pub turn: Turn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize)]
pub enum Turn {
    Moves,
    /// It moves and the device draws the eye to it.
    Tells,
    /// Its last: the device takes it down at `down`, in seconds, or at once where that is past.
    Ends {
        down: u64,
    },
}
