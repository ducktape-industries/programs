//! The `awaits` program: it opens a ticket for each call a parked frame waits on, and hands the
//! frame its answer when the called program resolves the ticket.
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
    };
    describe::Description { title, fields }
}
