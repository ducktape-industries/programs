//! The `wake` program: an account arms a wake on one event (a block's height, a forge ref, change
//! or commit check, a files path, a program's code, a clear chat place), and the first time it
//! happens wake tells that account, through attribution, as a `Result` on its object `wake/<id>` (`rules.rs`).
mod examples;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use ::program::{AccountNumber, BlobId, ProgramId};
pub use egress_contract::Event;
pub use program::Wake;
pub use store::{PageRequest, PageResponse};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use crate::state::{BY_ACCOUNT, LISTENERS, MARKS, SCHEDULED, WAKES};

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
    Filed(files::SnapshotRow),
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
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Firing {
    pub key: Key,
    pub fired: Fired,
    pub lo: u64,
    pub hi: u64,
}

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
    #[tool_op(description = "Cancel an open wake. Its account only: the wake is gone, and the account is handed that it was cancelled, at no strength; while it is handed, Marked still answers whom the wake was for.", example = crate::examples::cancel)]
    Cancel { id: u64 },
    #[tool_op(description = "This program's own scheduled entry only: a wake's block has come.")]
    Due,
    #[tool_op(description = "Ends wake id if it is a pod wake still open from when wake followed pods. Anyone may send it.", example = crate::examples::pod_wait)]
    PodWait { id: u64 },
    #[tool_op(
        description = "From the program bound to the egress role only: an event of a pod wake's stream, which ends that wake."
    )]
    PodEvent { id: u64, event: Event },
    #[tool_op(
        description = "From forge only: a ref moved, a change opened, was reviewed, closed, merged or left a merge queue, or a status was reported on a commit."
    )]
    Forged(forge::Watched),
    #[tool_op(description = "From files only: a commit, for the wakes on a files path.")]
    Filed(files::SnapshotRow),
    #[tool_op(
        description = "This program's own scheduled entry only: ends the first open wake on a ref, change or path with an id in (lo, hi] as what happened, and books the two halves of the rest for the next block."
    )]
    Fan { firing: Firing },
    #[tool_op(
        description = "From conversations only: a hold or a draft ended in a place, for the wakes waiting for a chat room's place to clear."
    )]
    Placed(conversations::PlaceEvent),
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
#[ask(Wake)]
pub enum Query {
    #[ask(Reply::Wake(Option<WakeRow>))]
    #[reads(WAKES)]
    #[tool_query(description = "One wake: its account, what it waits for, and how it ended. A cancelled wake is gone.", example = crate::examples::one)]
    Wake { id: u64 },
    #[ask(Reply::Wakes(PageResponse<WakeRow>))]
    #[reads(BY_ACCOUNT, WAKES)]
    #[tool_query(description = "An account's wakes, open and ended, oldest first.", example = crate::examples::wakes)]
    Wakes {
        account: AccountNumber,
        page: PageRequest,
    },
    #[ask(Reply::Overdue(PageResponse<WakeRow>))]
    #[reads(SCHEDULED, WAKES)]
    #[tool_query(description = "The open height wakes whose block is more than blocks before the height it answers at, by id: their scheduler entry ran, or went elsewhere, without ending them. A page looks at limit of the wakes still booked, so it can hold none and still have next.", example = crate::examples::overdue)]
    Overdue { blocks: u64, page: PageRequest },
    #[ask(Reply::Marked(Option<Marked>))]
    #[reads(WAKES, LISTENERS, MARKS)]
    #[tool_query(description = "Whom a wake was armed for: the listener and the mark it was armed with, each null when it named none. It answers while the wake is open, once it has ended, and for a cancelled one until its account has been told of the cancel. Null for no such wake.", example = crate::examples::marked)]
    Marked { id: u64 },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Wake(Option<WakeRow>),
    Wakes(PageResponse<WakeRow>),
    Overdue(PageResponse<WakeRow>),
    Marked(Option<Marked>),
}

pub fn pod_event_as(id: u64) -> Vec<u8> {
    let mut deliver = vec![4];
    deliver.extend(id.to_le_bytes());
    deliver
}

pub fn forged_as() -> Vec<u8> {
    vec![5]
}

pub fn filed_as() -> Vec<u8> {
    vec![6]
}

pub fn placed_as() -> Vec<u8> {
    vec![8]
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let wake = |id: &u64| field("wake", Value::count(*id));
    let armed_for = |listener: &Option<u64>| {
        let named = listener.map(|listener| field("listener", Value::count(listener)));
        named.into_iter().collect::<Vec<_>>()
    };
    let (title, fields) = match op {
        Op::WakeOn { event } => (format!("Wake on {}", rules::what(event)), Vec::new()),
        Op::Cancel { id } => (format!("Cancel wake {id}"), vec![wake(id)]),
        Op::Due => ("A wake's block has come".to_owned(), Vec::new()),
        Op::PodWait { id } => (format!("End wake {id}, a pod wake"), vec![wake(id)]),
        Op::PodEvent { id, .. } => (format!("End wake {id}, a pod wake"), vec![wake(id)]),
        Op::Forged(_) => ("Hear a ref or a change forge moved".to_owned(), Vec::new()),
        Op::Filed(_) => ("Hear a files commit".to_owned(), Vec::new()),
        Op::Fan { firing } => (format!("End the next wake up to {}", firing.hi), Vec::new()),
        Op::Placed(_) => ("Hear a place's hold or draft end".to_owned(), Vec::new()),
        Op::WakeListener { listener, event } => (
            format!("Wake on {}", rules::what(event)),
            vec![field("listener", Value::count(*listener))],
        ),
        Op::WakeSince {
            listener, event, ..
        }
        | Op::WakeMarked {
            listener,
            event,
            seen: Some(_),
            ..
        } => (
            format!("Wake on {} since it was last read", rules::what(event)),
            armed_for(listener),
        ),
        Op::WakeMarked {
            listener, event, ..
        } => (
            format!("Wake on {}", rules::what(event)),
            armed_for(listener),
        ),
    };
    describe::Description { title, fields }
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
            "WakeMarked"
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

#[test]
fn the_tags_are_the_ops_own() {
    let event = Event {
        id: 1,
        seq: 0,
        data: Vec::new(),
    };
    let heard = Op::PodEvent { id: 9, event };
    assert_eq!(abi::encode(&heard)[..9], pod_event_as(9));
    let closed = forge::Watched::Closed {
        repo: "notes".into(),
        n: 1,
        by: ::program::Principal::Root,
    };
    assert_eq!(abi::encode(&Op::Forged(closed))[..1], forged_as());
    let cleared = conversations::PlaceEvent::Cleared {
        root_key: chat::room("general").key(),
        thread: None,
    };
    assert_eq!(abi::encode(&Op::Placed(cleared))[..1], placed_as());
}
