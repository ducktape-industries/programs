//! What a carrier and this program say to each other: its signed statements, and the requests at the
//! program's halo door and at the carrier's own address. `README.md` § Build a carrier walks them.
use crate::{ID, MailId, MailboxId, Sealed, ThreadId, Under, Writing};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

/// The namespace a carrier's Ed25519 signature is made under.
pub const SAID: &[u8] = b"ducktape-email/said/1";
pub const SEALING_PATH: &str = "/sealing/";
pub const MAILBOX_PATH: &str = "/mailbox/";
pub const SAID_PATH: &str = "/said";
/// The most earlier mails an arrival names, the nearest ones.
pub const REFERS: usize = 32;

pub type Tag = [u8; 16];

/// A carrier's statement, as the borsh bytes of a `Statement`, and its signature over them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Signed {
    pub statement: Vec<u8>,
    pub signature: Vec<u8>,
}

/// What a carrier says, to one program on one network.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Statement {
    pub network: Vec<u8>,
    pub program: String,
    pub said: Said,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Said {
    /// A mail came to a mailbox: what a carrier built before `CameTo` says.
    Came {
        mailbox: MailboxId,
        sealed: Sealed,
        place: Place,
    },
    /// It takes a letter at this attempt, and sends it if it is given it.
    Took { mail: MailId, attempt: u32 },
    /// What became of a letter it took.
    Went {
        mail: MailId,
        attempt: u32,
        how: Outcome,
    },
    /// A mail came to an address, which gets a mailbox of its own with it where it only has the ending
    /// of one that takes mail.
    CameTo {
        address: String,
        sealed: Sealed,
        place: Place,
    },
    /// What it made of a letter an app asked for, by the mailbox and the id it was told of.
    Wrote {
        mailbox: MailboxId,
        id: [u8; ID],
        how: Writing,
    },
}

/// Where a mail belongs, told without its words: the thread a letter of ours named, and the
/// carrier's keyed tags of its own Message-ID and of those it refers to, the nearest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Place {
    pub thread: Option<ThreadId>,
    pub own: Option<Tag>,
    pub refers: Vec<Tag>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Outcome {
    /// The mail system accepted it, under a Message-ID with this tag where it said which.
    Sent { own: Option<Tag> },
    /// The mail system refused it: why, sealed under the letter's content key.
    Refused { why: Vec<u8> },
    /// It could not open the letter, sealed to other keys than its own, and sent nothing.
    NotOpened,
}

/// What takes mail to an address: whom to say it to, the mailbox whose readers read it, and what the
/// mail's content key is sealed to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealing {
    pub network: Vec<u8>,
    pub program: String,
    pub mailbox: MailboxId,
    pub to: To,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum To {
    /// As anybody encrypts for the mailbox by the name `item(id)`, under this version of its key.
    Under(Under),
    /// Wrapped to the mailbox's own key of this number, while it has no other.
    Key { key: u32, public: Vec<u8> },
}

/// The same as a carrier built before [`Sealing`] reads it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct OpenMailbox {
    pub network: Vec<u8>,
    pub program: String,
    pub mailbox: MailboxId,
    pub key: u32,
    pub public: Vec<u8>,
}

impl From<OpenMailbox> for Sealing {
    fn from(open: OpenMailbox) -> Sealing {
        let OpenMailbox {
            network,
            program,
            mailbox,
            key,
            public,
        } = open;
        Sealing {
            network,
            program,
            mailbox,
            to: To::Key { key, public },
        }
    }
}

/// A letter handed to the carrier that took it; its body's sealed parts follow it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Handed {
    pub network: Vec<u8>,
    pub program: String,
    pub address: String,
    pub thread: ThreadId,
    pub sealed: Sealed,
    pub to_carrier: Vec<u8>,
}

/// Where a carrier is told that a letter waits.
pub fn letter_path(mail: MailId, attempt: u32) -> String {
    format!("/letter/{mail}/{attempt}")
}

/// The letter and the attempt of a `letter_path`.
pub fn told_letter(path: &str) -> Option<(MailId, u32)> {
    let (mail, attempt) = path.strip_prefix("/letter/")?.split_once('/')?;
    Some((mail.parse().ok()?, attempt.parse().ok()?))
}

/// A value and the bytes that go with it in one body: the length of its borsh bytes (a u32,
/// little-endian), those bytes, then the rest.
pub fn framed(head: &impl BorshSerialize, rest: &[&[u8]]) -> Vec<u8> {
    let head = abi::encode(head);
    let length = (head.len() as u32).to_le_bytes();
    let mut bytes = Vec::with_capacity(
        length.len() + head.len() + rest.iter().map(|part| part.len()).sum::<usize>(),
    );
    bytes.extend(length);
    bytes.extend(head);
    rest.iter().for_each(|part| bytes.extend_from_slice(part));
    bytes
}

/// What `framed` made: the value, and the bytes after it.
pub fn unframed<T: BorshDeserialize>(bytes: &[u8]) -> Option<(T, &[u8])> {
    let (length, bytes) = bytes.split_first_chunk::<4>()?;
    let (head, rest) = bytes.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    Some((abi::decode(head).ok()?, rest))
}

#[test]
fn a_letters_path_names_it_and_its_attempt() {
    assert_eq!(told_letter(&letter_path(41, 2)), Some((41, 2)));
    for wrong in ["/letter/41", "/letter/a/1", "/said", "/letter/41/1/"] {
        assert_eq!(told_letter(wrong), None, "{wrong}");
    }
}

#[test]
fn a_framed_value_reads_back_with_what_follows_it() {
    let place = Place {
        thread: Some(7),
        ..Place::default()
    };
    let bytes = framed(&place, &[b"ab", b"c"]);
    assert_eq!(unframed::<Place>(&bytes), Some((place, b"abc".as_slice())));
    assert_eq!(unframed::<Place>(&bytes[..6]), None);
}
