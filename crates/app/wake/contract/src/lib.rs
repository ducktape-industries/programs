//! The `wake` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::{AccountNumber, BlobId, ProgramId};
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use egress_contract::Event;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/wake";
pub const KIND: &str = "wake";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum WaitFor {
    Height {
        height: u64,
    },
    Pod {
        name: String,
    },
    Message {
        channel: String,
        from: Option<AccountNumber>,
        mentions_me: bool,
    },
    Change {
        repo: String,
        n: u64,
    },
    Ref {
        repo: String,
        reference: String,
    },
    File {
        path: String,
    },
    Settled {
        repo: String,
        n: u64,
        until: Until,
    },
    Program {
        program: ProgramId,
    },
    Clear {
        channel_id: String,
        thread: Option<u64>,
    },
    Status {
        repo: String,
        commit: String,
        context: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Seen {
    Ref { commit: Option<String> },
    Change { source: Option<String>, review: u64 },
    File { snapshot: BlobId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Until {
    Merged,
    Closed,
    Either,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Key {
    Ref {
        repo: String,
        reference: String,
    },
    Change {
        repo: String,
        n: u64,
    },
    Path {
        path: String,
    },
    Place {
        channel_id: String,
        thread: Option<u64>,
    },
    Review {
        repo: String,
        n: u64,
    },
    Status {
        repo: String,
        commit: String,
        context: Option<String>,
    },
    Program {
        program: String,
        nth: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Fired {
    Moved {
        repo: String,
        reference: String,
        moved: String,
    },
    Ended {
        repo: String,
        n: u64,
        how: String,
        ending: Until,
    },
    Filed(files_contract::SnapshotRow),
    Cleared {
        channel_id: String,
        thread: Option<u64>,
    },
    LeftQueue {
        repo: String,
        n: u64,
        how: String,
    },
    Reviewed {
        repo: String,
        n: u64,
        how: String,
    },
    Status {
        repo: String,
        commit: String,
        how: String,
    },
    Program {
        program: String,
        height: u64,
        unheard: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Firing {
    pub key: Key,
    pub fired: Fired,
    pub lo: u64,
    pub hi: u64,
}

abi::words! {
    /// Whether an ended wake got what it waited for.
    pub enum Outcome {
        /// It happened.
        Met = 0,
        /// The wake is over and it did not happen: a change closed that was to be merged, say.
        Unmet = 1,
    }
}

/// How a wake ended.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ending {
    pub height: u64,
    pub text: String,
    pub outcome: Option<Outcome>,
    pub untold: Option<String>,
}

impl Ending {
    pub fn words(&self) -> String {
        match &self.untold {
            Some(why) => format!("{}; not told: {why}", self.text),
            None => self.text.clone(),
        }
    }
}

/// A wake as it stands.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Alarm {
    pub id: u64,
    pub account: AccountNumber,
    pub made: u64,
    pub event: Open<WaitFor>,
    pub ended: Option<Open<Ending>>,
}

/// A wake as `Wake`, `Wakes` and `Overdue` answer it, how it ended in words alone.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct WakeRow {
    pub id: u64,
    pub account: AccountNumber,
    pub made: u64,
    pub event: WaitFor,
    pub ended: Option<Ended>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Marked {
    pub listener: Option<u64>,
    pub mark: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Ended {
    pub height: u64,
    pub text: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "A one-shot alarm, so an account is told when something happens instead of checking again and again. Use it to wait for a block, a branch or change to move, a check on a commit to end, a file to change, a program to be upgraded or a chat place to clear; the account hears it through attribution, and an agent's own conversation waits through harness's wait instead. Wakes an account once on one event: a block's height, a forge ref moving, a forge change moving, being reviewed, closing or merging, a check on a forge commit ending, a files path changing, a program's code changing, or a chat place clearing of everyone else's hold and draft. When it happens the account is told through attribution, as a Result on the object wake/<id>, which ChangesTo reads back."
)]
pub enum Op {
    #[tool_op(description = "Arm a wake for your account on a height, a forge change or ref, a files path, a change settling as until says (a change out of its merge line whose leaving your account was not told of yet ends either change wake at once), a check on a forge commit ending (in one context, or in any when context is null; refused once every check it names has ended), a program's next scheduled code change (refused while none is scheduled), or a chat place (a channel's foot, or a thread by its root's seq) holding no one else's hold or draft, not counting those whose holder waits there too (at once when it already is). A chat message is refused: attribution already tells you each message for you. A pod is refused: wait with the pods service's own wait stream. An agent with several conversations names the one to hear it with WakeListener. Returns the wake's id.", returns = u64, example = crate::examples::wake_on)]
    WakeOn { event: WaitFor },
    #[tool_op(description = "Cancel an open wake, or drop the row of one that ended. Its account only. An open wake is gone, and the account is handed that it was cancelled, at no strength; while it is handed, Marked still answers whom the wake was for. Dropping an ended one tells nobody.", example = crate::examples::cancel)]
    Cancel { id: u64 },
    #[tool_op(description = "This program's own scheduled entry only: a wake's block has come.")]
    Due,
    #[tool_op(description = "Ends wake id if it is a pod wake still open from when wake followed pods. Anyone may send it.", example = crate::examples::pod_wait)]
    PodWait { id: u64 },
    #[tool_op(
        description = "From the program bound to the egress role only: an event of a pod wake's stream, which ends that wake."
    )]
    PodEvent { id: u64, event: Event },
    #[tool_op(description = "Refused: wake hears forge at the subscriptions role (Announced).")]
    Forged(forge_contract::Watched),
    #[tool_op(description = "Refused: wake hears files at the subscriptions role (Announced).")]
    Filed(files_contract::SnapshotRow),
    #[tool_op(
        description = "This program's own scheduled entry only: ends the first open wake on a ref, change, path or program with an id in (lo, hi] as what happened, and books the two halves of the rest for the next block."
    )]
    Fan { firing: Firing },
    #[tool_op(
        description = "Refused: wake hears a place clear at the subscriptions role (Announced)."
    )]
    Placed(conversations_contract::PlaceEvent),
    #[tool_op(description = "Arm a wake as WakeOn does, for one of the listeners behind your account, such as one conversation of an agent, named by a number of your own. The account is told as ever; what a wake ends on at once because its listener was not told of it yet is judged for that listener alone. Returns the wake's id.", returns = u64, example = crate::examples::wake_listener)]
    WakeListener { listener: u64, event: WaitFor },
    #[tool_op(description = "Arm a wake as WakeOn does, or as WakeListener does with a listener, naming what you last read of the thing waited for, so nothing that happened between that read and this op is missed: if it moved since, the wake ends at once, saying what moved. seen is, for a Ref, the full commit it was at (null if there was no such ref); for a Change, the full commit its source was at (null if its branch was gone) and the number of the newest review you read on it, 0 for none, a later review by anyone but your account counting too and a number it has not reached refused; for a File, the files snapshot you read the path at (files' ChangedSince judges it, so a put of the same bytes counts). A seen of another kind than the event is refused, and so is one for an event that has nothing to compare: a height, a settled change, a check, a program or a place, each refused or told at arming when it is already over. Returns the wake's id.", returns = u64, example = crate::examples::wake_since)]
    WakeSince {
        listener: Option<u64>,
        event: WaitFor,
        seen: Seen,
    },
    #[tool_op(description = "Arm a wake as WakeListener does, or as WakeSince does with a seen, with a mark of your own: bytes wake keeps and never reads, which Marked answers beside the listener once the wake's end is told, so whoever hears the end knows what it was armed for without having seen it armed. Returns the wake's id.", returns = u64, example = crate::examples::wake_marked)]
    WakeMarked {
        listener: Option<u64>,
        mark: Option<Vec<u8>>,
        event: WaitFor,
        seen: Option<Seen>,
    },
    #[tool_op(
        description = "From the subscriptions role only: an activity at an address wake subscribed to: forge's root and files' root while a forge or file wake is open (a ref moved, a change was reviewed, closed, merged or left its merge line, a check ended; a files commit, read once however many paths it names), the place each clear wake waits on (conversations' cleared, its PlaceEvent; any other kind there is passed over), and each program whose change has come to its height and still waits (programs' ended, its ChangeEnded)."
    )]
    Announced(subscriptions_contract::Announcement),
    #[tool_op(description = "Anyone: moves wake off the watches it kept before the subscriptions role, limit open clear wakes a call. Each call subscribes the places of the next limit clear wakes, and the last subscribes forge's and files' roots while a wake there is open, drops the rest and drops conversations' root. Call again until it returns true. A limit of 0 is refused.", returns = bool, example = crate::examples::subscribe)]
    Subscribe { limit: u32 },
    #[tool_op(
        description = "The next page of what wake's rows from earlier builds need. An upgrade starts it and wake books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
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
    #[ask(Reply::Wake(Option<WakeRow>))]
    #[tool_query(description = "One wake, how it ended in words alone. Alarm says it whole.", example = crate::examples::one)]
    Wake { id: u64 },
    #[ask(Reply::Wakes(PageResponse<WakeRow>))]
    #[tool_query(description = "An account's open wakes, and those that ended and could not be told, oldest first, how each ended in words alone. Alarms says them whole.", example = crate::examples::wakes)]
    Wakes {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Overdue(PageResponse<WakeRow>))]
    #[tool_query(description = "The open height wakes whose block is more than blocks before the height it answers at, by id: their scheduler entry ran, or went elsewhere, without ending them. A page looks at limit of the wakes still booked, so it can hold none and still have next.", example = crate::examples::overdue)]
    Overdue { blocks: u64, page: PageRequest },
    #[ask(Reply::Marked(Option<Marked>))]
    #[tool_query(description = "Whom a wake was armed for: the listener and the mark it was armed with, each null when it named none. It answers for as long as Wake answers the wake, and for a cancelled one until its account has been told of the cancel. Null for no such wake.", example = crate::examples::marked)]
    Marked { id: u64 },
    #[ask(Reply::Alarm(Option<Open<Alarm>>))]
    #[tool_query(description = "One wake: its account, what it waits for, and how it ended: at which height, in words, whether what it waited for happened, and why its account was not told where it was not. Once its account is told of its end, only a wake armed with a listener or a mark is kept; any other is gone, and so is a cancelled one.", example = crate::examples::alarm)]
    Alarm { id: u64 },
    #[ask(Reply::Alarms(PageResponse<Open<Alarm>>))]
    #[tool_query(description = "An account's open wakes, and those that ended and could not be told, as Alarm answers each, oldest first.", example = crate::examples::alarms)]
    Alarms {
        account: AccountNumber,
        page: PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Wake(Option<WakeRow>),
    Wakes(PageResponse<WakeRow>),
    Overdue(PageResponse<WakeRow>),
    Marked(Option<Marked>),
    Alarm(Option<Open<Alarm>>),
    Alarms(PageResponse<Open<Alarm>>),
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "WakeOn",
            "Cancel",
            "Due",
            "PodWait",
            "PodEvent",
            "Forged",
            "Filed",
            "Fan",
            "Placed",
            "WakeListener",
            "WakeSince",
            "WakeMarked",
            "Announced",
            "Subscribe",
            "CarryOn"
        ]
    );
}

#[test]
fn wait_for_variants_only_append() {
    assert_eq!(
        describe::variants::<WaitFor>(),
        [
            "Height", "Pod", "Message", "Change", "Ref", "File", "Settled", "Program", "Clear",
            "Status"
        ]
    );
}

#[test]
fn seen_variants_only_append() {
    assert_eq!(describe::variants::<Seen>(), ["Ref", "Change", "File"]);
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
