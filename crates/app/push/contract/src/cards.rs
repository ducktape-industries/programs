//! What the relay is told of each move of a card a device shows, since it reads none of the words.
use borsh::{BorshDeserialize, BorshSerialize};
pub use push_role::{Card, ROOM};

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
