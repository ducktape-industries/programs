//! The apps that mail from an address: the words a person approved for each, a letter one asked for as it
//! lies sealed, and what its carrier makes of it. `README.md` § Have an app of yours send mail.
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use email_trait::{Blank, NotFilled, Piece, Unfit, Wording};

use crate::{AccountNumber, BlobId, ID, MailboxId, Stamp, Under};

/// The form an app's letter is sealed in, as its `Sealing` names it: `with` is a [`SealedWith`], and what a
/// device makes of it a [`Slip`].
pub const LETTER_FORM: &str = "ducktape-email/1/letter";
/// How many letters every app of a network sends in a day together, while its owners set no other number.
pub const TOGETHER_A_DAY: u32 = 100;
/// How many words one app has approved at most for one address.
pub const WORDINGS: usize = 20;
/// The most a letter's sealed `filling` takes.
pub const FILLING: usize = 24 << 10;
const ASKED_PATH: &str = "/asked/";

/// All that a letter for an app is sealed with, and to what every piece of it is bound.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedWith {
    pub network: Vec<u8>,
    pub program: String,
    pub address: String,
    pub mailbox: MailboxId,
    pub under: Under,
    /// The carrier's X-Wing key.
    pub opens: Vec<u8>,
}

impl SealedWith {
    /// What an app's screen was answered, where that is of the form this code seals in.
    pub fn of(sealing: &email_trait::Sealing) -> Option<SealedWith> {
        let known = (sealing.form == LETTER_FORM).then_some(&sealing.with)?;
        abi::decode(known).ok()
    }
}

/// One letter for an app, as a device sealed it: its id, a content key made for it alone, sealed for the
/// address's readers as a mail's is ([`Sealed`](crate::Sealed)) and wrapped to the carrier, and a
/// [`Filling`] under that key.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Slip {
    pub id: [u8; ID],
    pub key: u32,
    pub content: Vec<u8>,
    pub to_carrier: Vec<u8>,
    pub filling: Vec<u8>,
}

/// The address a letter goes to and what fills its blanks, by their names. A carrier writes it for this app
/// and in words of this name alone, so another that copies the bytes sends nothing with them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Filling {
    pub app: String,
    pub words: String,
    pub to: String,
    pub blanks: Vec<(String, String)>,
}

/// A letter an app asked for, as its carrier reads it at the door to write it. `apps` is every id the app
/// has had, since a device may have sealed the letter while it ran under an earlier one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToWrite {
    pub network: Vec<u8>,
    pub program: String,
    pub address: String,
    pub apps: Vec<String>,
    pub words: Wording,
    pub slip: Slip,
}

/// What a carrier made of a letter an app asked for.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Writing {
    /// The words with their blanks filled: the envelope, and the parts of a `Letter`, sealed under its
    /// content key as those of a letter a person wrote.
    Written {
        envelope: Vec<u8>,
        body: Vec<BlobId>,
        size: u64,
    },
    NotWritten {
        why: NotWritten,
    },
}

/// Why a carrier wrote no letter, with nothing of what was sealed in it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum NotWritten {
    /// It is sealed to another carrier, or for another app, address or words.
    NotOpened,
    /// What it goes to is no address.
    NoAddress,
    NotFilled {
        how: NotFilled,
    },
}

/// Words that a person approved for an app: whoever decided about the address then, and when.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Approved {
    pub words: Wording,
    pub by: AccountNumber,
    pub at: Stamp,
}

/// An app that may mail from an address: how many letters a day, how many it sent today (UTC), and its
/// words, by name.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct App {
    pub program: String,
    pub a_day: u32,
    pub sent_today: u32,
    pub words: Vec<Open<Approved>>,
}

/// What every app of the network may send in a day together, and sent today.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Together {
    pub a_day: u32,
    pub sent_today: u32,
}

/// The app a letter was written for, and the name of its words.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WrittenFor {
    pub program: String,
    pub words: String,
}

impl NotWritten {
    pub fn said(&self) -> String {
        match self {
            NotWritten::NotOpened => {
                "it is sealed to another mail server, or for another app or other words".to_owned()
            }
            NotWritten::NoAddress => "whom it goes to is no email address".to_owned(),
            NotWritten::NotFilled { how } => how.said(),
        }
    }
}

/// Where a carrier is told of a letter an app asked for, and where it reads it at the door.
pub fn asked_path(mailbox: MailboxId, id: &[u8; ID]) -> String {
    format!("{ASKED_PATH}{mailbox}/{}", abi::hex(id))
}

/// The mailbox and the id of an `asked_path`.
pub fn told_asked(path: &str) -> Option<(MailboxId, [u8; ID])> {
    let (mailbox, id) = path.strip_prefix(ASKED_PATH)?.split_once('/')?;
    Some((mailbox.parse().ok()?, abi::unhex(id)?.try_into().ok()?))
}

#[test]
fn the_path_of_a_letter_an_app_asked_for_names_it() {
    let path = asked_path(41, &[0xab; ID]);
    assert_eq!(told_asked(&path), Some((41, [0xab; ID])));
    for wrong in ["/asked/41", "/asked/41/ab", "/letter/41/1", "/asked/a/00"] {
        assert_eq!(told_asked(wrong), None, "{wrong}");
    }
}
