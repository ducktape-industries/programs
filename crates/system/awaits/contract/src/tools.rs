//! What awaits tells an agent of its ops and queries. Its `Op` meets the awaits role's at each tag
//! and its `Query` is the role's, so markers carry each variant's words and a working value of it.
use ::program::tools::{Described, Tool, example};

use crate::{AwaitedCall, BringTo, Op, Query, WorkEnd};

pub const ENDS: &str = "Resolve at_once\nStopped at_once\nHold at_once\n\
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
    const ABOUT: &'static str = "What a call between programs that has not come back is waiting for. {\"owed\": {\"target\": \"ducktape-industries/egress\", \"after\": null, \"limit\": 20}} lists the calls a program has not answered, and held_from the work it goes on with after its answer. You seldom need it: to wait for something yourself, have a task await its link, and what your own calls started comes back to you through harness. A program you write says here that its answer is not the end yet, and later how it ended. Guide: ## See what a call waits for, ## Answer later from a program of your own.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Resolve",
                "Only the program a ticket's call went to sends it, through the kernel: the answer, with the bytes it returns or a refusal. The ticket closes and the caller's frame goes on with it. Where the caller has finished it changes nothing. Sent while the call is still being made, before its caller waits, it fails that frame: return the answer instead.",
                Op::Resolve {
                    ticket: 7,
                    answer: Ok(Vec::new()),
                },
            ),
            op(
                "Stopped",
                "Nobody has to send it: programs does as a program is taken away. Every call that program still owes is refused, a page at a time, and each caller hears that it stopped. Refused for a program that runs. Any account.",
                Op::Stopped {
                    program: "ducktape-industries/egress".into(),
                },
            ),
            op(
                "Hold",
                "Only a program sends it: bring me the end of this call. Sent just before the call, in the run that makes it, or by any program that learns of a call still open. The end goes to an op of the sender's own, whose start it gives here and whose last field awaits adds (a CallBrought: the call and what came), or to work the sender owes an end of itself, which then ends the same way. A call whose first answer is its end brings nothing, since the caller has it, unless the caller's run was gone by then.",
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
                "Only the program that was called sends it, in the run that answers: this answer is not the end. The work goes on under a name of that program's own, which end names; several calls may wait on one piece of work. about is the work's duck:// address without the network, for whoever shows it. A call nobody asked the end of is let be.",
                Op::Later {
                    ticket: 7,
                    work: b"merge 2400".to_vec(),
                    about: Some("@ducktape-industries/forge/programs/change/2400".into()),
                },
            ),
            op(
                "End",
                "Only the program that said later sends it: the work it named is over, and how it went, in one sentence any reader can show. Every call that waits on it is brought this a block later, each in a run of its own. Work nobody waits on is let be.",
                Op::End {
                    work: b"merge 2400".to_vec(),
                    outcome: WorkEnd::done("change 2400 merged into main")
                        .at("@ducktape-industries/forge/programs/change/2400".to_owned()),
                },
            ),
            op(
                "Bring",
                "Hand an end that came to the next program that asked for it. awaits books it by itself; send it to try again where a holder refused it (held names the end, holders the refusal). Any account.",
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
                "One open call by its ticket: who called, the program that owes the answer (target) and the height it was made at; null once it is over, or for a ticket never opened.",
                Query::Ticket { ticket: 7 },
                "Ticket",
            ),
            query(
                "Owed",
                "The calls a program has not answered yet, the oldest first, after a ticket and at most limit of them.",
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
                "The calls a program has answered or not whose end it still owes, the oldest first, after a ticket and at most limit of them, each with the address of the work where it gave one.",
                Query::HeldFrom {
                    target: "ducktape-industries/forge".into(),
                    after: None,
                    limit: 20,
                },
                "HeldList",
            ),
            query(
                "Holders",
                "Who asked for the end of a call, where it goes, and why one did not take it, after a holder's number and at most limit of them.",
                Query::Holders {
                    ticket: 7,
                    after: None,
                    limit: 20,
                },
                "Holders",
            ),
            query(
                "Waited",
                "For a program that tells its caller another way as well: whether a call still waits for the end of work it goes on with, by the name it gave it.",
                Query::Waited {
                    target: "ducktape-industries/forge".into(),
                    work: vec![7],
                },
                "Waited",
            ),
        ]
    }
}
