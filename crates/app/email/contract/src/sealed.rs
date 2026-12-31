//! A mail as it is sealed and what stands inside: its content key, sealed for its mailbox's readers, its
//! envelope and its body. `README.md` § Seal a mail says how the bytes are made.
use std::collections::BTreeSet;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use messaging_trait::Block;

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
pub const CONTENT: usize = 4 << 10;
/// The most characters of a mail's text its envelope carries.
pub const FIRST_WORDS: usize = 200;
pub const WRAPPED: usize = 1168;

/// A mail sealed: the id it is kept once under, its content key ([`Sealed::content_key`] reads `key` and
/// `content`), its envelope, and the blobs of its body with the bytes they open to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Sealed {
    pub id: [u8; ID],
    pub key: u32,
    pub content: Vec<u8>,
    pub envelope: Vec<u8>,
    pub body: Vec<BlobId>,
    pub size: u64,
}

/// A content key from before its mailbox had a key at the role `encryption`: wrapped to the one of this
/// number that the mailbox had of its own, and bound to the address the mail came to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Earlier {
    pub key: u32,
    pub address: String,
    pub wrapped: Vec<u8>,
}

impl Sealed {
    pub fn is_earlier(&self) -> bool {
        self.content.len() == WRAPPED
    }

    pub fn under_a_key(&self) -> Option<encryption_role::Sealed> {
        let sealed = encryption_role::Sealed {
            version: self.key,
            bytes: self.content.clone(),
        };
        (!self.is_earlier()).then_some(sealed)
    }

    pub fn content_key(&self, address: &str) -> encryption_role::Sealed {
        self.under_a_key().unwrap_or_else(|| {
            let earlier = Earlier {
                key: self.key,
                address: address.to_owned(),
                wrapped: self.content.clone(),
            };
            encryption_role::Sealed {
                version: 0,
                bytes: abi::encode(&earlier),
            }
        })
    }

    pub fn item(&self) -> String {
        item(&self.id)
    }
}

pub fn item(id: &[u8; ID]) -> String {
    format!("mail/{}", abi::hex(id))
}

pub fn item_id(name: &str) -> Option<[u8; ID]> {
    abi::unhex(name.strip_prefix("mail/")?)?.try_into().ok()
}

/// A mail as the notice of one from before its mailbox had a key at the role `encryption` carries it, its
/// body left out: a device opens it with the `Keyring` it was lent of `mailbox` (`Mailbox::home`).
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Noted {
    pub mailbox: MailboxId,
    pub address: String,
    pub sealed: Sealed,
}

impl Noted {
    /// The form's name in a notice said sealed.
    pub const FORM: &str = "ducktape-email/1/noted";
}

/// The same of any later mail, with the program that a device was lent its mailbox's key by: the one at
/// the role `encryption` as the notice was read.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NotedBy {
    pub by: String,
    pub mail: Noted,
}

impl NotedBy {
    pub const FORM: &str = "ducktape-email/2/noted";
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
    /// The content key, wrapped to the mailbox's own key of this number.
    ToMailbox { key: u32 },
    /// The content key, wrapped to the carrier.
    ToCarrier,
    /// The envelope.
    Envelope,
    /// One part of the body, counted from 0.
    Body { part: u32 },
    /// Why the carrier's mail system refused a letter, at this attempt.
    Why { attempt: u32 },
    /// The [`Filling`](crate::Filling) of a letter an app asked for.
    Filling,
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
    /// How many files hang on it, the pictures that stand in its page left out.
    pub files: u32,
}

/// What a mailbox's conversation carried, sealed to its group, before its keys were at the role
/// `encryption`: every secret half its writer knew of the mailbox, by number, so a device that reads the
/// newest opens every mail of then. Two devices that made a key at once left two secrets of one number,
/// and a mail opens with one of them.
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
fn a_content_key_is_an_earlier_one_by_its_length_alone() {
    let sealed = |content: usize| Sealed {
        id: [10; ID],
        key: 4,
        content: vec![1; content],
        envelope: Vec::new(),
        body: Vec::new(),
        size: 0,
    };
    let of = sealed(WRAPPED).content_key("support@example.org");
    let earlier = Earlier {
        key: 4,
        address: "support@example.org".into(),
        wrapped: vec![1; WRAPPED],
    };
    assert_eq!((of.version, abi::decode(&of.bytes).unwrap()), (0, earlier));
    for length in [WRAPPED - 1, WRAPPED + 1] {
        let of = sealed(length).content_key("support@example.org");
        assert_eq!((of.version, of.bytes), (4, vec![1; length]));
    }
}

#[test]
fn a_mails_name_gives_back_its_id() {
    assert_eq!(item(&[10; ID]), format!("mail/{}", "0a".repeat(ID)));
    assert_eq!(item_id(&item(&[10; ID])), Some([10; ID]));
    for other in ["", "mail/0a", "key/2/ab"] {
        assert_eq!(item_id(other), None, "{other}");
    }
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
