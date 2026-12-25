//! What awaits tells an agent of its ops and queries. Its `Op` meets the awaits role's at each tag
//! and its `Query` is the role's, so markers carry each variant's words and a working value of it.
use ::program::tools::{Described, Tool, example};

use crate::{AwaitedCall, BringTo, Op, Query, WorkEnd};

pub const ENDS: &str = "Resolve at_once\nMigrate at_once\nStopped at_once\nHold at_once\n\
                        Later at_once\nEnd at_once\nBring at_once\n";

pub struct Ops;

pub struct Queries;

fn op(variant: &'static str, description: &'static str, value: Op) -> Tool {
    Tool {
        variant,
        description,
        example: Some(example(value)),
        reply: "",
        deprecated: None,
    }
}

fn query(
    variant: &'static str,
    description: &'static str,
    value: Query,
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

impl Described for Ops {
    const ABOUT: &'static str = "Kernel bookkeeping that lets one program await another's answer. Agents rarely touch it; read a ticket to see why a call is still waiting. The calls parked frames wait on: the kernel opens a ticket for each call a frame awaits, the called program resolves it with its answer, which resumes the frame, a program that stops has what it owed refused for it, and the kernel closes what is left when the frame finishes. A call's first answer may not be its end: the caller asks for the end just before it calls (Hold), the called program says that the end comes later (Later) and gives it when the work is over (End), and awaits brings it to everyone who asked.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Resolve",
                "From the ticket's target only: answer a call, with the bytes it returns or a refusal; the ticket closes and its frame resumes with the answer. A ticket whose frame already finished is let be; one resolved while the call is still being made, before its frame waits, fails that frame, saying so: the target returns that answer instead.",
                Op::Resolve {
                    ticket: 7,
                    answer: Ok(Vec::new()),
                },
            ),
            op(
                "Migrate",
                "Refused: awaits follows each program rename as the programs role lands it. An open ticket's caller and target are read as the ids they run under now, and a renamed target resolves what it owed, so there is nothing to migrate.",
                Op::Migrate {
                    height: 300_000,
                    first: None,
                    last: None,
                },
            ),
            op(
                "Stopped",
                "Refuse every call a program that no longer runs still owes, a page of them at a time, the rest booked with the scheduler: each caller's frame resumes hearing that the program stopped while it owed the answer. programs sends it as a removal lands. Anyone: whether the program runs is read from the programs role, never from the sender, and one that runs is refused.",
                Op::Stopped {
                    program: "ducktape-industries/egress".into(),
                },
            ),
            op(
                "Hold",
                "From a program: bring me the end of this call. Sent just before the call runs, in the run that makes it, or by any program that learns of a call that is still open. The end goes to an op of the sender's own, whose start it gives here and whose last field awaits adds (a CallBrought: the call and what came), or to work the sender owes an end of itself, which then ends the same way. A call whose first answer is its end leaves nothing: the caller has it. If the caller's run is gone before the first answer, that answer is brought the same way.",
                Op::Hold {
                    call: AwaitedCall {
                        program: "ducktape-industries/forge".into(),
                        ticket: 7,
                    },
                    to: BringTo::Work(b"publish 12".to_vec()),
                },
            ),
            op(
                "Later",
                "From the program that was called, in the run that answers: this answer is not the end. The work goes on under a name of the program's own, which End names; several calls may wait on one piece of work. about is the duck:// address of the work, for whoever shows it. A call nobody asked the end of is let be.",
                Op::Later {
                    ticket: 7,
                    work: b"merge 2400".to_vec(),
                    about: Some("@ducktape-industries/forge/programs/change/2400".into()),
                },
            ),
            op(
                "End",
                "From the program that said Later: the work it named is over, and how it went, in one sentence any reader can show. Every call that waits on it is brought this a block later, each holder in a run of its own, so a holder that fails on it undoes nothing here. Work nobody waits on is let be.",
                Op::End {
                    work: b"merge 2400".to_vec(),
                    outcome: WorkEnd::done("change 2400 merged into main")
                        .at("@ducktape-industries/forge/programs/change/2400".to_owned()),
                },
            ),
            op(
                "Bring",
                "Hand what came of a call to the next program that asked for it; awaits books it itself, one holder a run. Anyone, to try again where a holder refused it: Held names the end, Holders the refusal.",
                Op::Bring {
                    end: 3,
                    after: None,
                },
            ),
        ]
    }
}

impl Described for Queries {
    fn tools() -> Vec<Tool> {
        vec![
            query(
                "Ticket",
                "One open ticket: its frame, the program that called, the target that owes the answer and the height it opened at; null once closed, or for a ticket never opened.",
                Query::Ticket { ticket: 7 },
                "Ticket",
            ),
            query(
                "Owed",
                "The open tickets target owes, in ticket order, after a ticket and at most limit of them: what a program that answers calls reads to find its work.",
                Query::Owed {
                    target: "ducktape-industries/egress".into(),
                    after: None,
                    limit: 20,
                },
                "Tickets",
            ),
            query(
                "Held",
                "One call whose end somebody asked for: who called whom, the height it was made at, whether its caller's run waits on the first answer, and in later, once the called program said so, the work it goes on as and its address; null for a call that is over or that nobody asked the end of.",
                Query::Held { ticket: 7 },
                "Held",
            ),
            query(
                "HeldFrom",
                "The held calls a program still owes an end of, in ticket order, after a ticket and at most limit of them.",
                Query::HeldFrom {
                    target: "ducktape-industries/forge".into(),
                    after: None,
                    limit: 20,
                },
                "HeldList",
            ),
            query(
                "Holders",
                "Who asked for the end of a held call, where it goes, and why one did not take it, after a holder's number and at most limit of them.",
                Query::Holders {
                    ticket: 7,
                    after: None,
                    limit: 20,
                },
                "Holders",
            ),
            query(
                "Waited",
                "Whether a call still waits for the end of work a program goes on with, by the name that program gave it: a program that also tells the caller another way reads it to say each end once.",
                Query::Waited {
                    target: "ducktape-industries/forge".into(),
                    work: vec![7],
                },
                "Waited",
            ),
        ]
    }
}
