//! The `access` program: who may write each key another program names, and who reads each name.
//! The kernel asks it before every op runs whether the op's actor may write; a node asks it which
//! names a reader may read. Types, rules and [`Access`] always build; `program` adds the exports.
mod program;
mod reads;
mod rules;
#[cfg(test)]
mod tests;

use ::program::ProgramId;

pub use access_contract::*;
pub use program::Access;
pub use store::{PageRequest, PageResponse};

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Set { program, key, list } => (
            format!("Write list · {program} {key}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("key", Value::text(key)),
                field("list", listed(list.as_ref())),
            ],
        ),
        Op::Move { program, from, to } => (
            format!("Move lists · {program} {from}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("from", Value::text(from)),
                field("to", Value::text(to)),
            ],
        ),
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<(ProgramId, String)>, open: &str| match bound {
                Some((program, key)) => Value::Text(format!("{program} {key}")),
                None => Value::Text(open.into()),
            };
            (
                "Migrate".into(),
                vec![
                    field("height", Value::Text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            )
        }
        Op::Index { limit } => (
            "Index".into(),
            vec![field("limit", Value::Text(limit.to_string()))],
        ),
        Op::SetReaders { program, policy } => (
            format!("Read list · {program}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("readers", readers(policy.as_ref())),
            ],
        ),
    };
    describe::Description { title, fields }
}

fn readers(policy: Option<&PolicyId>) -> describe::Value {
    match policy {
        Some(policy) => describe::Value::Text(format!("policy #{policy}")),
        None => describe::Value::text("anyone"),
    }
}

fn listed(list: Option<&Ownership>) -> describe::Value {
    use describe::Value;
    match list {
        None => Value::text("cleared"),
        Some(Ownership::Owner) => Value::text("its owner"),
        Some(Ownership::Anyone) => Value::text("anyone"),
        Some(Ownership::Listed(parties)) => Value::List(
            std::iter::once(Value::text("its owner"))
                .chain(parties.iter().map(|party| match party {
                    Party::Account(number) => Value::Account(*number),
                    Party::Program(program) => Value::Program(program.clone()),
                }))
                .collect(),
        ),
    }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["-", "Set", "Move", "Migrate", "Index", "SetReaders"]
    );
}
