//! What sessions tells an agent of its ops and queries. Its `Op` and `Query` are the sessions
//! role's, so these markers carry each variant's words and a working value.
use ::program::tools::{Described, Tool, example};
use abi::session::{Declared, Event, Input, Log, Session, Tick};
use abi::{BlobId, Root};
use sessions_contract::{Op, Query};

pub const ENDS: &str = "\
    Declare at_once\nClaim at_once\nCommit at_once\nRelease at_once\nSettle at_once\n\
    Unsigned at_once\nLift at_once\nFail at_once\nChecked at_once\n\
    CarryOn at_once\nLetGo at_once\n";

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

fn stand_in() -> Session {
    Session {
        program: "ducktape-industries/sessions".into(),
        room: "lobby".into(),
    }
}

impl Described for Ops {
    const ABOUT: &'static str = "Fast live rooms, such as a game or a shared place people walk around in, which one of the network's computers runs beside the chain. Come here to see which are live (sessions) and why somebody can't get into one (session, then failure). The room's own program opens it, and opens it again where no computer runs it, each by an op of its own. There is no op to go in; people do that on the room's screen in the app. A room nobody is in stands still, which is no fault. Guide: ## Nobody gets into a room, ## A live room in a program of your own.";

    fn tools() -> Vec<Tool> {
        vec![
            told(
                "Declare",
                "Only a room's program sends it, as itself: open one of its rooms (tick length in microseconds, blocks between two commits, each above zero), or end it with null. Sent again it keeps the room as it stands. Where no computer runs the room and each has had its turn, it lets all of them try once more; before that it changes nothing.",
                Op::Declare {
                    room: "lobby".into(),
                    declared: Some(Declared {
                        tick_micros: 1000,
                        commit_every: 60,
                    }),
                },
                "",
            ),
            told(
                "Claim",
                "Only a computer of the network sends it, by its node key: run a room that no computer runs, or whose leader made no commit for two commit periods. Refused for a barred key and for a room that ended.",
                Op::Claim(stand_in()),
                "",
            ),
            told(
                "Commit",
                "Only the computer that runs the room sends it: one period's log, with the code the room's program runs now, the ticks from..=to, the state they start from (its root is the session's tip) and each tick that took inputs, with its root after. Returns the commit's number.",
                Op::Commit(Log {
                    session: stand_in(),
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
                "Only the computer that runs the room sends it: stop, so that any other may take it at once.",
                Op::Release(stand_in()),
                "",
            ),
            told(
                "Settle",
                "Anyone may show that a commit was forged: that its tick at position, run from state, comes to another root than its node signed. The kernel runs the tick again. If it was forged, that commit and those after it are voided, to be made again, and the node may run no room until the vote lifts that; if not, the op is refused.",
                Op::Settle {
                    session: stand_in(),
                    commit: 0,
                    position: 0,
                    state: Vec::new(),
                },
                "",
            ),
            told(
                "Unsigned",
                "Anyone may show that an input was made up: that the one at input of a commit's tick at position carries a proof its key did not make. That commit and those after it are voided, to be made again, that one with only who came and left. The node that first wrote the input may run no room until the vote lifts that, never one that had to repeat it.",
                Op::Unsigned {
                    session: stand_in(),
                    commit: 0,
                    position: 0,
                    input: 0,
                },
                "",
            ),
            told(
                "Lift",
                "The validators' vote alone: let a node that was barred for a forged tick or input run rooms again.",
                Op::Lift { node: vec![0; 32] },
                "",
            ),
            told(
                "Fail",
                "Only the computer that runs the room sends it: it can't, and says why: the code it was to run, a reason (code_missing, code_refused, commit_refused, history_missing, no_account, not_granted, not_started, too_large) and a sentence. Any other may still take the room. failure answers it until the next commit.",
                Op::Fail {
                    session: stand_in(),
                    code: BlobId::Sha256([0; 32]),
                    reason: "code_missing".into(),
                    detail: "this network names no such blob".into(),
                },
                "",
            ),
            told(
                "Checked",
                "Only a validator sends it: it disputes no commit of the session below commits. What more than two thirds of the validators say this of is settled for good, and its log and code are let go.",
                Op::Checked {
                    session: stand_in(),
                    commits: 1,
                },
                "",
            ),
            told(
                "CarryOn",
                "Nobody has to send it: the next page of what an upgrade began over older rows, which sessions books by itself. Any account.",
                Op::CarryOn,
                "",
            ),
            told(
                "LetGo",
                "Any account: let go of a room whose program was removed from this network, with its commits and the code they ran, which every computer of the network keeps until then. It takes up to 64 commits at a time, so send it until session answers null. Refused while the program runs. A program put up later under the same name then starts that room with an empty state, and its ticks go on where they were.",
                Op::LetGo(stand_in()),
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
                "One room, named by its program and its room; null if it was never opened. With a leader and not ended it is open, and people go in. An empty room stands still (tip, commits and since), however long, and that is no fault: only one with people in it owes a commit every commit_every blocks. Without a leader, failure says why. leader is a key of valset's members, and halo lists the same computer under another one, so not finding it there says nothing of the computer. redo names the voided commits still to be made again. The example names a stand-in: take the program and the room from sessions.",
                Query::Session(stand_in()),
                "Session",
            ),
            told(
                "Commits",
                "Up to limit of a room's commits, from the one after after, each with its number and how it stands. The example names a stand-in: take the program and the room from sessions.",
                Query::Commits {
                    session: stand_in(),
                    after: None,
                    limit: 20,
                },
                "Commits",
            ),
            told(
                "Sessions",
                "Every room that was ever opened on this network, up to limit after after, in the order of program and room, each as session answers it.",
                Query::Sessions {
                    after: None,
                    limit: 20,
                },
                "Sessions",
            ),
            told(
                "Barred",
                "Up to limit of the node keys that may run no room because one forged a tick or an input, from the one after after. The validators' vote lifts it (lift).",
                Query::Barred {
                    after: None,
                    limit: 20,
                },
                "Barred",
            ),
            told(
                "Failure",
                "Why no computer runs a room: the reason, a sentence and the code it was to run, as the last one that tried said it; null while one runs it, and while none has failed. Send the op that opens the room, of the room's own program, and every computer tries again once each has had its turn. The example names a stand-in: take the program and the room from sessions.",
                Query::Failure(stand_in()),
                "Failure",
            ),
        ]
    }
}
