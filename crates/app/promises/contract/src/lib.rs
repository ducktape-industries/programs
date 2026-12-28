//! The promises program's contract: what this network agreed to keep, how each is measured by what
//! other programs announce, how it stands, and which task its breaking opened. How a promise moves is
//! announced at `<promise>`, and each time it broke at `<promise>/break/<n>`.
pub mod examples;
mod terms;

pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_contract::RunRefused;
use store::ends::Endings;
use store::labels::Labels;
use store::standings::Standings;
pub use store::{PageRequest, PageResponse};
use subscriptions_contract::Announcement;
pub use terms::{Measure, Pattern, SECOND, Share, TERMS_BYTES, Terms};

pub const PROGRAM: &str = "ducktape-industries/promises";

pub type PromiseId = u64;

pub type TaskId = u32;

/// The step of an address under a promise that names one time it broke.
pub const BREAK: &str = "break";

/// The kind of resource a promise's conversation is about, at the promise's number.
pub const PROMISE: &str = "promise";

/// What is announced at a promise's own address, as an announcement's `kind`.
pub const PROPOSED: &str = "proposed";
pub const AGREED: &str = "agreed";
/// At a promise, and at a time it broke that it ended in.
pub const ENDED: &str = "ended";
/// At a time it broke.
pub const BROKEN: &str = "broken";
pub const BACK: &str = "back";

/// Who did a thing, and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Stamp {
    pub by: AccountNumber,
    pub height: u64,
    pub time: u64,
}

/// How a promise came to be kept no more, and the one that stands in its place if one does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ended {
    pub at: Stamp,
    pub replaced_by: Option<PromiseId>,
}

/// How many were counted, and how the last few of them went since it last broke or came back.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema,
)]
pub struct Tally {
    pub counted: u64,
    /// The first of those that count now, from 1.
    pub from: u64,
    pub kept: u32,
    pub broken: u32,
}

/// Which promises a count is for. Those agreed to are counted in a line of their own, so that no
/// number of proposals keeps them waiting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Which {
    Agreed,
    Proposed,
}

impl store::KeyCodec for Which {
    fn encode_key(&self, out: &mut Vec<u8>) {
        (*self as u8).encode_key(out);
    }

    fn decode_key(bytes: &mut &[u8]) -> Option<Which> {
        match u8::decode_key(bytes)? {
            0 => Some(Which::Agreed),
            1 => Some(Which::Proposed),
            _ => None,
        }
    }
}

/// What could not be counted, since counting it was refused: how often, and why and when the last.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PassedOver {
    pub times: u64,
    pub why: String,
    pub time: u64,
}

/// A promise as it is kept.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Promise {
    pub id: PromiseId,
    pub terms: Terms,
    /// The one it is proposed in place of.
    pub over: Option<PromiseId>,
    pub proposed: Stamp,
    pub agreed: Option<Stamp>,
    pub ended: Option<Ended>,
    pub tally: Tally,
    pub passed_over: Option<PassedOver>,
    /// How often it broke, and which of those times is not over.
    pub breaks: u64,
    pub broken: Option<u64>,
    /// The task it opened last, until that is finished.
    pub task: Option<TaskId>,
}

/// How a promise stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    /// Nobody agreed to it yet: it is counted, and opens no work.
    Proposed,
    Kept,
    Broken,
    Ended,
}

impl Promise {
    pub fn counted_among(&self) -> Which {
        match self.agreed {
            Some(_) => Which::Agreed,
            None => Which::Proposed,
        }
    }

    /// Since when what begins under it counts: agreeing to it starts every clock anew.
    pub fn counts_since(&self) -> u64 {
        self.agreed.unwrap_or(self.proposed).time
    }

    pub fn stands(&self) -> Stands {
        match (self.ended, self.agreed, self.broken) {
            (Some(_), _, _) => Stands::Ended,
            (None, None, _) => Stands::Proposed,
            (None, Some(_), Some(_)) => Stands::Broken,
            (None, Some(_), None) => Stands::Kept,
        }
    }

    /// Whether more of the last few were late or failed than its share allows.
    pub fn too_many_broke(&self) -> bool {
        self.tally.broken > self.terms.share.may_break()
    }

    /// Whether as many as its share asks for were kept.
    pub fn enough_were_kept(&self) -> bool {
        self.tally.kept >= self.terms.share.kept
    }
}

/// How a time it broke was over.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Over {
    /// Enough were kept again.
    Back { time: u64 },
    /// The promise itself ended.
    Ended { time: u64 },
}

/// One time a promise broke: since when, over how, and the task somebody took it up in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Break {
    pub n: u64,
    pub since: u64,
    /// How the last few had gone as it broke.
    pub stood: Tally,
    pub over: Option<Over>,
    pub task: Option<TaskId>,
}

/// A promise, and the time it broke that is not over.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Card {
    pub promise: Promise,
    pub broken: Option<Break>,
}

/// Something that began and is not over: at which address, when, by when it had to be kept, and its
/// number among the counted once that time passed.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Case {
    pub address: String,
    pub said: String,
    pub since: u64,
    pub due: u64,
    pub late: Option<u64>,
    pub task: Option<TaskId>,
}

/// What became of one that was counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Came {
    /// It was late, and is still waited for.
    NotYet,
    /// It came to what was promised, or was told as it is, at this time.
    At(u64),
    /// It came to what counts against it, at this time.
    Failed(u64),
    /// It was late, and then called off.
    Off(u64),
    /// Nothing came in its time, and the next one is waited for.
    Never,
}

/// One that was counted, as the nth.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Counted {
    pub n: u64,
    pub address: String,
    pub said: String,
    pub since: u64,
    pub kept: bool,
    pub came: Came,
    pub task: Option<TaskId>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "What this network agreed to keep, whether it holds now, and who takes it up when it breaks. Use it whenever somebody reaches a figure worth holding, says what should always be so, or complains that something went back to how it was: propose it as a promise and nobody has to watch it again. A promise is a sentence people agree on (an approved change lands within 20 minutes, the nightly backup is made every day, a question from outside is answered within a day) with a measure beside it: which announcements of which program begin, keep or break it, in how long, how many of the last so many have to be kept, and who takes it up. Anyone proposes one, and it is counted from then on without opening any work, so whoever agrees sees its real figures first; one member of the network's owners group agrees for all. From then on it is kept by itself: every announcement at its address is counted, a deadline that passes in silence counts against it, and once more broke than its share allows it is broken: it says so at its own address, and opens a task for the first of its takers who acts. That task cannot be finished before the promise is back, whoever holds it and whatever they say, and goes to the next taker when its holder is suspended or revoked. An agent is woken only when a promise breaks and when it is back. Before you change something a promise is about, read Promises: where two cannot both be kept, look for a way that keeps both, and else propose one of them otherwise. A program is measured by what it announces through the subscriptions role; what no program announces, an account measures itself and says with Report. Everyone on the network reads every promise."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Any account: propose something to keep. terms.words is the sentence itself, in the language of those who agree on it, and terms.why what it was like before and why it should stay so. terms.measure is one of four. in_time: what begins at an address (at, a duck:// path without the network where a step written * is any one step, like @ducktape-industries/forge/notes/change/*) has to come to something there in so many seconds: begins, kept, broken and off are the kinds its program announces there, broken counting against it at once, such as what was asked for and could not be done, and off calling one that began off without counting it, as its address closing with a kind you did not name does; the same kind as begins and kept makes a beat, such as a backup that has to be made again every day, and each time that passes in silence counts against it. as_told: each announcement says by itself whether it was kept, by its kind: a check that passed or failed. done: each announcement becomes a task for the first taker, which has to be done in so many seconds, for news somebody has to answer; one that is cancelled is not counted. reported: the account by says each time with Report, and has to every so many seconds where seconds is given. A program's guide names the kinds it announces, and its Subscribers and a trial tell: a proposal is counted from now on, so look at Counted after a while. terms.share says how many of the last how many have to be kept; 1 of 1 breaks at the first that was not. terms.takers are the accounts that take it up, the first who acts then. over names a promise this one is proposed in place of: that one stands until somebody agrees to this. A done proposal opens no task and so counts nothing before it is agreed to. Returns its number. Then ask a member of the owners group for Agree, through the approvals program, saying what it will hold and what it counted so far.", returns = PromiseId, example = crate::examples::propose)]
    Propose {
        terms: Terms,
        over: Option<PromiseId>,
    } = 0,
    #[tool_op(ends = at_once, description = "A member of the network's owners group (ownership's Owners names it): agree to a proposal for the whole network. From now on its breaking opens work, and what begins is counted from here on; one whose figures are broken already breaks at once, as they stand. One proposed in place of another ends that one: its open work is let go, or goes on under this one where this one is broken too. Agreeing again changes nothing.", example = crate::examples::agree)]
    Agree { promise: PromiseId } = 1,
    #[tool_op(ends = at_once, description = "A member of the network's owners group, or for a proposal whoever proposed it: keep a promise no more, or take a proposal back. What it counted and when it broke stay to be read, and its open task may be finished. To change one, Propose it otherwise with over naming it.", example = crate::examples::end)]
    End { promise: PromiseId } = 2,
    #[tool_op(ends = at_once, description = "The account a reported promise names: say whether it was kept this time, and what you found in one line.", example = crate::examples::report)]
    Report {
        promise: PromiseId,
        kept: bool,
        said: String,
    } = 3,
    #[tool_op(
        ends = at_once,
        description = "From the subscriptions role alone: an activity at an address a promise is measured at, a task this program opened, or an account. It is only taken down here, once for the promises agreed to and once for the proposals where either listen, and counted by Count in a run of its own."
    )]
    Announced(Announcement) = 4,
    #[tool_op(ends = at_once, description = "Any account, and this program's own booked run: the time one that began had to be kept by has come. Nothing before that, and nothing where it was kept.", example = crate::examples::due)]
    Due { promise: PromiseId, address: String } = 5,
    #[tool_op(ends = at_once, description = "Any account, and this program's own booked run: count what was taken down for the promises agreed to, or for the proposals, in the order it came, some at a time. The two never wait for each other.", example = crate::examples::count)]
    Count { which: Which } = 6,
    #[tool_op(ends = at_once, description = "Any account, and this program's own booked run: bring the work on a promise in line with how it stands. Broken with no open task, it opens one; held by someone who no longer acts, it goes to the next taker who does; back with nobody holding it, it is done. case is the address of one that began, for a promise whose cases are tasks. Nothing where all is as it should be.", example = crate::examples::tend)]
    Tend {
        promise: PromiseId,
        case: Option<String>,
    } = 7,
    #[tool_op(ends = at_once, description = "Any account, and this program's own booked run: take away what had begun under a promise that ended, or before it was agreed to, some at a time, by address after the one given.", example = crate::examples::sweep)]
    Sweep {
        promise: PromiseId,
        after: Option<String>,
    } = 8,
    #[tool_op(ends = at_once, description = "From the scheduler alone: a booked Count was refused. The next one counts one thing by itself, and where that one is refused too it is passed over, so nothing holds up what came after it, and its promise says so (passed_over).", example = crate::examples::count_refused)]
    CountRefused { which: Which, refused: RunRefused } = 9,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Promises(PageResponse<Open<Card>>))]
    #[tool_query(description = "Every promise that is kept or proposed, the newest first: its terms, who proposed and agreed to it, how many were counted and how the last few went (tally), and since when it is broken and in which task, if it is. Read it before you change what somebody may have promised.", example = crate::examples::promises)]
    Promises { page: PageRequest } = 0,
    #[ask(Reply::Promises(PageResponse<Open<Card>>))]
    #[tool_query(description = "The promises that are kept no more, and the proposals taken back, the newest first, each with who ended it and what stands in its place.", example = crate::examples::ended)]
    Ended { page: PageRequest } = 1,
    #[ask(Reply::Promise(Option<Open<Card>>))]
    #[tool_query(description = "One promise, as Promises answers it, also once it ended; null where there is none.", example = crate::examples::promise)]
    Promise { promise: PromiseId } = 2,
    #[ask(Reply::Counted(PageResponse<Open<Counted>>))]
    #[tool_query(description = "What was counted for a promise, the last first, as many as its share is of: where, since when, whether it was kept, and when it came after all where it was late.", example = crate::examples::counted)]
    Counted {
        promise: PromiseId,
        page: PageRequest,
    } = 3,
    #[ask(Reply::Waiting(PageResponse<Open<Case>>))]
    #[tool_query(description = "What began under a promise and is not over, by address: since when, and by when it has to be kept.", example = crate::examples::waiting)]
    Waiting {
        promise: PromiseId,
        page: PageRequest,
    } = 4,
    #[ask(Reply::Breaks(PageResponse<Open<Break>>))]
    #[tool_query(description = "Each time a promise broke, the last first: since when, how it was over, and the task it was taken up in.", example = crate::examples::breaks)]
    Breaks {
        promise: PromiseId,
        page: PageRequest,
    } = 5,
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "What a promise's link, or a link to a time it broke, is called: its sentence.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 6,
    #[ask(Reply::LinkStandings(Standings))]
    #[tool_query(description = "How what a link names stands: a proposal is not begun, a promise is kept, broken or ended, and a time it broke is under way until it is back.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings) = 7,
    #[ask(Reply::LinkEnds(Endings))]
    #[tool_query(description = "What ends a wait at a link: at a proposal, that it is agreed to or taken back; at a time a promise broke, that it is back or ended.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 8,
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: everyone reads a promise's conversation and posts there, also once it ended.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 9,
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: a promise's sentence and its link path.", example = crate::examples::label)]
    Label { kind: String, id: String } = 10,
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: whoever proposed a promise hears what is said of it.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String } = 11,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Promises(PageResponse<Open<Card>>) = 0,
    Promise(Option<Open<Card>>) = 1,
    Counted(PageResponse<Open<Counted>>) = 2,
    Waiting(PageResponse<Open<Case>>) = 3,
    Breaks(PageResponse<Open<Break>>) = 4,
    LinkPreviews(Labels) = 5,
    LinkStandings(Standings) = 6,
    LinkEnds(Endings) = 7,
    Discussable(Option<conversations_contract::Access>) = 8,
    Label(Option<conversations_contract::Label>) = 9,
    Hearing(Option<conversations_contract::Hearing>) = 10,
}

pub fn resource(program: &str, promise: PromiseId) -> conversations_contract::Resource {
    conversations_contract::Resource::new(program, PROMISE, &promise.to_string())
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

#[test]
fn variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "Propose",
            "Agree",
            "End",
            "Report",
            "Announced",
            "Due",
            "Count",
            "Tend",
            "Sweep",
            "CountRefused"
        ]
    );
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Promises",
            "Ended",
            "Promise",
            "Counted",
            "Waiting",
            "Breaks",
            "LinkPreviews",
            "LinkStandings",
            "LinkEnds",
            "Discussable",
            "Label",
            "Hearing"
        ]
    );
    assert_eq!(
        describe::variants::<Measure>(),
        ["AsTold", "InTime", "Done", "Reported"]
    );
}
