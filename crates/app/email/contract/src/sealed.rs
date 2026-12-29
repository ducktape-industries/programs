//! A mail as it is sealed and what stands inside: its content key, wrapped to its mailbox, its
//! envelope and its body. `README.md` § Seal a mail says how the bytes are made.
use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use conversations_contract::Block;

use crate::{BlobId, MailboxId, ThreadId};

pub const SCHEME: &str = "ducktape-email/1";
/// What one part of a body takes sealed, which fills one blob, and how much of the body it holds.
pub const SEALED_PART: usize = 1 << 20;
pub const PART: usize = SEALED_PART - 16;
/// The most a body opens to: mail servers outside take no larger mail.
pub const LARGEST: u64 = 25 << 20;
pub const ID: usize = 32;
/// The most a mail's sealed envelope may take of its row.
pub const ENVELOPE: usize = 16 << 10;
/// The most characters of a mail's text its envelope carries.
pub const FIRST_WORDS: usize = 200;

/// A mail sealed: the id it is kept once under, the number of the mailbox key its content key is
/// wrapped to, that wrapped key, its envelope, and the blobs of its body with the bytes they open to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub id: [u8; ID],
    pub key: u32,
    pub content: Vec<u8>,
    pub envelope: Vec<u8>,
    pub body: Vec<BlobId>,
    pub size: u64,
}

/// What each seal of a mail is bound to: its borsh bytes are the HPKE info of a wrapped content key
/// and the associated data of everything sealed under one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Bound {
    pub scheme: String,
    pub network: Vec<u8>,
    pub program: String,
    pub address: String,
    pub mail: [u8; ID],
    pub what: What,
}

/// Which piece of a mail a seal holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum What {
    /// The content key, wrapped to the mailbox's key of this number.
    ToMailbox { key: u32 },
    /// The content key, wrapped to the carrier.
    ToCarrier,
    /// The envelope.
    Envelope,
    /// One part of the body, counted from 0.
    Body { part: u32 },
    /// Why the carrier's mail system refused a letter, at this attempt.
    Why { attempt: u32 },
}

/// A name and an address, as a mail writes them.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Person {
    pub name: String,
    pub address: String,
}

/// Whether the mail system that took a mail in found that the domain of the address in `from` sent
/// it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Sender {
    /// That domain vouches for it (DMARC passed for it, and for no other the mail names).
    Confirmed,
    /// Nothing vouches for it: whoever wrote it may be somebody else.
    NotConfirmed,
    /// It was written here.
    Us,
}

/// What a mailbox's list shows of a mail, so a device opens a list without any body.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Envelope {
    pub from: Person,
    pub sender: Sender,
    pub to: Vec<Person>,
    pub subject: String,
    pub first_words: String,
    pub files: u32,
}

/// The body of a letter written here; the body of a mail that came is the mail itself, byte for
/// byte as it arrived (RFC 5322).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Letter {
    pub from: Person,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub subject: String,
    pub text: String,
    /// The Message-ID it answers, without its angle brackets.
    pub answers: Option<String>,
    /// The Message-IDs of the thread before it, oldest first.
    pub refers: Vec<String>,
    pub files: Vec<File>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct File {
    pub name: String,
    pub content_type: String,
    pub bytes: Vec<u8>,
}

/// What a mailbox's conversation carries, sealed to its group: every secret half its writer knows of
/// the mailbox, by number, so a device that reads the newest opens every mail. Two devices that made
/// a key at once leave two secrets of one number, and a mail opens with one of them.
#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Keyring {
    pub mailbox: MailboxId,
    pub secrets: BTreeSet<(u32, [u8; 32])>,
}

impl Keyring {
    /// The message that carries it: its borsh bytes in hex, as one paragraph.
    pub fn blocks(&self) -> Vec<Block> {
        vec![Block::paragraph(abi::hex(&abi::encode(self)))]
    }

    pub fn of_blocks(blocks: &[Block]) -> Option<Keyring> {
        let [block] = blocks else {
            return None;
        };
        let [span] = block.spans() else {
            return None;
        };
        abi::decode(&abi::unhex(&span.text)?).ok()
    }
}

impl Bound {
    pub fn of(network: &[u8], program: &str, address: &str, mail: [u8; ID], what: What) -> Bound {
        Bound {
            scheme: SCHEME.to_owned(),
            network: network.to_vec(),
            program: program.to_owned(),
            address: address.to_owned(),
            mail,
            what,
        }
    }

    pub fn bytes(&self) -> Vec<u8> {
        abi::encode(self)
    }
}

impl What {
    /// The XChaCha20-Poly1305 nonce of this piece: a content key seals each piece once.
    pub fn nonce(&self) -> [u8; 24] {
        let mut nonce = [0; 24];
        let written = abi::encode(self);
        nonce[..written.len()].copy_from_slice(&written);
        nonce
    }
}

/// An address as every mailbox, seal and query writes it: in lower case, with one `@` between a
/// name and a domain; `None` for anything else.
pub fn address(written: &str) -> Option<String> {
    let written = written.trim().to_lowercase();
    let (name, domain) = written.split_once('@')?;
    let plain = |part: &str| {
        let has_words = !part.is_empty();
        has_words && !part.contains(|c: char| c == '@' || c.is_whitespace() || c.is_control())
    };
    let whole = plain(name) && plain(domain);
    whole.then(|| format!("{name}@{domain}"))
}

/// The domain of an address `address` wrote.
pub fn domain(address: &str) -> &str {
    address.rsplit_once('@').map_or("", |(_, domain)| domain)
}

/// The part of an address from its last plus sign on, `+orders@example.org` of `mina+orders@example.org`:
/// the ending whose mailbox, where one is open, takes mail to every address that has it.
pub fn ending(address: &str) -> Option<&str> {
    let (name, _) = address.rsplit_once('@')?;
    name.rfind('+').map(|plus| &address[plus..])
}

/// The identifier a carrier puts in the `References` of each letter of a thread, `mac` its own over
/// the thread, so an answer to any of them names the thread.
pub fn thread_reference(thread: ThreadId, mac: &str, domain: &str) -> String {
    format!("thread.{thread}.{mac}@{domain}")
}

/// The thread and the mac of a `thread_reference` on this domain.
pub fn referred_thread<'a>(reference: &'a str, on: &str) -> Option<(ThreadId, &'a str)> {
    let (named, at) = reference.rsplit_once('@')?;
    let ours = at.eq_ignore_ascii_case(on);
    let (thread, mac) = named.strip_prefix("thread.")?.split_once('.')?;
    let thread = thread.parse().ok()?;
    ours.then_some((thread, mac))
}

#[test]
fn an_address_is_one_name_at_one_domain_in_lower_case() {
    assert_eq!(
        address(" Support@Example.ORG ").as_deref(),
        Some("support@example.org")
    );
    for wrong in [
        "",
        "support",
        "@example.org",
        "support@",
        "a@b@c",
        "a b@c",
        "a@b\nc",
    ] {
        assert_eq!(address(wrong), None, "{wrong}");
    }
}

#[test]
fn an_address_ends_from_its_last_plus_sign_on() {
    let ending_of = [
        ("mina+orders@example.org", Some("+orders@example.org")),
        ("mina+a+orders@example.org", Some("+orders@example.org")),
        ("+orders@example.org", Some("+orders@example.org")),
        ("mina@example.org", None),
        ("mina@a+b.org", None),
    ];
    for (address, its) in ending_of {
        assert_eq!(ending(address), its, "{address}");
    }
}

#[test]
fn a_thread_reference_names_its_thread_on_its_own_domain_alone() {
    let reference = thread_reference(7, "ab12", "example.org");
    assert_eq!(
        referred_thread(&reference, "Example.org"),
        Some((7, "ab12"))
    );
    assert_eq!(referred_thread(&reference, "example.com"), None);
    assert_eq!(
        referred_thread("cad1@mail.example.org", "example.org"),
        None
    );
}

#[test]
fn each_piece_of_a_mail_has_a_nonce_of_its_own() {
    let mut nonces: Vec<_> = [
        What::ToMailbox { key: 1 },
        What::ToCarrier,
        What::Envelope,
        What::Body { part: 0 },
        What::Body { part: 1 },
        What::Why { attempt: 1 },
        What::Why { attempt: 2 },
    ]
    .iter()
    .map(What::nonce)
    .collect();
    let pieces = nonces.len();
    nonces.sort();
    nonces.dedup();
    assert_eq!(nonces.len(), pieces);
}

#[test]
fn a_keyring_is_read_back_from_the_message_that_carries_it_and_from_no_other() {
    let ring = Keyring {
        mailbox: 3,
        secrets: [(1, [7; 32]), (2, [8; 32]), (2, [9; 32])].into(),
    };
    assert_eq!(Keyring::of_blocks(&ring.blocks()), Some(ring.clone()));
    let twice = [ring.blocks(), ring.blocks()].concat();
    for other in [
        Vec::new(),
        vec![Block::paragraph("hello")],
        vec![Block::Divider],
        twice,
    ] {
        assert_eq!(Keyring::of_blocks(&other), None, "{other:?}");
    }
}
