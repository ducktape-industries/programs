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
    "Notifications: how anyone on the network learns that something concerns them. An account reads its own notices here, which nobody else is shown, and a program whom its objects relate to; a program reports here so the people it concerns get told. The network's record of whom each program's objects concern, filling the notifications role: a program reports, for one of its objects, every account it relates to (a mention, an author, an owner, an assignee, a credit, a result, a report, or a reason of the program's own) and how strongly each is told (ring, alert, present or quiet). A program that words its notices says where it answers them (ReportWorded), so one notice reads finished, title and body and link, from here (Worded), and its words change with that program alone. Every change to those relations is numbered; one that carries a strength joins its account's notices, which a reader follows from the number it read last (ToldSince, a page of them finished in one ask, or Notices, the bare changes) or starts from the ones standing now (LiveNotices); each account records how far it has received them (Received), a number that only moves forward, and how far it has read each place, sealed for its own devices alone (Read, Reads); and each change is handed to the program a scripted recipient's script calls, once it has registered. Each account chooses for itself what else rings its phone and raises a banner beside what calls it directly (AlertMeOf, Alerts): of conversations, the answers in the threads it is in (thread), or with listen and here beside it every message of the rooms it listens to."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a program: be handed each change about an account whose script calls it, as deliver followed by the borsh of the Change; registering again replaces deliver.", example = crate::examples::register)]
    Register { deliver: Vec<u8> } = 2,
    #[tool_op(ends = at_once, description = "From a program, about one of its objects (a kind and an id, each named and with no /): replace the accounts it relates to, at a revision later than the last one reported, each account once per reason and each with the strength it is told at (ring: someone is waiting for the recipient now, and it rings until withdrawn; alert: a banner or a push; present: only for a reader following as it happens; quiet: listed only), or none for a relation that is no notice. Transfers match a withdrawal and an addition of the same report. Each account added or withdrawn is recorded as a change (a new detail alone records none), and each change is handed to the registered program a recipient's script calls when that recipient is an active program account. An addition that names a strength, made by another than its recipient, joins that account's notices; the withdrawal of one that joined them joins them too, whoever withdraws it. A strength is fixed when its relation is added: a new strength alone records no change.", example = crate::examples::report)]
    Report(Report) = 5,
    #[tool_op(ends = at_once, description = "Report several of the sending program's objects in one op, each as Report does, in order; one refused refuses them all.", example = crate::examples::report_batch)]
    ReportBatch { reports: Vec<Report> },
    #[tool_op(ends = at_once, description = "From an account, as itself: it has received its notices through change number `through` (a device showed them). Moves the account's received number forward; one at or below it changes nothing, and one past the newest change is refused. The key that moved it is kept beside it, so a sender of notices reads that this device is up. It says nothing of whether the person saw them, and a sender skips none for it.", example = crate::examples::received_through)]
    Received { through: u64 } = 8,
    #[tool_op(ends = at_once, description = "Report, from a program that words its own notices: ask names the tag of its query that takes one Change and the tag of its reply that answers the notice's words or none (title, body, the duck:// path it opens without the network, the program and item it is filed under, and for a ring the path that leaves it). Worded asks it when a notice is read, so every notice of this program reads in the words its code gives now.", example = crate::examples::report_worded)]
    ReportWorded { report: Report, ask: WordsAsk },
    #[tool_op(ends = at_once, description = "From an account, as itself: keep how far it has read, one row a name, for its own devices to follow with Reads. A row is a 32-byte name for a place, which its devices change with the key they share, and how far it was read, both sealed by the device for the account's other devices, so what is kept here says that something was read and when, never what. Each row takes the next of the account's read numbers and the place of the row kept under the same name. after is the newest of those numbers the sending device had taken in: the op is refused as stale, changing nothing, where a row under one of its names is newer, so a device that was away takes that one in and never puts an older read over it.", example = crate::examples::read)]
    Read { after: u64, reads: Vec<SealedRead> },
    #[tool_op(ends = at_once, description = "Report, from a program that says what its notices are made of: as ReportWorded, but the reply ask names answers the notice's words together with who said it, the room it was said in unless it was said to the recipient alone, the text alone, its picture (the blobs that hold it) and the op a typed answer is sent as, or none. Told hands these on beside the words, so a phone draws the notice with a face and a picture and lets the person answer it there.", example = crate::examples::report_drawn)]
    ReportDrawn { report: Report, ask: WordsAsk },
    #[tool_op(ends = at_once, description = "From a program that has something to show at a glance: ask names the tag of its query that takes PanelsFor (the account and how many rows of each panel the reader draws) and the tag of its reply that answers a list of panels. Panels asks it each time they are read, so a panel says what stands then. A panel is rows a device draws its own way, and may carry a look of its own for each size (drawn: groups, words, times, faces, pictures, bars, rings, graphs, buttons), so a widget for a phone's home screen is made by a program alone, with no new build of the app. Registering again replaces ask; the same ask changes nothing, so a program may send it along with its ordinary work.", example = crate::examples::register_panels)]
    RegisterPanels { ask: PanelsAsk },
    #[tool_op(
        ends = at_once,
        description = "The next page of what attribution's rows from earlier builds need. An upgrade starts it and attribution books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account."
    )]
    CarryOn,
    #[tool_op(ends = at_once, description = "From an account, as itself: from now on alert it, with a banner and a push, of one program's notices for these reasons too, beside those the program alerts it of by itself. A program tells most reasons quietly: of ducktape-industries/conversations, defined thread is an answer in a thread, or another discussion, the account is in, whoever wrote it; defined listen is a message that reaches it only because it listens to the room; and defined here is an @here, told by itself only to those in the app now. Every message of the rooms it listens to takes all three, since an answer or a call is told as that and not as listened to. A reason is kept as written, for only its program knows which it has. The list replaces the one kept for that program, and an empty one takes it back, so the account is told as the program says again. One act alerts an account once: a reason asked for here stays quiet where the same report already alerts it. What a place's own setting silences stays silent, and notices already made stay as they were. Nobody else sets it: for a person, ask them to sign it through approvals.", example = crate::examples::alert_me_of)]
    AlertMeOf {
        program: ProgramId,
        reasons: Vec<Reason>,
    },
    #[tool_op(ends = at_once, description = "From a program in which something can wait on an account's own answer, such as a question, a request to sign or an invitation: ask names the tag of its query that takes PanelsFor (the account, and at most how many) and the tag of its reply that answers what waits on that account now, a list of panel rows, the newest first: who asks, the question's title and its words whole, since when, the link that opens it, and the op one press answers it with where one press can. Asks asks it each time it is read, so every list of what waits on somebody has this program's too, with no list naming it. Answer what the account must do before something can go on, never what is only new to it: that is a notice (Report). Registering again replaces ask; the same ask changes nothing, so a program may send it along with its ordinary work.", example = crate::examples::register_asks)]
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
    #[tool_query(description = "The accounts a program's object relates to at its latest revision, each with its reason and detail. Answered whole to the program whose object it is and to the chain; anyone else reads the relations to the account they read as alone (Notices says which key or program that is), and null where there is none, as for an object never reported.", example = crate::examples::relations)]
    Relations { source: Source },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[tool_query(description = "A page of every change to relations, oldest first: each with its object, revision, recipient, reason, kind (added, withdrawn, transferred in or out), actor, cause and height. A reader is shown the changes about the account they read as, a program also those about its own objects, the chain every one; the others are left out, so a page may hold few or none and still have next.", example = crate::examples::changes)]
    Changes { page: PageRequest },
    #[ask(Reply::Changes(PageResponse<Change>))]
    #[tool_query(description = "A page of the changes to one program's object, oldest first: every one to that program and to the chain, and to anyone else those about the account they read as, the others left out as in Changes.", example = crate::examples::changes_of)]
    ChangesOf { source: Source, page: PageRequest } = 3,
    #[ask(Reply::Registered(Vec<ProgramId>))]
    #[tool_query(description = "The programs registered to be handed changes.", example = crate::examples::registered)]
    Registered,
    #[ask(Reply::Change(Option<Change>))]
    #[tool_query(description = "One change by its number; null for none. Answered to the account it is about, as Notices is, to the program whose object it is about and to the chain; refused to anyone else.", example = crate::examples::change)]
    Change { seq: u64 },
    #[ask(Reply::Notices(PageResponse<Notice>))]
    #[tool_query(description = "A page of one account's notices after change `after`, oldest first, each the change with the strength it is told at, withdrawals included: where a reader that read them up to `after` goes on. A page's cursor resumes it. Answered to a key identity says acts as the account or reads as it, to the account's own program and to the chain; refused to anyone else.", example = crate::examples::notices)]
    Notices {
        recipient: AccountNumber,
        after: u64,
        page: PageRequest,
    } = 8,
    #[ask(Reply::Notices(PageResponse<Notice>))]
    #[tool_query(description = "A page of the notices one account holds now, newest first, each as the change that added it with its strength: one withdrawn since is gone. Where a reader that never read Notices starts. Answered as Notices is.", example = crate::examples::live_notices)]
    LiveNotices {
        recipient: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Notice(Option<Notice>))]
    #[tool_query(description = "One notice by its change's number; null for no such change and for a change that is no notice. Answered to its recipient as Notices is, to the program whose object it is about and to the program at the push role, which carries it to its recipient's devices.", example = crate::examples::notice)]
    Notice { seq: u64 },
    #[ask(Reply::Head(u64))]
    #[tool_query(description = "The number of the newest change recorded, 0 for none: a reader that starts following an account's notices reads what stands now (LiveNotices) and goes on with Notices after this number, so it reads none of the account's past.", example = crate::examples::head)]
    Head,
    #[ask(Reply::Received(Option<u64>))]
    #[tool_query(description = "The change number through which one account has received its notices; null for one that never recorded any. Answered as Notices is.", example = crate::examples::received)]
    Received { account: AccountNumber },
    #[ask(Reply::Standing(Vec<u64>))]
    #[tool_query(description = "Which of the given notice numbers of one account still stand, in the order asked: each whose relation no later change withdrew or transferred out. A reader catching up on Notices raises only these, so a notice taken back while it was away never rings. Answered as Notices is.", example = crate::examples::standing)]
    Standing {
        recipient: AccountNumber,
        seqs: Vec<u64>,
    },
    #[ask(Reply::Worded(Option<Box<Worded>>))]
    #[tool_query(description = "Kept for readers built before Told, which answers the same and is the one to read.", example = crate::examples::worded)]
    Worded { seq: u64 },
    #[ask(Reply::Reads(PageResponse<KeptRead>))]
    #[tool_query(description = "A page of how far one account has read, each name once as Read last kept it, sealed for the account's own devices, those numbered after `after` in the order they were kept: where a device that took them in up to `after` goes on, and with 0 where a new one starts. A page's cursor resumes it. Answered as Notices is.", example = crate::examples::reads)]
    Reads {
        account: AccountNumber,
        after: u64,
        page: PageRequest,
    },
    #[ask(Reply::Told(Option<Open<Told>>))]
    #[tool_query(description = "One notice finished, by its change's number: the notice, whether it still stands, for one that took a notice back the number of the one it ends, and the words the program that reported it gives it now (title, body, the duck:// path it opens without the network, what it is filed under, and for a ring the path that leaves it), null where that program words none. What a phone shows for a push. Answered as Notice is. The notice and its words each stand in their own bytes, so an app built before a new kind of notice still shows its words. Beside them stands what a notice of something someone said is made of, null where its program gives words alone: the program that says it, under the name it runs by now, and in its words who said it, the room unless it was said to the recipient alone, the text by itself, its picture as the blobs that hold it, and the op, whole but for its last field, that a typed answer is sent to that program as. at says when it was made, in Unix milliseconds, null for one from before that was kept.", example = crate::examples::told)]
    Told { seq: u64 },
    #[ask(Reply::Panels(Vec<(ProgramId, Open<Panel>)>))]
    #[tool_query(description = "What stands for one account at a glance, as a phone's home screen shows it with no app open: the panels of each program that registered some, each with its title, how it is laid out, how many there are in all, and up to `rows` rows (whom it is about, the text, whether it works, waits, is due or done, what it opens and what one press on it sends), and the look its program gives it, where it gives one. A program that does not answer is left out. Answered as Notices is.", example = crate::examples::panels)]
    Panels { of: PanelsFor },
    #[ask(Reply::Alerts(PageResponse<AlertOf>))]
    #[tool_query(description = "A page of what one account asked to be alerted of beyond what programs alert it of by themselves (AlertMeOf): each reason with its program, under the name that runs by now. Empty for an account that chose nothing. Answered as Notices is.", example = crate::examples::alerts)]
    Alerts {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Asks(Vec<(ProgramId, Open<PanelRow>)>))]
    #[tool_query(description = "What waits on one account's own answer now, in every program that registered such a list (RegisterAsks), the newest first and at most `rows` of each: the program it waits in, who asks, its title, the question whole, since when, the link that opens it, and press, what one press answers it with: the words, and the op to send to that program as the account. press is null where it takes more than one press, can't be undone or must be read first: open the link. Read again it has what still waits, so what was answered is gone. A program that does not answer is left out. Answered as Notices is.", example = crate::examples::asks)]
    Asks { of: PanelsFor },
    #[ask(Reply::ToldSince(ToldPage))]
    #[tool_query(description = "What one account was told after change `after`, oldest first and finished, in one ask: each notice as Told answers it, with words for one that still stands and none for one taken back since or one that takes a notice back, which names the one it ends. A quiet notice, told nowhere, is left out. At most `limit` notices a page (null: 20). `through` is the last notice the page went through, quiet ones among them, so a page may hold few or none; where `more` is true go on with it as `after`, and otherwise follow from it. Answered as Notices is.", example = crate::examples::told_since)]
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
