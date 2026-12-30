//! Every table email keeps beside the addresses (the contract's `ADDRESSES`), and the rows only it reads:
//! carriers by domain, mailboxes and who reads them, the addresses that appeared under an ending, mails
//! under their threads, each mailbox's threads newest first, how far each reader has seen and what each
//! has still to see, what was kept once already, the letters on their way, and what later runs still owe.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use store::{Item, Map, Set};

use crate::{
    ADDRESSES, AccountNumber, Carrier, ID, Mail, MailId, MailboxId, MailboxKey, Stamp, Tag,
    ThreadId,
};

/// A mailbox, and with the last key it had of its own the accounts whose devices were given that, each
/// with how many devices had gone from it by then.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MailboxRow {
    pub address: String,
    pub readers: Vec<AccountNumber>,
    pub key: Option<MailboxKey>,
    pub holders: Vec<(AccountNumber, u64)>,
    pub opened: Stamp,
}

/// An address that appeared under an ending, and its newest mail with when it was kept: none until its
/// first is, in the run that makes the row.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct NameRow {
    pub address: String,
    pub within: MailboxId,
    pub opened: Stamp,
    pub newest: Option<(MailId, Stamp)>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ThreadRow {
    pub mailbox: MailboxId,
    pub mails: u32,
    pub archived: bool,
    pub newest: MailId,
    pub newest_in: Option<MailId>,
    pub newest_out: Option<MailId>,
    /// How many times its notices were reported while this program numbered them.
    pub reported: u64,
}

pub const CARRIERS: Map<String, Carrier> = Map::new("c/");
pub const MAILBOXES: Map<MailboxId, MailboxRow> = Map::new("b/");
pub const NEXT_MAILBOX: Item<MailboxId> = Item::new("next-mailbox");
/// The addresses that appeared under an ending, numbered with the mailboxes.
pub const NAMES: Map<MailboxId, NameRow> = Map::new("e/");
/// An ending's addresses, the one with the newest mail first.
pub const NAMED: Map<(MailboxId, u64), MailboxId> = Map::new("i/");
/// Each reader's mailboxes, with the newest mail there was when they began to read each: what came
/// up to then counts as seen.
pub const READING: Map<(AccountNumber, MailboxId), MailId> = Map::new("r/");
pub const MAILS: Map<(ThreadId, MailId), Mail> = Map::new("m/");
pub const THREAD_OF: Map<MailId, ThreadId> = Map::new("o/");
pub const NEXT_MAIL: Item<MailId> = Item::new("next-mail");
pub const THREADS: Map<ThreadId, ThreadRow> = Map::new("t/");
/// A mailbox's threads by `mails::shelf`, the one with the newest mail first. Under an ending's stand
/// those of every address that appeared under it too, beside their own.
pub const LISTED: Map<(MailboxId, u8, u64), ThreadId> = Map::new("y/");
pub const SEEN: Map<(ThreadId, AccountNumber), MailId> = Map::new("s/");
/// The mail each sealed id was kept as, by the mailbox its address's mails are known by
/// (`closing::known_by`): a deleted one's and a closed address's too, so none is kept twice.
pub const KEPT: Map<(MailboxId, [u8; ID]), MailId> = Map::new("k/");
/// The first mailbox of each address that was closed once.
pub const FIRST: Map<String, MailboxId> = Map::new("h/");
pub const TAGGED: Map<(MailboxId, Tag), ThreadId> = Map::new("g/");
/// The threads each reader has still to see, and so is told of: by the mailbox whose reader they are
/// and, within that, the thread's own.
pub const UNSEEN: Set<(AccountNumber, MailboxId, MailboxId, ThreadId)> = Set::new("u/");
pub const ON_THEIR_WAY: Set<MailId> = Set::new("w/");
/// The threads somebody deleted that still have mails to clear.
pub const DELETED: Set<ThreadId> = Set::new("d/");
/// Who left which mailbox while notices stood for them, with the mailbox and the thread that was told
/// over last.
pub const LEFT: Map<(AccountNumber, MailboxId), (MailboxId, ThreadId)> = Map::new("v/");
/// The mailboxes of closed addresses that still hold something to clear.
pub const CLOSED: Set<MailboxId> = Set::new("x/");

pub(crate) const TABLES: &[::program::schema::Table] = &[
    CARRIERS.table(),
    MAILBOXES.table(),
    NEXT_MAILBOX.table(),
    ADDRESSES.table(),
    NAMES.table(),
    NAMED.table(),
    READING.table(),
    MAILS.table(),
    THREAD_OF.table(),
    NEXT_MAIL.table(),
    THREADS.table(),
    LISTED.table(),
    SEEN.table(),
    KEPT.table(),
    FIRST.table(),
    TAGGED.table(),
    UNSEEN.table(),
    ON_THEIR_WAY.table(),
    DELETED.table(),
    LEFT.table(),
    CLOSED.table(),
    moves::TABLES[0],
    moves::TABLES[1],
    moves::TABLES[2],
    moves::TABLES[3],
    moves::TABLES[4],
];
