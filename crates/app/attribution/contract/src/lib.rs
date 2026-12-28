//! The notifications role's interface: how a program reports whom one of its objects concerns and
//! how strongly, how a reader follows one account's notices, their words, and how far it has received
//! and read them, and the rows node code follows. Whatever program a network seats at the role speaks it.
mod examples;
mod panels;
mod words;

pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use panels::{
    Panel, PanelAbout, PanelClear, PanelMark, PanelRoom, PanelRow, PanelsAsk, PanelsFor, Unanswered,
};
use program::Error;
pub use program::{Cause, Env, ProgramId};
pub use store::drawn::{
    DEEPEST, MOST, PanelAt, PanelColor, PanelDrawn, PanelFrame, PanelGraph, PanelGroup, PanelInk,
    PanelPiece, PanelPress, PanelStyle, PanelTime, PanelTone, PanelTongue, PanelWay,
};
pub use store::{PageRequest, PageResponse};
pub use words::{
    NoticeDrawn as Drawn, NoticeFiled as Filed, NoticePicture as Picture, NoticeSaid as Said,
    NoticeSealed as Sealed, NoticeWords as Words, Reported, Told, ToldPage, Worded, WordsAsk,
    for_the_seat,
};

pub const ROLE: &str = "notifications";
/// The role whose program carries each notice to its recipient's devices.
pub const CARRIER: &str = "push";

pub fn seated(env: impl std::ops::Deref<Target = Env>) -> Option<ProgramId> {
    env.role(ROLE).ok().cloned()
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Object {
    kind: String,
    id: String,
}

impl Object {
    pub fn new(kind: impl Into<String>, id: impl Into<String>) -> Result<Object, Error> {
        let object = Object {
            kind: kind.into(),
            id: id.into(),
        };
        object.well_named()?;
        Ok(object)
    }

    pub fn well_named(&self) -> Result<(), Error> {
        let named = |text: &str| !text.is_empty() && !text.contains('/');
        match named(&self.kind) && named(&self.id) {
            true => Ok(()),
            false => Err(program::invalid(format!(
                "an object has a kind and an id, each named and with no '/': kind {:?}, id {:?}",
                self.kind, self.id
            ))),
        }
    }

    pub fn kind(&self) -> &str {
        &self.kind
    }

    pub fn id(&self) -> &str {
        &self.id
    }
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Source {
    pub program: ProgramId,
    pub object: Object,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Actor {
    Account(AccountNumber),
    Key(Vec<u8>),
    Program(ProgramId),
    System,
}

#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub enum Reason {
    Mention,
    Authorship,
    Ownership,
    Assignment,
    Credit,
    Result,
    Report,
    Defined(String),
}

impl store::KeyCodec for Reason {
    fn encode_key(&self, out: &mut Vec<u8>) {
        abi::encode(self).encode_key(out);
    }

    fn decode_key(bytes: &mut &[u8]) -> Option<Self> {
        abi::decode(&Vec::<u8>::decode_key(bytes)?).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Transfer {
    pub reason: Reason,
    pub from: AccountNumber,
    pub to: AccountNumber,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    Added,
    Withdrawn,
    TransferredIn { from: AccountNumber },
    TransferredOut { to: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Change {
    pub seq: u64,
    pub source: Source,
    pub revision: u64,
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub kind: Kind,
    pub detail: Vec<u8>,
    pub actor: Actor,
    pub cause: Cause,
    pub height: u64,
}

impl Change {
    pub fn payload(deliver: &[u8], change: &Change) -> Vec<u8> {
        let mut payload = deliver.to_vec();
        payload.extend(abi::encode(change));
        payload
    }
}

impl PartialOrd for Change {
    fn partial_cmp(&self, other: &Change) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Change {
    fn cmp(&self, other: &Change) -> std::cmp::Ordering {
        abi::encode(self).cmp(&abi::encode(other))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relation {
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub detail: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relations {
    pub source: Source,
    pub revision: u64,
    pub relations: Vec<Relation>,
}

/// How strongly a relation is told to the account it concerns.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Strength {
    /// Someone is waiting for the recipient now: a reader rings, and stops when the withdrawal comes.
    Ring,
    /// A reader may raise a banner or send a push.
    Alert,
    /// A notice only for a reader following as it happens; one catching up later passes it over.
    Present,
    /// Kept among the account's notices in this record and told nowhere: no notification row,
    /// banner or push.
    Quiet,
}

impl Strength {
    pub fn of_act_by(actor: &Actor, addressed: bool) -> Strength {
        match (actor, addressed) {
            (Actor::Account(_) | Actor::Key(_), true) => Strength::Alert,
            _ => Strength::Quiet,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Noted {
    pub recipient: AccountNumber,
    pub reason: Reason,
    pub detail: Vec<u8>,
    pub strength: Option<Strength>,
}

impl Relation {
    pub fn noted(self, strength: Option<Strength>) -> Noted {
        Noted {
            recipient: self.recipient,
            reason: self.reason,
            detail: self.detail,
            strength,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Report {
    pub object: Object,
    pub revision: u64,
    pub actor: Actor,
    pub relations: Vec<Noted>,
    pub transfers: Vec<Transfer>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Notice {
    pub change: Change,
    pub strength: Strength,
}

/// One reason an account asks to be alerted of a program's notices for, beside what it alerts of by itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AlertOf {
    pub program: ProgramId,
    pub reason: Reason,
}

/// How far an account has read one place, under a name and in bytes only its own devices make out.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct SealedRead {
    pub place: [u8; 32],
    pub sealed: Vec<u8>,
}

/// A [`SealedRead`] the account keeps, and the number it was kept as.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptRead {
    pub at: u64,
    pub read: SealedRead,
}

pub mod tables {
    use store::{Item, Map, Shrunk};

    use crate::{AccountNumber, Change, Strength};

    pub const SEQ: Item<u64> = Item::new("seq");
    pub const CHANGES: Map<u64, Shrunk<Change>> = Map::new("change/");
    pub const NOTICES: Map<(AccountNumber, u64), Strength> = Map::new("notice/");
    pub const RECEIVED: Map<AccountNumber, u64> = Map::new("received/");
    pub const RECEIVED_ON: Map<AccountNumber, Vec<u8>> = Map::new("received-on/");
    /// By the change that took a notice back, the change that added it.
    pub const ENDS: Map<u64, u64> = Map::new("ends/");
}

#[test]
fn a_watcher_of_the_record_reads_these_keys() {
    assert_eq!(tables::SEQ.key(), b"seq".to_vec());
    assert!(tables::CHANGES.key(&1u64).starts_with(b"change/"));
    assert!(tables::NOTICES.key(&(1u64, 1u64)).starts_with(b"notice/"));
    assert!(tables::RECEIVED.key(&1u64).starts_with(b"received/"));
    assert!(tables::RECEIVED_ON.key(&1u64).starts_with(b"received-on/"));
}

pub const PROGRAM: &str = "ducktape-industries/attribution";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Notifications: what rings a person's phone, what a press on a notice opens, and what each account was told. Use it to reach somebody who is away, when someone wants their phone to ring for more or for less, and to catch up on what you were told yourself (ToldSince). No op here sends a notice: one comes of an act that concerns somebody, a message that mentions them, a request to sign, a call, so do that act; this program's guide says which acts ring and how to bring a person to a screen: ## Reach a person who is away. What an account was told is read by that account alone. A program tells people of its own objects with ReportWorded (## Tell people what your program does). Getting notices to phones at all is push's."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a program whose agents wait for their relations: hand me each change about an account whose script calls me, as deliver followed by the change. Again replaces deliver.", example = crate::examples::register)]
    Register { deliver: Vec<u8> } = 2,
    #[tool_op(ends = at_once, description = "From a program, about one of its objects (a kind and an id, neither with a /): whom it concerns now, in place of whom the last report named, at a revision later than that one's. Each account stands once per reason, each with how it is told: ring (someone waits for them now, until it is withdrawn), alert (a banner, and a push to a phone), present (only an app that is open), quiet (kept, told nowhere), or null for a relation nobody is told of. Leaving somebody out withdraws what they were told, and takes it off their screens. What an account did itself, and what somebody it blocks did, is no notice to it. Strength::of_act_by picks alert or quiet as every program here does: alert where a person's or an agent's act addresses them, quiet else. Refused as stale at a revision not later than the last, and from anyone but a program.", example = crate::examples::report)]
    Report(Report) = 5,
    #[tool_op(ends = at_once, description = "From a program: several reports of its objects in one op, in order; one refused refuses them all.", example = crate::examples::report_batch)]
    ReportBatch { reports: Vec<Report> },
    #[tool_op(ends = at_once, description = "From an account's own device, as the account: it showed the notices through this change number. The number only moves forward, and one past the newest change is refused. It says that a device is up, never that the person saw them.", example = crate::examples::received_through)]
    Received { through: u64 } = 8,
    #[tool_op(ends = at_once, description = "From a program: Report, and where to ask it for the notice's words. ask is the tag of its query that takes one Change and of its reply that answers the words or none: title, body, the duck:// path a press opens, what it is filed under, and for a ring the path that leaves it. They are asked each time the notice is read, so they change with the program's code. A plain Report reads as the program's name and the reason, and a press on it opens the program alone.", example = crate::examples::report_worded)]
    ReportWorded { report: Report, ask: WordsAsk },
    #[tool_op(ends = at_once, description = "From an account's own device, as the account: how far it has read some places, sealed for the account's other devices, which follow with Reads. Each row is a 32-byte name only they can make out and bytes only they open. after is the newest read number the device had taken in: refused as stale, changing nothing, where a row under one of the names is newer, so take that in first.", example = crate::examples::read)]
    Read { after: u64, reads: Vec<SealedRead> },
    #[tool_op(ends = at_once, description = "From a program whose notices tell what somebody said: ReportWorded, whose words come with what the notice is made of, so a phone draws it with a face and a picture and lets the person answer in place: who said it, the room unless it was said to them alone, the text, its picture, and the op a typed answer is sent as.", example = crate::examples::report_drawn)]
    ReportDrawn { report: Report, ask: WordsAsk },
    #[tool_op(ends = at_once, description = "From a program with something to show at a glance, on a phone's home screen for one: ask is the tag of its query that takes PanelsFor (the account, and how many rows a panel) and of its reply that answers the panels. They are asked each time they are read. A panel is rows each device draws its own way, or a look of its own for each size (drawn). Send it with your ordinary work: the same ask again changes nothing.", example = crate::examples::register_panels)]
    RegisterPanels { ask: PanelsAsk },
    #[tool_op(
        ends = at_once,
        description = "Attribution's own after an upgrade: the next page of what older rows need. Anyone may send it; nobody has to."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "From an account, for itself: from now on ring my phone and raise a banner for these reasons of one program too, beside what it alerts me of by itself. The list replaces the one kept for that program, and an empty one takes it back. Of ducktape-industries/conversations: defined thread is an answer in a discussion I am in, defined listen a message in a room I listen to, defined here an @here; all three together are every message of the rooms I listen to. A reason is kept as written, for only its program knows which it has. What a room's own setting turned off stays silent (conversations' SetNotices), and one act still wakes me once. Nobody sets it for another: ask a person to sign it, through approvals.", example = crate::examples::alert_me_of)]
    AlertMeOf {
        program: ProgramId,
        reasons: Vec<Reason>,
    },
    #[tool_op(ends = at_once, description = "From a program in which something waits on somebody's own answer (a question, a request to sign, an invitation): ask is the tag of its query that takes PanelsFor and of its reply that answers what waits on that account now, the newest first: who asks, the title, the question whole, since when, the link that opens it, and the op one press answers it with where one press can. Only what must be answered before something goes on; what is new to somebody is a notice (Report). Send it with your ordinary work: the same ask again changes nothing.", example = crate::examples::register_asks)]
    RegisterAsks { ask: PanelsAsk },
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
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Relations(Option<Relations>))]
    #[tool_query(description = "Whom one object concerns now, each with its reason. Whole to the program whose object it is and to the chain; anyone else is answered their own relations alone, and null where there is none.", example = crate::examples::relations)]
    Relations { source: Source },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[tool_query(description = "Every change, oldest first, a page at a time, of which each reader is shown those about themselves, and a program those about its own objects too. A page may hold few or none and still have next.", example = crate::examples::changes)]
    Changes { page: PageRequest },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[tool_query(description = "Every change to whom one object concerned, oldest first, a page at a time: all to the program whose object it is, and to anyone else those about themselves.", example = crate::examples::changes_of)]
    ChangesOf { source: Source, page: PageRequest } = 3,
    #[ask(Reply::Registered(Vec<ProgramId>))]
    #[tool_query(description = "The programs handed the changes about accounts their scripts run (Register).", example = crate::examples::registered)]
    Registered,
    #[ask(Reply::Change(Option<Change>))]
    #[tool_query(description = "One change by its number, or null. Only to whom it is about, the program whose object it is about, and the chain.", example = crate::examples::change)]
    Change { seq: u64 },
    #[ask(Reply::Notices(PageResponse<Notice>))]
    #[tool_query(description = "One account's notices after change `after`, oldest first, the quiet ones and those taken back among them, bare: ToldSince answers them finished, in words. Only to the account itself (by a key that acts or reads as it, or its own program) and to the chain; the other queries about what one account was told say \"to the account alone\" for this.", example = crate::examples::notices)]
    Notices {
        recipient: AccountNumber,
        after: u64,
        page: PageRequest,
    } = 8,
    #[ask(Reply::Notices(PageResponse<Notice>))]
    #[tool_query(description = "What still stands of one account's notices, newest first, bare, the quiet ones too. To the account alone.", example = crate::examples::live_notices)]
    LiveNotices {
        recipient: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Notice(Option<Notice>))]
    #[tool_query(description = "One notice by its number, bare; null where that change is none. To the account alone, the program whose object it is about, and the program at the push role.", example = crate::examples::notice)]
    Notice { seq: u64 },
    #[ask(Reply::Head(u64))]
    #[tool_query(description = "The number of the newest change, 0 for none. Read it before LiveNotices when you begin to follow an account, and go on after it.", example = crate::examples::head)]
    Head,
    #[ask(Reply::Received(Option<u64>))]
    #[tool_query(description = "Through which change one of an account's devices last showed its notices, or null. To the account alone.", example = crate::examples::received)]
    Received { account: AccountNumber },
    #[ask(Reply::Standing(Vec<u64>))]
    #[tool_query(description = "Which of these notice numbers still stand, so what was taken back while a device was away never shows. To the account alone.", example = crate::examples::standing)]
    Standing {
        recipient: AccountNumber,
        seqs: Vec<u64>,
    },
    #[ask(Reply::Worded(Option<Box<Worded>>))]
    #[tool_query(description = "Kept for readers from before Told, which answers the same and more.", example = crate::examples::worded)]
    Worded { seq: u64 },
    #[ask(Reply::Reads(PageResponse<KeptRead>))]
    #[tool_query(description = "How far an account has read, a row a place, sealed for its own devices, those kept after number `after`; 0 for all. To the account alone.", example = crate::examples::reads)]
    Reads {
        account: AccountNumber,
        after: u64,
        page: PageRequest,
    },
    #[ask(Reply::Told(Option<Open<Told>>))]
    #[tool_query(description = "One notice finished, by its number: whether it still stands, for one that took a notice back the number it ends, its title and body, the duck:// path a press opens, what it is made of where somebody said it, and when it happened (at, in Unix milliseconds; null for one from before that was kept). words is null where its program has nothing left to say of it: show nothing. To the account alone, the program whose object it is about, and the program at the push role.", example = crate::examples::told)]
    Told { seq: u64 },
    #[ask(Reply::Panels(Vec<(ProgramId, Open<Panel>)>))]
    #[tool_query(description = "What stands for one account at a glance, as each program that registered panels answers now: titles, counts, rows with what they open and what one press sends. A program that does not answer is left out. To the account alone.", example = crate::examples::panels)]
    Panels { of: PanelsFor },
    #[ask(Reply::Alerts(PageResponse<AlertOf>))]
    #[tool_query(description = "What one account asked to be woken for beyond what programs wake it for by themselves (AlertMeOf), a page at a time; empty where it chose nothing. To the account alone.", example = crate::examples::alerts)]
    Alerts {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Asks(Vec<(ProgramId, Open<PanelRow>)>))]
    #[tool_query(description = "What waits on one account's own answer now, in every program that keeps such a list, newest first and at most rows of each: who asks, the question whole, since when, the link that opens it, and press, the op that answers it in one press; null where it has to be opened and read first. To the account alone.", example = crate::examples::asks)]
    Asks { of: PanelsFor },
    #[ask(Reply::ToldSince(ToldPage))]
    #[tool_query(description = "What one account was told after change `after`, oldest first and finished as Told answers it, at most limit a page (null: 20): what am I to know since I last looked. One taken back since has no words, and quiet ones are left out. Go on with through as after while more is true. To the account alone.", example = crate::examples::told_since)]
    ToldSince {
        recipient: AccountNumber,
        after: u64,
        limit: Option<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Relations(Option<Relations>),
    Changes(PageResponse<Change>),
    Registered(Vec<ProgramId>),
    Change(Option<Change>),
    Notices(PageResponse<Notice>),
    Notice(Option<Notice>),
    Head(u64),
    Received(Option<u64>),
    Standing(Vec<u64>),
    Worded(Option<Box<Worded>>),
    Reads(PageResponse<KeptRead>),
    Told(Option<Open<Told>>),
    Panels(Vec<(ProgramId, Open<Panel>)>),
    Alerts(PageResponse<AlertOf>),
    Asks(Vec<(ProgramId, Open<PanelRow>)>),
    ToldSince(ToldPage),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "-",
            "-",
            "Register",
            "-",
            "-",
            "Report",
            "ReportBatch",
            "-",
            "Received",
            "ReportWorded",
            "Read",
            "ReportDrawn",
            "RegisterPanels",
            "CarryOn",
            "AlertMeOf",
            "RegisterAsks",
        ]
    );
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const ROLE: Option<&'static str> = Some(ROLE);
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
