//! What awaits tells an agent of its ops and queries. Its `Op` meets the awaits role's at each tag
//! and its `Query` is the role's, so markers carry each variant's words and a working value of it.
use ::program::tools::{Described, Tool, example};

use crate::{Op, Query};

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
    const ABOUT: &'static str = "Kernel bookkeeping that lets one program await another's answer. Agents rarely touch it; read a ticket to see why a call is still waiting. The calls parked frames wait on: the kernel opens a ticket for each call a frame awaits, the called program resolves it with its answer, which resumes the frame, and the kernel closes what is left when the frame finishes.";

    fn tools() -> Vec<Tool> {
        vec![
            op(
                "Resolve",
                "From the ticket's target only: answer a call, with the bytes it returns or a refusal; the ticket closes and its frame resumes with the answer. A ticket that is not open is let be.",
                Op::Resolve {
                    ticket: 7,
                    answer: Ok(Vec::new()),
                },
            ),
            op(
                "Migrate",
                "Rewrite the program ids awaits stores by the programs role's Renames at height: each open ticket's caller and target, so a renamed target still resolves what it owes, over the tickets first..=last (null: from the first, or to the last). Anyone: it reads the renames from the programs role, never from its sender, so running it again changes nothing.",
                Op::Migrate {
                    height: 300_000,
                    first: None,
                    last: None,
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
        ]
    }
}
