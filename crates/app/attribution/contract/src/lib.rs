//! The notifications role's interface: how a program reports whom one of its objects concerns and
//! how strongly, how a reader follows one account's notices, their words, and how far it has received
//! and read them. Whatever program a network seats at the role speaks it.
mod asked;
mod examples;

pub use abi::AccountNumber;
use abi::open::Open;
pub use asked::{PanelsAsk, Worded, WordsAsk};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use notifications_role::{CARRIER, ROLE};
pub use notifications_trait::{KeptRead, Noted, Notice, Relation, SealedRead, Strength, Told};
pub use notifier_trait::{
    Actor, Change, DEEPEST, Drawn, Filed, Kind, MOST, Object, Panel, PanelAbout, PanelAt,
    PanelClear, PanelColor, PanelDrawn, PanelFrame, PanelGraph, PanelGroup, PanelInk, PanelMark,
    PanelPiece, PanelPress, PanelRoom, PanelRow, PanelStyle, PanelTime, PanelTone, PanelTongue,
    PanelWay, PanelsFor, Picture, Reason, Reported, Said, Sealed, Source, Unanswered, Words,
    for_the_seat,
};
pub use program::{Cause, Env, ProgramId};
pub use store::{PageRequest, PageResponse};

pub fn seated(env: impl std::ops::Deref<Target = Env>) -> Option<ProgramId> {
    env.role(ROLE).ok().cloned()
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Transfer {
    pub reason: Reason,
    pub from: AccountNumber,
    pub to: AccountNumber,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Relations {
    pub source: Source,
    pub revision: u64,
    pub relations: Vec<Relation>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Report {
    pub object: Object,
    pub revision: u64,
    pub actor: Actor,
    pub relations: Vec<Noted>,
    pub transfers: Vec<Transfer>,
}

/// One reason an account asks to be alerted of a program's notices for, beside what it alerts of by itself.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct AlertOf {
    pub program: ProgramId,
    pub reason: Reason,
}

/// A program that has rung or alerted somebody on this network: whether it rings, as a call does, and
/// whether the account asked about keeps it quiet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Teller {
    pub program: ProgramId,
    pub rings: bool,
    pub quiet: bool,
}

/// A page of what an account was told, oldest first, each notice finished and the quiet ones left out:
/// `through` is the last of the account's notices it went through, quiet ones among them.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToldPage {
    pub height: u64,
    pub items: Vec<Open<Told>>,
    pub through: u64,
    pub more: bool,
}

pub const PROGRAM: &str = "ducktape-industries/attribution";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Notifications: what rings a person's phone, what a press on a notice opens, and what each account was told. Use it to reach somebody who is away, when someone wants their phone to ring for more or for less, and to catch up on what you were told yourself (ToldSince). No op here sends a notice: one comes of an act that concerns somebody, a message that mentions them, a request to sign, a call, so do that act; this program's guide says which acts ring and how to bring a person to a screen: ## Reach a person who is away. What an account was told is read by that account alone. A program tells people of its own objects by the notifications trait (## Tell people what your program does). Getting notices to phones at all is push's."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "From a program whose agents wait for their relations: hand me each change about an account whose script calls me, as deliver followed by the change. Again replaces deliver. For a program that does not hear them through the subscriptions role yet, and gone once it does.", example = crate::examples::register)]
    Register { deliver: Vec<u8> } = 2,
    #[tool_op(ends = at_once, description = "From a program, about one of its objects (a kind and an id, neither with a /): whom it concerns now, in place of whom the last report named, at a revision later than that one's. Each account stands once per reason, each with how it is told: ring (someone waits for them now, until it is withdrawn), alert (a banner, and a push to a phone), present (only an app that is open), quiet (kept, told nowhere), or null for a relation nobody is told of. Leaving somebody out withdraws what they were told, and takes it off their screens. What an account did itself, and what somebody it blocks did, is no notice to it. Strength::of_act_by picks alert or quiet as every program here does: alert where a person's or an agent's act addresses them, quiet else. Refused as stale at a revision not later than the last, and from anyone but a program. For a program that does not report by the notifications trait yet.", example = crate::examples::report)]
    Report(Report) = 5,
    #[tool_op(ends = at_once, description = "From a program: several reports of its objects in one op, in order; one refused refuses them all. For a program that does not report by the notifications trait yet.", example = crate::examples::report_batch)]
    ReportBatch { reports: Vec<Report> },
    #[tool_op(ends = at_once, description = "From an account's own device, as the account: it showed the notices through this change number. The number only moves forward, and one past the newest change is refused. It says that a device is up, never that the person saw them.", example = crate::examples::received_through)]
    Received { through: u64 } = 8,
    #[tool_op(ends = at_once, description = "From a program: Report, and where to ask it for the notice's words. ask is the tag of its query that takes one Change and of its reply that answers the words or none: title, body, the duck:// path a press opens, what it is filed under, and for a ring the path that leaves it. They are asked each time the notice is read, so they change with the program's code. A plain Report reads as the program's name and the reason, and a press on it opens the program alone. For a program that does not report by the notifications trait yet.", example = crate::examples::report_worded)]
    ReportWorded { report: Report, ask: WordsAsk },
    #[tool_op(ends = at_once, description = "From an account's own device, as the account: how far it has read some places, sealed for the account's other devices, which follow with Reads. Each row is a 32-byte name only they can make out and bytes only they open. after is the newest read number the device had taken in: refused as stale, changing nothing, where a row under one of the names is newer, so take that in first.", example = crate::examples::read)]
    Read { after: u64, reads: Vec<SealedRead> },
    #[tool_op(ends = at_once, description = "From a program whose notices tell what somebody said: ReportWorded, whose words come with what the notice is made of, so a phone draws it with a face and a picture and lets the person answer in place: who said it, the room unless it was said to them alone, the text, its picture, and the op a typed answer is sent as. For a program that does not report by the notifications trait yet.", example = crate::examples::report_drawn)]
    ReportDrawn { report: Report, ask: WordsAsk },
    #[tool_op(ends = at_once, description = "From a program with something to show at a glance, on a phone's home screen for one: ask is the tag of its query that takes PanelsFor (the account, and how many rows a panel) and of its reply that answers the panels. They are asked each time they are read. A panel is rows each device draws its own way, or a look of its own for each size (drawn). Send it with your ordinary work: the same ask again changes nothing. For a program that does not report by the notifications trait yet.", example = crate::examples::register_panels)]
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
    #[tool_op(ends = at_once, description = "From a program in which something waits on somebody's own answer (a question, a request to sign, an invitation): ask is the tag of its query that takes PanelsFor and of its reply that answers what waits on that account now, the newest first: who asks, the title, the question whole, since when, the link that opens it, and the op one press answers it with where one press can. Only what must be answered before something goes on; what is new to somebody is a notice (Report). Send it with your ordinary work: the same ask again changes nothing. For a program that does not report by the notifications trait yet.", example = crate::examples::register_asks)]
    RegisterAsks { ask: PanelsAsk },
    #[tool_op(ends = at_once, description = "From an account, for itself: quiet true turns one program's notices off for me, false turns them on again as they were. While off, nothing it tells me rings my phone, raises a banner or stands in my list of notices, a call of it neither, whatever I asked of it by AlertMeOf, which is kept for when it is on again. It is as it was in the program's own screens, what waits on my own answer still stands in Asks, and what acts for me hears it all the same. For all of one program; one room is turned off by conversations' SetNotices. Tellers answers which programs there are to turn off and which are; turning off one that never told anybody anything is kept too. Refused where no program runs under that name. Nobody sets it for another: ask a person to sign it, through approvals.", example = crate::examples::keep_quiet)]
    KeepQuiet { program: ProgramId, quiet: bool },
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
    #[tool_query(description = "What waits on one account's own answer now, in every program that keeps such a list, Due before the rest, newest first in each group and at most rows per program: who asks, the question whole, since when, the link that opens it, and press, the op that answers it in one press; null where it has to be opened and read first. To the account alone: for somebody else ask approvals' waiting_for, task's awaited_by and forge's review_requests, and other programs may keep more.", example = crate::examples::asks)]
    Asks { of: PanelsFor },
    #[ask(Reply::ToldSince(ToldPage))]
    #[tool_query(description = "What one account was told after change `after`, oldest first and finished as Told answers it, at most limit a page (null: 20): what am I to know since I last looked. One taken back since has no words, and quiet ones are left out. Go on with through as after while more is true. To the account alone.", example = crate::examples::told_since)]
    ToldSince {
        recipient: AccountNumber,
        after: u64,
        limit: Option<u64>,
    },
    #[ask(Reply::Tellers(PageResponse<Open<Teller>>))]
    #[tool_query(description = "Which programs one account may turn off, by name: each that ever rang or alerted anybody on this network, so a program put up yesterday stands here from its first notice on, and each the account keeps quiet (quiet, by KeepQuiet). rings says that it rings as a call does. One that runs no more is left out. To the account alone.", example = crate::examples::tellers)]
    Tellers {
        account: AccountNumber,
        page: PageRequest,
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
    Tellers(PageResponse<Open<Teller>>),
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
            "KeepQuiet",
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
