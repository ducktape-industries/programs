//! The promises program's contract: what this network agreed to keep, how each is measured by what
//! other programs announce, how it stands, and which task its breaking opened. How a promise moves is
//! announced at `<promise>`, and each time it broke at `<promise>/break/<n>`.
pub mod examples;
mod terms;

pub use abi::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use scheduler_role::RunRefused;
use store::ends::Endings;
use store::labels::Labels;
use store::standings::Standings;
pub use store::{PageRequest, PageResponse};
use subscriber_trait::Announcement;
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

/// One of the times a promise broke, by its number.
#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub struct BreakOf {
    pub promise: PromiseId,
    pub n: u64,
}

/// Where the task of a break is, as `@<program>/<number>`: at the program it was opened at,
/// whichever keeps the network's tasks by now.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct TaskAt {
    pub of: BreakOf,
    pub address: String,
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
    "What this network agreed to keep, and whether it holds now. Reach for it when somebody says what should always be so (the backup is there every morning, a question gets its answer within a day), complains that something went back to how it was, or when you have just brought something to where they wanted it: propose it, and nobody has to watch it again. It is counted by itself, and where it breaks a task opens for whoever it names; you are told when one you hold breaks and when it is back. Read promises before you change what somebody may have promised. Proposing is anyone's; it holds once a member of the network's owners group agrees. What is to be reached once is a task, not a promise. It mends nothing and measures nothing by itself: it counts what programs announce, or what an account you name reports. Guide: ## Keep something, ## Measures, ## When one breaks."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Propose something to keep. It is counted from now on and opens no work, so whoever agrees sees real figures first; then have a member of the owners group agree. terms.words is the sentence itself, in the language of those who agree on it, and terms.why how it was before and why it should stay so. terms.measure is one of four (guide: Measures): reported, one account says each time with report, every so many seconds where seconds is given; in_time, what begins at an address comes to something there within so many seconds; as_told, each announcement at an address says by its kind whether it was kept; done, each announcement becomes a task for the first taker, done within so many seconds, and as a proposal counts nothing yet. An address (at) is a duck:// path without the network, a step written * being any one step, and begins, kept, broken and off are the kinds its program announces there, as that program's guide lists them: a wrong one is taken and counts nothing, so look at counted after a while. terms.share says how many of the last how many have to be kept: 1 of 1 breaks at the first that was not. terms.takers names whom to ask in order. While the promise is broken, a break task assigned by promises goes to the next available taker after 15 minutes without a reply or work there. An assignment by somebody else stands. over names the promise this one is proposed in place of: that one stands until somebody agrees to this. Returns its number. Refused where it could never be judged: no words, no takers or one that does not exist or is revoked, a share such as 3 of 2, no time at all, no kind named, a program that does not run here, or more than 4,096 bytes. Any account.", returns = PromiseId, example = crate::examples::propose)]
    Propose {
        terms: Terms,
        over: Option<PromiseId>,
    } = 0,
    #[tool_op(ends = at_once, description = "A member of the network's owners group (ownership's owners names it): agree to a proposal for the whole network. From now on its breaking opens work. What begins is counted from here on, and one whose figures are broken already breaks at once. One proposed in place of another ends that one, whose open work goes on under this one where this is broken too. Agreeing again changes nothing. Anyone else asks a member through approvals.", example = crate::examples::agree)]
    Agree { promise: PromiseId } = 1,
    #[tool_op(ends = at_once, description = "A member of the network's owners group, or for a proposal whoever proposed it: keep a promise no more, or take a proposal back. What it counted and when it broke stay to be read, and its open task may be finished. To change one, propose it otherwise with over naming it.", example = crate::examples::end)]
    End { promise: PromiseId } = 2,
    #[tool_op(ends = at_once, description = "The account a reported promise names: say whether it was kept this time, and in one line what you found. Refused from anyone else, for a promise counted by what is announced, and for one that ended.", example = crate::examples::report)]
    Report {
        promise: PromiseId,
        kept: bool,
        said: String,
    } = 3,
    #[tool_op(
        ends = at_once,
        description = "Only the subscriptions role sends it: something happened at an address a promise is measured at. An account says how one stands with report."
    )]
    Announced(Announcement) = 4,
    #[tool_op(ends = at_once, description = "Nobody has to send it: promises books it for when one that began has to be kept by. Nothing before that, and nothing where it was kept. Any account.", example = crate::examples::due)]
    Due { promise: PromiseId, address: String } = 5,
    #[tool_op(ends = at_once, description = "Nobody has to send it: promises books it, to count what was taken down for the promises agreed to, or for the proposals, some at a time. Any account.", example = crate::examples::count)]
    Count { which: Which } = 6,
    #[tool_op(ends = at_once, description = "Nobody has to send it: promises books it after whatever may have moved the work on a promise and to check for a reply to a break task after 15 minutes. It brings that work in line with how the promise stands. case is the address of one that began, for a done promise. Nothing where all is as it should be. Any account.", example = crate::examples::tend)]
    Tend {
        promise: PromiseId,
        case: Option<String>,
    } = 7,
    #[tool_op(ends = at_once, description = "Nobody has to send it: promises books it, to take away what had begun under a promise that ended or before it was agreed to, some at a time. Any account.", example = crate::examples::sweep)]
    Sweep {
        promise: PromiseId,
        after: Option<String>,
    } = 8,
    #[tool_op(ends = at_once, description = "Only the scheduler sends it: a booked count was refused, so the next judges one thing by itself or passes it over.", example = crate::examples::count_refused)]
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
    #[tool_query(description = "Every promise that is kept or proposed, the newest first, a page at a time: its terms, who proposed and agreed to it, how many were counted and how the last few went (tally), since when it is broken and in which task, if it is. Read it before you change what somebody may have promised.", example = crate::examples::promises)]
    Promises { page: PageRequest } = 0,
    #[ask(Reply::Promises(PageResponse<Open<Card>>))]
    #[tool_query(description = "The promises that are kept no more and the proposals taken back, the newest first, each with who ended it and what stands in its place.", example = crate::examples::ended)]
    Ended { page: PageRequest } = 1,
    #[ask(Reply::Promise(Option<Open<Card>>))]
    #[tool_query(description = "One promise, as promises answers it, also once it ended; null where there is none.", example = crate::examples::promise)]
    Promise { promise: PromiseId } = 2,
    #[ask(Reply::Counted(PageResponse<Open<Counted>>))]
    #[tool_query(description = "The last few that were counted for a promise, as many as its share is of, the last first: where, since when, whether it was kept, and when it came after all where it was late. Empty some time after something should have come, an address or a kind was named wrong.", example = crate::examples::counted)]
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
    #[tool_query(description = "Each time a promise broke, the last first: since when, how it was over, and the number of the task it was taken up in, which tasks says where to find.", example = crate::examples::breaks)]
    Breaks {
        promise: PromiseId,
        page: PageRequest,
    } = 5,
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description = "What a link to a promise (<n>), or to a time it broke (<n>/break/<m>), is called: its sentence.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 6,
    #[ask(Reply::LinkStandings(Standings))]
    #[tool_query(description = "How what a link names stands: a proposal is not begun, a promise is kept, broken or ended, and a time it broke is under way until it is back.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings) = 7,
    #[ask(Reply::LinkEnds(Endings))]
    #[tool_query(description = "What ends a wait at a link: at a proposal, that it is agreed to or taken back; at a time a promise broke, that it is back or ended.", example = crate::examples::link_ends)]
    LinkEnds(::store::ends::LinkEnds) = 8,
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: everyone reads a promise's conversation and posts there, also once it ended.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 9,
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: a promise's sentence and its link path.", example = crate::examples::label)]
    Label { kind: String, id: String } = 10,
    #[ask(Reply::Hearing(Option<resource_trait::Hearing>))]
    #[tool_query(description = "For conversations: whoever proposed a promise hears what is said of it.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String } = 11,
    #[ask(Reply::Tasks(PageResponse<Open<TaskAt>>))]
    #[tool_query(description = "Where the task of each break given is, in their order, a page at a time: its address, @<program>/<number>. It stays at the program it was opened at, whichever keeps this network's tasks by now, so read a task and link to it by this and never by the number alone. A break that opened no task is left out.", example = crate::examples::tasks)]
    Tasks {
        breaks: Vec<BreakOf>,
        page: PageRequest,
    } = 12,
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
    Discussable(Option<resource_trait::before::Access>) = 8,
    Label(Option<resource_trait::Label>) = 9,
    Hearing(Option<resource_trait::Hearing>) = 10,
    Tasks(PageResponse<Open<TaskAt>>) = 11,
}

pub fn resource(program: &str, promise: PromiseId) -> resource_trait::Resource {
    resource_trait::Resource::new(program, PROMISE, &promise.to_string())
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
            "Hearing",
            "Tasks"
        ]
    );
    assert_eq!(
        describe::variants::<Measure>(),
        ["AsTold", "InTime", "Done", "Reported"]
    );
}
