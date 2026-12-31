//! email's contract: the mailboxes and mails it keeps, the ops and queries on them, and in
//! `carrier.rs` what a mail server speaks to carry them in and out.
mod apps;
mod carrier;
mod discussed;
pub mod examples;
mod letter;
mod sealed;
mod state;

pub use ::program::{AccountNumber, BlobId, Principal};
use abi::open::{Later, Open};
pub use apps::*;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use carrier::*;
pub use discussed::{MAILBOX, resource};
pub use letter::{File, Goes, Letter, file_fits, file_weighs, letter_weighs, words_weigh};
pub use sealed::*;
pub use state::{ADDRESSES, Address, address_key};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/email";
pub const LANE: &str = "ducktape-industries/email/mail";
pub const BODY: &str = "mail";
pub const THREAD: &str = "thread";

/// `Unread` counts to here: a mailbox with this many or more answers this.
pub const COUNTED: u64 = 100;
/// How many mailboxes one `Unread` asks about at most.
pub const ASKED: usize = 100;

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

/// The newest key a mailbox had of its own, before its keys were at the role `encryption`: its number, its
/// X-Wing public half, and the message of the mailbox's conversation whose seal holds the secret half and
/// every earlier one. Mail sealed to it opens with it still.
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

/// What mail to a mailbox is encrypted under now: the version of its key that the program at the role
/// `encryption` calls current, whose guide has how anybody does it for the thing `MAILBOX` of `bound_to`.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Under {
    pub bound_to: String,
    pub version: u32,
    pub scheme: String,
    pub public: Vec<u8>,
}

/// One address: who reads it, and whether it takes mail. One that appeared under an ending is `within`
/// that one's mailbox, and its readers and its key are that one's. `under` is what its mail is encrypted
/// under while it takes any, and none while no device of its readers has made it a key at the role
/// `encryption`: until then `key` is, where it had one before.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mailbox {
    pub id: MailboxId,
    pub address: String,
    pub readers: Vec<AccountNumber>,
    pub key: Option<MailboxKey>,
    pub taking: Taking,
    pub opened: Stamp,
    pub within: Later<Option<MailboxId>>,
    pub under: Later<Option<Under>>,
}

impl Mailbox {
    pub fn home(&self) -> MailboxId {
        self.within.0.unwrap_or(self.id)
    }
}

/// An address that appeared under an ending with its first mail: its mailbox, and when its newest
/// mail was kept.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Appeared {
    pub mailbox: MailboxId,
    pub address: String,
    pub opened: Stamp,
    pub newest: Stamp,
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
/// the newest that came in, and the number up to which the asked account has seen its mails. Its
/// mailbox's address and the one that is `within` are what opens it, wherever it is listed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thread {
    pub id: ThreadId,
    pub mailbox: MailboxId,
    pub mails: u32,
    pub archived: bool,
    pub newest: Mail,
    pub newest_in: Option<MailId>,
    pub seen: Option<MailId>,
    pub address: Later<String>,
    pub within: Later<Option<MailboxId>>,
}

impl Thread {
    /// The mailbox by whose key its mails open ([`Mailbox::home`]).
    pub fn home(&self) -> MailboxId {
        self.within.0.unwrap_or(self.mailbox)
    }

    /// Whether its reader has its newest mail still to see: nobody has, once somebody answered it.
    pub fn unread(&self) -> bool {
        self.newest_in == Some(self.newest.id) && self.newest_in > self.seen
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Email inside the network: addresses such as support@example.org that several people read and answer together, in the app's Email or at a terminal. Use it to open an address, say who reads it, hand it to somebody or close it, to connect a domain, and to find out why a mail did not come or whether an answer went out. Every mail is sealed to its readers' devices, so an agent can't open or send one: a reader shows it to you with Show to agent, in their encrypted conversation with you, and you draft the answer there (## Help with a mail). Only people read an address, never an agent, and it takes the network's owners to open one. An app that runs here can mail people outside by itself, to confirm a booking or remind of it the day before, in words that a person approved: ## Have an app send mail."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Say which carrier brings a domain's mail in and takes its letters out: `service` is the egress service that reaches it, registered first, `signs` and `opens` the two public keys the carrier shows once it is up. From a member of the network's owners group. Again changes the carrier in place, and letters still waiting come back as not sent, for their writer to send again. The guide's ## Connect a domain has the steps before and after.", example = examples::connect)]
    Connect { carrier: Carrier },
    #[tool_op(ends = at_once, description = "Open an address on a connected domain and name who reads it and answers from it: people alone, since an address no agent can read is the point. From a member of the network's owners group. Answers its number. It takes mail once a device of one of its readers has made its key, which their app does by itself, and `ducktape-sealed mail keys` at a terminal. An address that is an ending, such as +orders@example.org, takes mail to every address that ends in it, and each of those gets an inbox of its own with its first mail: open one instead of many (## Take mail to many addresses at once). Refused where the domain has no carrier (Connect) or the address is open already (AtAddress).", returns = u64, example = examples::open)]
    Open {
        address: String,
        readers: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Say who reads an address from now on, the whole list, so name those who stay too. Whoever joins reads all that came before. Whoever leaves opens nothing new, and mail waits outside until a device of one who stays has made the next key, which their app does by itself. An address that appeared under an ending goes by the readers of that one, so name its `within`. From whoever decides about the address: a member of the network's owners group, until one of them handed it on (## Say who decides about an address).", example = examples::set_readers)]
    SetReaders {
        mailbox: MailboxId,
        readers: Vec<AccountNumber>,
    },
    #[tool_op(ends = at_once, description = "Taken from nobody any more, and refused with why: an address's key is one of the program at the role `encryption`, whose guide says how a reader's device makes it. An app from before that has to be updated.", example = examples::set_key)]
    SetKey {
        mailbox: MailboxId,
        public: Vec<u8>,
        post: u64,
    },
    #[tool_op(ends = at_once, description = "From a carrier, delivered by any account: a mail that came, a letter it takes, or what became of one, under the carrier's signature. One kept already writes nothing. Refused while the mailbox takes no mail, and the mail then waits at its sender.", example = examples::said)]
    Said { signed: Signed },
    #[tool_op(ends = at_once, description = "From a reader's app: send a letter, in a thread or as a new one with thread null, sealed on the device it was written on. Answers its number; Mail says how far it got. No agent can send one: give a reader the words and the link of the thread.", returns = u64, example = examples::send)]
    Send {
        mailbox: MailboxId,
        thread: Option<ThreadId>,
        sealed: Sealed,
        to_carrier: Vec<u8>,
    },
    #[tool_op(ends = at_once, description = "From a reader's app: send a letter that has not gone out once more. One whose standing is `unknown` may reach its reader twice.", example = examples::send_again)]
    SendAgain { mail: MailId, to_carrier: Vec<u8> },
    #[tool_op(ends = at_once, description = "From a reader: put a thread away for every reader of the address, or bring it back. The next mail in it brings it back too.", example = examples::archive)]
    Archive { thread: ThreadId, archived: bool },
    #[tool_op(ends = at_once, description = "From a reader: delete a thread and all its mail, for every reader and for good.", example = examples::delete)]
    Delete { thread: ThreadId },
    #[tool_op(ends = at_once, description = "From a reader, for itself: it saw a thread up to this mail.", example = examples::seen)]
    Seen { thread: ThreadId, mail: MailId },
    #[tool_op(ends = at_once, description = "From this program's own booked run alone: tell the carrier that a letter waits.", example = examples::wake)]
    Wake { mail: MailId, attempt: u32 },
    #[tool_op(ends = at_once, description = "From the program itself as it starts: open the door carriers come to, where halo doesn't list it yet. Anyone may send it.", example = examples::open_lanes)]
    OpenLanes,
    #[tool_op(ends = at_once, description = "From the program's own runs: clear the next page of what a deleted thread, a closed address or a reader who left leaves behind. Anyone may send it; nobody has to.", example = examples::carry_on)]
    CarryOn,
    #[tool_op(ends = at_once, description = "Close an address for good. Its mail and letters are deleted for every reader, and whoever writes to it from then on is told that there is no such address. Nothing brings a mail back, so say that to whoever asks for it before you send this. The address itself can be opened again, empty and with a key of its own. One that appeared under an ending closes alone and appears again with the next mail to it; closing the ending closes all of them. From whoever decides about the address, as with SetReaders.", example = examples::close)]
    Close { mailbox: MailboxId },
    #[tool_op(ends = at_once, description = "Let an app mail people outside from an address by itself, in these words and no others, and up to a_day letters a day in all its words together. Only a person signs it, themselves, and one who decides about the address (as with SetReaders): agreeing ahead to whatever somebody asks doesn't reach it. So an agent asks them for it with approvals' AskFrom, where they read the letter as it arrives, and an app asks by itself through the trait `email`. program is the app's id. In subject and text `{name}` stands for the blank of that name, which the app fills in each letter with a line of at most `most` letters, never a link; `example` stands there for whoever approves. Under a name that has words already these take their place, and until then those go on. StopApp takes it back. ## Have an app send mail has the whole way.", example = examples::allow_app)]
    AllowApp {
        address: String,
        program: String,
        words: Wording,
        a_day: u32,
    },
    #[tool_op(ends = at_once, description = "Take back what AllowApp let an app send from an address: the words of one name, or with words null all of them. What it asked for and has not gone out doesn't go. To send again it has to ask a person again. From whoever decides about the address, as with SetReaders.", example = examples::stop_app)]
    StopApp {
        address: String,
        program: String,
        words: Option<String>,
    },
    #[tool_op(ends = at_once, description = "Say how many letters all apps of the network send in a day together, whatever each may alone; 100 while nobody said. 0 lets none go. A mail service takes only so many a day, and the people here write by the same one, so leave them room (## How much an app sends). From a member of the network's owners group.", example = examples::limit_apps)]
    LimitApps { a_day: u32 },
    #[tool_op(ends = at_once, description = "From this program's own booked run alone: tell the carrier of a letter that an app asked for.", example = examples::wake_asked)]
    WakeAsked { mailbox: MailboxId, id: [u8; ID] },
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
    #[tool_query(description = "The domains connected here and what carries the mail of each, a page at a time. Empty where none is: ## Connect a domain.", example = examples::carriers)]
    Carriers { page: PageRequest },
    #[ask(Reply::Mailboxes(PageResponse<Open<Mailbox>>))]
    #[tool_query(description = "The addresses here, by number, a page at a time: those one account reads, or every one with reader null. Each with its readers and whether it takes mail now. Those that appeared under an ending are Names'.", example = examples::mailboxes)]
    Mailboxes {
        reader: Option<AccountNumber>,
        page: PageRequest,
    },
    #[ask(Reply::Mailbox(Option<Open<Mailbox>>))]
    #[tool_query(description = "One address by number: who reads it, and `taking`: `mail` where it takes mail, `not_yet` before a device of any reader made its key, `new_key_owed` after somebody left and until a device of a reader who stays makes the next. `within` names the mailbox of the ending it appeared under, whose readers and key it has. Null for none.", example = examples::mailbox)]
    Mailbox { mailbox: MailboxId },
    #[ask(Reply::Mailbox(Option<Open<Mailbox>>))]
    #[tool_query(description = "The mailbox of an address, in any case; null where it has none. One that has the ending of an opened address gets its own with its first mail: Takes answers whether it would.", example = examples::at_address)]
    AtAddress { address: String },
    #[ask(Reply::Threads(PageResponse<Open<Thread>>))]
    #[tool_query(description = "The threads of an address, newest mail first, a page at a time, in the inbox or in the archive: when, how many, and how far reader has seen each. An ending such as +orders@example.org has those of every address that appeared under it. What they say is sealed, subject and all.", example = examples::threads)]
    Threads {
        mailbox: MailboxId,
        archived: bool,
        reader: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Thread(Option<Open<Thread>>))]
    #[tool_query(description = "One thread by number, as Threads shows it to reader; null for none, or a deleted one.", example = examples::thread)]
    Thread {
        thread: ThreadId,
        reader: AccountNumber,
    },
    #[ask(Reply::Mails(PageResponse<Open<Mail>>))]
    #[tool_query(description = "The mails of a thread, oldest first, a page at a time: when each came or who wrote it, and how far a letter got. What they say stays sealed for the readers' devices.", example = examples::mails)]
    Mails { thread: ThreadId, page: PageRequest },
    #[ask(Reply::Mail(Option<Open<Mail>>))]
    #[tool_query(description = "One mail by number, and for a letter how far it got (the guide's ## When mail does not come, or a letter does not go); null for none, or a deleted one.", example = examples::mail)]
    Mail { mail: MailId },
    #[ask(Reply::Wanted(bool))]
    #[tool_query(description = "For the door: whether this statement of a carrier would write anything, or the reason Said would refuse it.", example = examples::wanted)]
    Wanted { signed: Signed },
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: whether an address has a conversation, which is its readers' alone.", example = examples::discussable)]
    Discussable { kind: String, id: String },
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether an account may post in an address's conversation.", example = examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: Principal,
    },
    #[ask(Reply::Members(Vec<AccountNumber>))]
    #[tool_query(description = "For conversations: which of these accounts read an address.", example = examples::members)]
    Members {
        kind: String,
        id: String,
        accounts: Vec<AccountNumber>,
    },
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: an address's conversation goes by the address.", example = examples::label)]
    Label { kind: String, id: String },
    #[ask(Reply::Words(Option<notifier_trait::Words>))]
    #[tool_query(description = "For the notifications role alone: a new mail's notice, which can name only the address.", example = examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::Names(PageResponse<Open<Appeared>>))]
    #[tool_query(description = "The addresses that appeared under an ending such as +orders@example.org, the one with the newest mail first, a page at a time. Each is a mailbox of its own: Threads lists its mail.", example = examples::names)]
    Names {
        mailbox: MailboxId,
        page: PageRequest,
    },
    #[ask(Reply::Mailbox(Option<Open<Mailbox>>))]
    #[tool_query(description = "Which mailbox takes mail to an address: its own, or that of the ending it has, under which it gets one of its own with its first mail. Null where nobody takes any, so whoever writes to it is told that there is no such address.", example = examples::takes)]
    Takes { address: String },
    #[ask(Reply::Drawn(Option<Open<notifier_trait::Drawn>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: a new mail's notice in the words Words gives, and beside them the mail's sealed envelope, which a device of theirs opens. Null where the mail is gone.", example = examples::drawn)]
    Drawn {
        change: Box<notifier_trait::Reported>,
    },
    #[ask(Reply::Threads(PageResponse<Open<Thread>>))]
    #[tool_query(description = "The threads of every address an account reads as one list, newest mail first, a page at a time, in the inboxes or in the archives. Each names its mailbox, and is as Threads shows it.", example = examples::all_threads)]
    AllThreads {
        archived: bool,
        reader: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Unread(Vec<u64>))]
    #[tool_query(description = "How many threads in the inbox of each of these mailboxes a reader has still to see, in the order they are asked. An ending such as +orders@example.org counts those of every address that appeared under it. Counting ends at 100, and one call asks about 100 mailboxes at most.", example = examples::unread)]
    Unread {
        reader: AccountNumber,
        mailboxes: Vec<MailboxId>,
    },
    #[ask(Reply::KeptAs(Option<MailId>))]
    #[tool_query(description = "For a client whose Send nobody answered: the number a letter was kept under, by its mailbox and the `id` it was sealed with, one deleted since too; null where none was kept. The same letter sent again under its id is kept once.", example = examples::kept_as)]
    KeptAs { mailbox: MailboxId, id: [u8; ID] },
    #[ask(Reply::Apps(PageResponse<Open<App>>))]
    #[tool_query(description = "The apps that may mail from an address, a page at a time: how many letters a day each, how many it sent today, and its words with who approved them and when. Empty where none may.", example = examples::apps)]
    Apps {
        mailbox: MailboxId,
        page: PageRequest,
    },
    #[ask(Reply::Together(Open<Together>))]
    #[tool_query(description = "How many letters all apps here may send in a day together, and how many they sent today (UTC).", example = examples::together)]
    Together,
    #[ask(Reply::WrittenFor(Option<Open<WrittenFor>>))]
    #[tool_query(description = "Whether a letter was written for an app, by its number: which app, and the name of its words. Null for one a person wrote, for a mail that came and for none.", example = examples::written_for)]
    WrittenFor { mail: MailId },
    #[ask(Reply::ToWrite(Option<Open<ToWrite>>))]
    #[tool_query(description = "For the door: a letter an app asked for that its carrier has still to write, with the words that stand approved. Null once it is written, or its words changed or were taken back.", example = examples::to_write)]
    ToWrite { mailbox: MailboxId, id: [u8; ID] },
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
    Discussable(Option<resource_trait::before::Access>),
    MayPost(bool),
    Members(Vec<AccountNumber>),
    Label(Option<resource_trait::Label>),
    Words(Option<notifier_trait::Words>),
    Names(PageResponse<Open<Appeared>>),
    Drawn(Option<Open<notifier_trait::Drawn>>),
    Unread(Vec<u64>),
    KeptAs(Option<MailId>),
    Apps(PageResponse<Open<App>>),
    Together(Open<Together>),
    WrittenFor(Option<Open<WrittenFor>>),
    ToWrite(Option<Open<ToWrite>>),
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
            "Close",
            "AllowApp",
            "StopApp",
            "LimitApps",
            "WakeAsked",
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
            "Names",
            "Takes",
            "Drawn",
            "AllThreads",
            "Unread",
            "KeptAs",
            "Apps",
            "Together",
            "WrittenFor",
            "ToWrite",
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
            "Names",
            "Drawn",
            "Unread",
            "KeptAs",
            "Apps",
            "Together",
            "WrittenFor",
            "ToWrite",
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
