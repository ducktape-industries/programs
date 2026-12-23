//! What a device and its network's sender seal to each other: the enrollment that says how to wake
//! the device, the letter each wake carries it, and the envelope a provider hands that letter over
//! in. A phone installed today reads and writes these for as long as it is installed, so each is
//! sealed as an `Open`: what one end adds, the other passes over.
use abi::AccountNumber;
use abi::open::Open;
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD as URL};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::{Key, Token};

/// The field of a provider's payload that carries a letter to the device.
pub const CARRIED: &str = "wake";

/// Bytes sealed to a key, and in the interface what they hold once opened.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed<T> {
    pub bytes: Vec<u8>,
    holds: [T; 0],
}

impl<T> Sealed<T> {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, holds: [] }
    }
}

/// The key of a device, and in the interface what is sealed to it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reads<T> {
    pub key: Key,
    reads: [T; 0],
}

impl<T> Reads<T> {
    pub fn new(key: Key) -> Self {
        Self { key, reads: [] }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Enrollment {
    Device(Enrolled),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Enrolled {
    pub holder: Holder,
    pub sender: Key,
    pub letters: Reads<Open<Letter>>,
    pub token: Sealed<Open<Token>>,
}

/// The device an enrollment or a letter is of: on which network, for which account, under which of
/// its keys and at which generation of that key's membership.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Holder {
    pub network: Vec<u8>,
    pub account: AccountNumber,
    pub key: Vec<u8>,
    pub generation: u64,
}

impl Enrollment {
    pub fn seal(
        &self,
        program: &str,
        random: &delivery::Seeds,
    ) -> Result<Sealed<Open<Enrollment>>, delivery::Refused> {
        let Enrollment::Device(device) = self;
        let recipient = delivery::node_recipient(&device.sender)?;
        let opened = abi::encode(&Open::of(self));
        let letter = abi::encode(&(program.to_owned(), opened));
        delivery::seal(recipient, random, &letter).map(Sealed::new)
    }

    /// The device this opened enrollment is of, unless it was sealed as another's or to another sender.
    pub fn of(opened: &[u8], holder: &Holder, sender: &Key) -> Option<Enrolled> {
        let Enrollment::Device(device) = abi::decode::<Open<_>>(opened).ok()?.read()?;
        let its_own = device.holder == *holder && device.sender == *sender;
        its_own.then_some(device)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Letter {
    Told(Told),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Told {
    pub holder: Holder,
    /// The number of the notice's change in the record of the notifications role.
    pub change: u64,
    pub what: What,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum What {
    /// A notice to show, whose words the device reads from its network.
    Notice,
    /// A ring, and who rings where an account does: a phone names its caller before it can ask.
    Ring { by: Option<String> },
    /// The notice, or the ring, that change `added` told is over.
    Over { added: u64 },
}

/// A letter as the device that holds the key it was sealed to reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Opened {
    Told {
        change: u64,
        what: What,
    },
    /// Sealed to this device, and in a shape it does not know or for what it held before.
    Unread,
}

impl Letter {
    /// What is sealed to the device.
    pub fn written(&self) -> Vec<u8> {
        abi::encode(&Open::of(self))
    }

    /// None where the letter is sealed to another key.
    pub fn open(pending: delivery::Pending, sealed: &[u8], holder: &Holder) -> Option<Opened> {
        let bytes = pending.accept(sealed).ok()?;
        let letter = abi::decode::<Open<Letter>>(&bytes);
        Some(match letter.ok().and_then(|letter| letter.read()) {
            Some(Letter::Told(told)) if told.holder == *holder => Opened::Told {
                change: told.change,
                what: told.what,
            },
            _ => Opened::Unread,
        })
    }
}

pub fn carried(letter: &[u8]) -> String {
    URL.encode(letter)
}

pub fn uncarried(text: &str) -> Option<Vec<u8>> {
    URL.decode(text).ok()
}
