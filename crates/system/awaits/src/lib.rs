//! The `awaits` program: it opens a ticket for each call a parked frame waits on, and hands the
//! frame its answer when the called program resolves the ticket, and it brings the end of a call to
//! whoever asked for it.
mod held;
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use awaits_contract::*;
pub use program::Awaits;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let text = |n: u64| Value::Text(n.to_string());
    let (title, fields) = match op {
        Op::Resolve { ticket, answer } => (
            format!("Resolve · call {ticket}"),
            vec![field("answered", Value::Text(answer.is_ok().to_string()))],
        ),
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<Ticket>, open: &str| {
                bound.map_or_else(|| Value::Text(open.into()), text)
            };
            (
                "Migrate".to_owned(),
                vec![
                    field("height", text(*height)),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::Stopped { program } => (
            format!("Refuse what {program} still owes"),
            vec![field("program", Value::Text(program.clone()))],
        ),
        Op::Hold { call, to } => (
            format!("Ask for the end of call {}", call.ticket),
            vec![
                field("program", Value::Text(call.program.clone())),
                field(
                    "goes to",
                    Value::Text(
                        match to {
                            BringTo::Me(_) => "the asker",
                            BringTo::Work(_) => "work the asker owes an end of",
                        }
                        .into(),
                    ),
                ),
            ],
        ),
        Op::Later { ticket, about, .. } => (
            format!("The end of call {ticket} comes later"),
            about
                .iter()
                .map(|about| field("about", Value::Text(about.clone())))
                .collect(),
        ),
        Op::End { outcome, .. } => (
            outcome.said.clone(),
            vec![field("went", Value::Text(format!("{:?}", outcome.went)))],
        ),
        Op::Bring { end, .. } => (format!("Bring end {end} to who asked"), Vec::new()),
    };
    describe::Description { title, fields }
}
