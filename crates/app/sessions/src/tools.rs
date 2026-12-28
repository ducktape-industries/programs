//! What sessions tells an agent of its ops and queries. Its `Op` and `Query` are the sessions
//! role's, so these markers carry each variant's words and a working value.
use ::program::tools::{Described, Tool, example};
use abi::session::{Declared, Event, Input, Log, Session, Tick};
use abi::{BlobId, Root};
use sessions_contract::{Op, Query};

pub const ENDS: &str = "\
    Declare at_once\nClaim at_once\nCommit at_once\nRelease at_once\nSettle at_once\n\
    Unsigned at_once\nLift at_once\nFail at_once\nChecked at_once\n\
    CarryOn at_once\n";

pub(crate) struct Ops;

pub(crate) struct Queries;

fn told<T: borsh::BorshSerialize>(
    variant: &'static str,
    description: &'static str,
    value: T,
    reply: &'static str,
) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply,
        deprecated: None,
    }
}

fn town() -> Session {
    Session {
        program: "ducktape-industries/town".into(),
        room: "field".into(),
    }
}

impl Described for Ops {
    const ABOUT: &'static str = "Fast live rooms, such as a game or a shared space people move around in, that run off chain on a node and settle back on chain. A room program uses it; read sessions to see what is live, and why a room somebody cannot get into has nobody leading it. A member node runs a room itself, so no program has to be placed on halo for it, and a room nobody is in is quiet: its commits stand still, and that is no fault. The sessions role: a room program declares its rooms' sessions, a member node leads one off chain from the room program's own code and commits each period's log (kept as a blob), and anyone settles a tick whose root the node forged or an input no key signed.";

    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Declare",
                "From a room's program, as itself: declare one of its rooms' session (tick length in microseconds, finalized blocks per commit), or end it with null. Declaring again keeps the session's tip.",
                Op::Declare {
                    room: "field".into(),
                    declared: Some(Declared {
                        tick_micros: 1000,
                        commit_every: 60,
                    }),
                },
                "",
            ),
            told(
                "Claim",
                "A member node no forged tick barred: lead a session that has no leader, or whose leader made no commit for two commit periods.",
                Op::Claim(town()),
                "",
            ),
            told(
                "Commit",
                "The leader: commit one period's log: the code the room's program runs now, the tick range, the state it starts from (its root must be the session's tip) and each tick that took inputs, with its root after. The log is kept as a blob; returns the commit's number.",
                Op::Commit(Log {
                    session: town(),
                    code: BlobId::Sha256([0; 32]),
                    from: 0,
                    to: 59,
                    snapshot: Vec::new(),
                    present: Vec::new(),
                    ticks: vec![Tick {
                        tick: 3,
                        inputs: vec![Input {
                            account: 21,
                            event: Event::Joined,
                        }],
                        root: Root([0; 32]),
                    }],
                }),
                "",
            ),
            told(
                "Release",
                "The leader: stop leading the session.",
                Op::Release(town()),
                "",
            ),
            told(
                "Settle",
                "Anyone: show that the tick at position of a commit runs from state to a root other than the one its node signed. The kernel replays it; a forged root voids that commit and the ones after it, to be committed again, and bars the node.",
                Op::Settle {
                    session: town(),
                    commit: 0,
                    position: 0,
                    state: Vec::new(),
                },
                "",
            ),
            told(
                "Unsigned",
                "Anyone: show that the input at input of a commit's tick at position carries a proof its key did not make. That commit and the ones after it are voided, to be committed again, that one with only who joined and left, and the node that first wrote the input is barred, never one that had to commit it again. A voided commit still to be committed again can be shown too.",
                Op::Unsigned {
                    session: town(),
                    commit: 0,
                    position: 0,
                    input: 0,
                },
                "",
            ),
            told(
                "Lift",
                "The validators' vote alone: let a barred node key lead sessions again.",
                Op::Lift { node: vec![0; 32] },
                "",
            ),
            told(
                "Fail",
                "The leader: stop leading a session it cannot run, saying why: the code it was to run, a reason word (code_missing, code_refused, commit_refused, history_missing, no_account, not_granted, not_started, too_large) and a sentence. Kept until the session is committed to or ends; any other member may still lead it.",
                Op::Fail {
                    session: town(),
                    code: BlobId::Sha256([0; 32]),
                    reason: "code_missing".into(),
                    detail: "this network names no such blob".into(),
                },
                "",
            ),
            told(
                "Checked",
                "A validator: say it disputes no commit of the session below commits. What more than two thirds of the validators say so of is settled for good, and its log and code are let go.",
                Op::Checked {
                    session: town(),
                    commits: 1,
                },
                "",
            ),
            told(
                "CarryOn",
                "The next page of what sessions' rows from earlier builds need. An upgrade starts it and sessions books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account.",
                Op::CarryOn,
                "",
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Session",
                "One session's row: its declaration, leader, tip and commit count, and in redo, for each run of voided commits, the one to be committed again next, the rest of its run after it; null if it was never declared. A row with a leader, not ended, is a room that is open, and a person goes into it. While nobody is in it its leader commits nothing, so tip, commits and since stand still however long that lasts: only a room with people in it owes a commit every commit_every blocks, and a leader that is gone from an empty one is replaced once somebody comes. With no leader, Failure says why. leader is the key of the node that leads it, as valset's Members lists it, which is not the key halo lists for the same computer: looked for among halo's nodes it is not found, and that says nothing of whether the node is up.",
                Query::Session(town()),
                "Session",
            ),
            told(
                "Commits",
                "Up to limit of a session's commits, from the one after after, each by its number.",
                Query::Commits {
                    session: town(),
                    after: None,
                    limit: 20,
                },
                "Commits",
            ),
            told(
                "Sessions",
                "Up to limit declared sessions with their rows, in session order, from the one after after. A row's leader is the key of the node that leads it, as valset's Members lists it, which is not the key halo lists for the same computer: looked for among halo's nodes it is not found, and that says nothing of whether the node is up. A room nobody is in rests: its commits, tip and since stand still, however long that lasts, which is no fault and says nothing of whether one can get in. Failure says of a session why no node leads it, and null where nothing went wrong.",
                Query::Sessions {
                    after: None,
                    limit: 20,
                },
                "Sessions",
            ),
            told(
                "Barred",
                "Up to limit of the node keys barred from leading sessions, in key order, from the one after after.",
                Query::Barred {
                    after: None,
                    limit: 20,
                },
                "Barred",
            ),
            told(
                "Failure",
                "Why nobody leads a session: the last node's failure to run the code its program runs now; null while a node leads it or none failed. Once no member has a turn left to lead it, declaring the session again has every member try it afresh; the room's program does so as someone sends its op that opens the room.",
                Query::Failure(town()),
                "Failure",
            ),
        ]
    }
}
