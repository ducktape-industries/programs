//! email's contract: the mailboxes and mails it keeps, the ops and queries on them, and in
//! `carrier.rs` what a mail server speaks to carry them in and out.
mod carrier;
mod discussed;
pub mod examples;
mod sealed;

pub use ::program::{AccountNumber, BlobId, Principal};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use carrier::*;
pub use discussed::{MAILBOX, resource};
pub use sealed::*;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/email";
pub const LANE: &str = "ducktape-industries/email/mail";
pub const BODY: &str = "mail";
pub const THREAD: &str = "thread";

pub type MailboxId = u64;
/// Mails are numbered together, whichever mailbox they are in and whichever way they went.
pub type MailId = u64;
/// A thread is named by its first mail.
pub type ThreadId = MailId;

/// The block something happened in and its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stamp {
    pub height: u64,
    pub time: u64,
}

/// The mail server that carries a domain's mail: the egress service that reaches it, the Ed25519
/// key it signs with and the X-Wing key letters are sealed to.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carrier {
    pub domain: String,
    pub service: String,
    pub signs: [u8; 32],
    pub opens: Vec<u8>,
}

/// The key a mailbox's mail is sealed to: its number there, its X-Wing public half, and the message
/// of the mailbox's conversation whose seal holds the secret half and every earlier one.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct MailboxKey {
    pub n: u32,
    pub public: Vec<u8>,
    pub post: u64,
    pub generation: u64,
    pub epoch: u64,
    pub by: AccountNumber,
}

/// Whether a mailbox takes mail now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Taking {
    /// Its key stands.
    Mail,
    /// No device of its readers has made its first key yet.
    NotYet,
    /// Someone or some device that held its key left, and no reader's device has made the next one.
    NewKeyOwed,
}

/// One address: who reads it, its key, and whether it takes mail.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mailbox {
    pub id: MailboxId,
    pub address: String,
    pub readers: Vec<AccountNumber>,
    pub key: Option<MailboxKey>,
    pub taking: Taking,
    pub opened: Stamp,
}

/// How far a letter got on its way out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Standing {
    /// Waiting for the carrier to take it: it has not gone out.
    Waiting,
    /// The carrier took it and has not said what became of it.
    Taken,
    /// The carrier's mail system accepted it.
    Sent { at: Stamp },
    /// The carrier's mail system refused it: why, sealed as the letter is (`What::Why`).
    Refused { why: Vec<u8> },
    /// It has not gone out: the carrier could not be reached, or holds other keys than the ones the
    /// letter was sealed to.
    NotTaken,
    /// The carrier took it, and was lost before it said what became of it.
    Unknown,
}

/// Which way a mail went.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Way {
    /// From outside to the mailbox.
    In,
    /// Written here: by whom, how many times it was sent on its way, how far it got, and its
    /// content key wrapped to the carrier.
    Out {
        by: AccountNumber,
        attempt: u32,
        standing: Standing,
        to_carrier: Vec<u8>,
    },
}

/// One mail as it is kept, sealed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mail {
    pub id: MailId,
    pub mailbox: MailboxId,
    pub thread: ThreadId,
    pub way: Way,
    pub kept: Stamp,
    pub sealed: Sealed,
}

/// A thread in a mailbox's list: how many mails it holds, whether it is archived, its newest mail,
/// the newest that came in, and the number up to which the asked account has seen its mails.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thread {
    pub id: ThreadId,
    pub mailbox: MailboxId,
    pub mails: u32,
    pub archived: bool,
    pub newest: Mail,
    pub newest_in: Option<MailId>,
    pub seen: Option<MailId>,
}

impl Thread {
    pub fn unread(&self) -> bool {
        self.newest_in > self.seen
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Email inside the network: addresses on a domain of the network's own, such as support@example.org, whose mail its readers read and answer together. Use it to open an address and say who reads it, to see what mail came to one, when and how an answer went out, and to connect a domain. The mails themselves are sealed: only the devices of an address's readers open them, so an agent sees who reads an address and that a mail came or an answer went, never what one says. Asked to help with a mail, have a reader copy what matters into the conversation. A carrier, a mail server outside, seals each mail as it arrives and hands it over at this program's halo door, and takes each letter there to send it. Each address has a conversation at mailbox/<n>, sealed to its readers, through which its key reaches their devices. Its guide has the steps: ## Connect a domain, and ## A client of a mailbox to read and answer without the app."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Say which carrier brings a domain's mail in and takes its letters out: the egress service that reaches it (register its address there first), and the two public keys it printed when it was set up, signs (Ed25519) and opens (X-Wing). A domain connected already takes the new one in place: a letter still waiting was sealed to the old keys, so it comes back as not sent and its writer sends it again. A member of the network's owners group.", example = examples::connect)]
    Connect { carrier: Carrier },
    #[tool_op(ends = at_once, description = "Open an address on a connected domain and name the people who read it and answer from it. Each is a person: a sealed mailbox has no agent among its readers. Mail comes in once a device of one of them has made its key: the app does it as they open Email, and the command ducktape-sealed mail keys at a terminal. Returns the mailbox's number. A member of the network's owners group.", returns = u64, example = examples::open)]
    Open {
        address: String,
        readers: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Say who reads a mailbox from now on, the whole list. Whoever joins reads everything that came before too. Whoever leaves opens nothing that comes after, so mail waits at its sender's server until a device of a reader who stays has made the next key, the same way as the first. A member of the network's owners group.", example = examples::set_readers)]
    SetReaders {
        mailbox: MailboxId,
        readers: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "What a reader's device sends by itself: the key the mailbox's mail is sealed to, naming the message (its seq) of the mailbox's conversation that holds the secret half and every earlier one, posted by the same reader at the group's current epoch. The key that stands may be named again with a newer message, which is how a device that joined reads it, until somebody or some device that held it left: then only another key is taken. The first for an epoch stands. A reader of the mailbox.", example = examples::set_key)]
    SetKey {
        mailbox: MailboxId,
        public: Vec<u8>,
        post: u64,
    },
    #[tool_op(ends = at_once, description = "What a carrier says, under its signature: a mail that came, a letter it takes to send, or what became of one. A mail already kept, a deleted one too, writes nothing. Refused while the mailbox's key is not the one the mail is sealed to, which the carrier passes on to the sending server as a temporary error. Any account, or a node an account claimed, delivers it: the signature is what counts.", example = examples::said)]
    Said { signed: Signed },
    #[tool_op(ends = at_once, description = "Send a letter from a mailbox, in a thread of it or as a new one (thread null), sealed on the writer's device to the mailbox's key and to the carrier's. The same letter (its sealed id) sent twice is one. Returns its number: Mail answers how far it got. A reader of the mailbox.", returns = u64, example = examples::send)]
    Send {
        mailbox: MailboxId,
        thread: Option<ThreadId>,
        sealed: Sealed,
        to_carrier: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "Send a letter on its way once more, one that has not gone out as far as is known, its content key wrapped to the keys the domain's carrier holds now. One whose carrier took it and never said what became of it may reach its reader twice. A reader of the mailbox.", example = examples::send_again)]
    SendAgain { mail: MailId, to_carrier: Vec<u8> },
    #[tool_op(ends = at_once, description = "Put a thread in the archive, for every reader of its mailbox, or bring it back. The next mail in it brings it back too. A reader of the mailbox.", example = examples::archive)]
    Archive { thread: ThreadId, archived: bool },
    #[tool_op(ends = at_once, description = "Delete a thread and every mail in it, for every reader of its mailbox and for good. A reader of the mailbox.", example = examples::delete)]
    Delete { thread: ThreadId },
    #[tool_op(ends = at_once, description = "Say how far you have seen a thread: up to mail. A reader of the mailbox, for itself.", example = examples::seen)]
    Seen { thread: ThreadId, mail: MailId },
    #[tool_op(ends = at_once, description = "The program's own run, a block after a letter is sent: it tells the carrier through egress that the letter waits, and notes a carrier it could not reach. Only this program sends it.", example = examples::wake)]
    Wake { mail: MailId, attempt: u32 },
    #[tool_op(ends = at_once, description = "Open the halo lane this program's door answers on, unless halo lists it already. The program opens it as it starts, and a node that places it sends this as it loads where halo lists none. Any account, or a node an account claimed.", example = examples::open_lanes)]
    OpenLanes,
    #[tool_op(ends = at_once, description = "The next page of what an op left to later runs: the mails of a long thread somebody deleted, and the notices that stood on an address as somebody left it. The program books each run itself, in the network's line of work nobody waits for. Any account, or a node an account claimed.", example = examples::carry_on)]
    CarryOn,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Carriers(PageResponse<Open<Carrier>>))]
    #[tool_query(description = "The connected domains and their carriers, by domain, a page at a time.", example = examples::carriers)]
    Carriers { page: PageRequest },
    #[ask(Reply::Mailboxes(PageResponse<Open<Mailbox>>))]
    #[tool_query(description = "The mailboxes an account reads, or with reader null every mailbox, by number, a page at a time.", example = examples::mailboxes)]
    Mailboxes {
        reader: Option<AccountNumber>,
        page: PageRequest,
    },
    #[ask(Reply::Mailbox(Option<Open<Mailbox>>))]
    #[tool_query(description = "One mailbox by number: its address, its readers, its key and whether it takes mail now; null for none.", example = examples::mailbox)]
    Mailbox { mailbox: MailboxId },
    #[ask(Reply::Mailbox(Option<Open<Mailbox>>))]
    #[tool_query(description = "The mailbox of an address, in any case; null for none.", example = examples::at_address)]
    AtAddress { address: String },
    #[ask(Reply::Threads(PageResponse<Open<Thread>>))]
    #[tool_query(description = "A mailbox's threads, the one with the newest mail first, a page at a time: those in the inbox, or those archived. Each carries its newest mail, sealed, and how far reader has seen it.", example = examples::threads)]
    Threads {
        mailbox: MailboxId,
        archived: bool,
        reader: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Thread(Option<Open<Thread>>))]
    #[tool_query(description = "One thread by number, as Threads lists it for reader; null for none, or a deleted one.", example = examples::thread)]
    Thread {
        thread: ThreadId,
        reader: AccountNumber,
    },
    #[ask(Reply::Mails(PageResponse<Open<Mail>>))]
    #[tool_query(description = "The mails of a thread, oldest first, a page at a time: when each came or was sent and by whom, how far a letter got, and its sealed envelope. blob.get reads the parts of its body, which only a reader's device opens.", example = examples::mails)]
    Mails { thread: ThreadId, page: PageRequest },
    #[ask(Reply::Mail(Option<Open<Mail>>))]
    #[tool_query(description = "One mail by number; null for none, or a deleted one.", example = examples::mail)]
    Mail { mail: MailId },
    #[ask(Reply::Wanted(bool))]
    #[tool_query(description = "For the door, before it puts a body or an op on the network: whether Said with this statement would write something, false for a mail kept already. Refused with the reason Said would give: a statement its carrier did not sign, a mailbox that takes no mail now, a letter that waits for no carrier at that attempt.", example = examples::wanted)]
    Wanted { signed: Signed },
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: a mailbox's conversation is kept to its readers.", example = examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post in a mailbox's conversation, which its readers alone may.", example = examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Members(Vec<AccountNumber>))]
    #[tool_query(description = "For conversations: which of accounts read a mailbox.", example = examples::members)]
    Members {
        kind: String,
        id: String,
        accounts: Vec<AccountNumber>,
    },
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: what a mailbox's conversation is called, its address, and its link path.", example = examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Words(Option<notifications_contract::Words>))]
    #[tool_query(description = "For the notifications role: a new mail's notice, which names the address alone, since nobody but its readers' devices can say more.", example = examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Carriers(PageResponse<Open<Carrier>>),
    Mailboxes(PageResponse<Open<Mailbox>>),
    Mailbox(Option<Open<Mailbox>>),
    Threads(PageResponse<Open<Thread>>),
    Thread(Option<Open<Thread>>),
    Mails(PageResponse<Open<Mail>>),
    Mail(Option<Open<Mail>>),
    Wanted(bool),
    Discussable(Option<conversations_contract::Access>),
    MayPost(bool),
    Members(Vec<AccountNumber>),
    Label(Option<conversations_contract::Label>),
    Words(Option<notifications_contract::Words>),
}

#[test]
fn op_query_and_reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Connect",
            "Open",
            "SetReaders",
            "SetKey",
            "Said",
            "Send",
            "SendAgain",
            "Archive",
            "Delete",
            "Seen",
            "Wake",
            "OpenLanes",
            "CarryOn",
        ]
    );
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Carriers",
            "Mailboxes",
            "Mailbox",
            "AtAddress",
            "Threads",
            "Thread",
            "Mails",
            "Mail",
            "Wanted",
            "Discussable",
            "MayPost",
            "Members",
            "Label",
            "Words",
        ]
    );
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Carriers",
            "Mailboxes",
            "Mailbox",
            "Threads",
            "Thread",
            "Mails",
            "Mail",
            "Wanted",
            "Discussable",
            "MayPost",
            "Members",
            "Label",
            "Words",
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
