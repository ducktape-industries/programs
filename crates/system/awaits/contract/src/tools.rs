//! What awaits tells an agent of its ops and queries. Its `Op` meets the awaits role's at each tag
//! and its `Query` is the role's, so markers carry each variant's words and a working value of it.
use ::program::tools::{Described, Tool, example, of_role};

use crate::{Op, Query};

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
            of_role::<awaits_role::Op>("Resolve"),
            of_role::<awaits_role::Op>("Stopped"),
            of_role::<awaits_role::Op>("Hold"),
            of_role::<awaits_role::Op>("Later"),
            of_role::<awaits_role::Op>("End"),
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
                "One open call by its ticket: who called, the program that owes the answer (target) and the height it was made at; null once it is over, or for a ticket never opened. waiting says more of it.",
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
                "One call whose end somebody asked for: who called whom, the height it was made at, whether its caller's run waits on the first answer, and in later, once the called program said so, the work it goes on as, its address and the number of its end; null for a call that is over or that nobody asked the end of.",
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
                "Whether a call still waits for the end of work a program goes on with, by the name it gave it. waiting says which.",
                Query::Waited {
                    target: "ducktape-industries/forge".into(),
                    work: vec![7],
                },
                "Waited",
            ),
            of_role::<awaits_role::Query>("Waiting"),
        ]
    }
}
