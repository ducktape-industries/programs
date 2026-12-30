//! The `access` program: who may write each key another program names, and who reads each name.
//! The kernel asks it before every op runs whether the op's actor may write; a node asks it which
//! names a reader may read.
mod judge;
mod kept;
mod program;
mod reads;
mod rules;
#[cfg(test)]
mod tests;
mod upgrade;

pub use access_contract::*;
pub use program::Access;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::SetList {
            program,
            key,
            to: Letting::Whole(list),
        }
        | Op::Set { program, key, list } => (
            format!("Write list · {program} {key}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("key", Value::text(key)),
                field("list", listed(list.as_ref())),
            ],
        ),
        Op::SetList {
            program,
            key,
            to: Letting::Amended { add, remove },
        }
        | Op::Amend {
            program,
            key,
            add,
            remove,
        } => (
            format!("Write list · {program} {key}"),
            vec![
                field("program", Value::Program(program.clone())),
                field("key", Value::text(key)),
                field("add", Value::List(add.iter().map(party).collect())),
                field("remove", Value::List(remove.iter().map(party).collect())),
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
        Op::CarryOn => (
            "Move access's older rows on by a page".to_owned(),
            Vec::new(),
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

fn party(party: &Party) -> describe::Value {
    match party {
        Party::Account(number) => describe::Value::Account(*number),
        Party::Program(program) => describe::Value::Program(program.clone()),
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
                .chain(parties.iter().map(party))
                .collect(),
        ),
    }
}
