//! The `activity` program: the frames each account acted in, newest first, and how many it sent
//! each program and each day, as the kernel tells its hooks. Every frame, by signing key too, is
//! the node's to list (`chain.blocks`, `/v1/activity`); views list what an account did from here.
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;
mod upgrade;

use ::program::{AccountNumber, ProgramId};
pub use activity_contract::*;
pub use program::Activity;

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    match op {
        Op::Migrate {
            height,
            first,
            last,
        } => {
            let bound = |bound: &Option<(AccountNumber, ProgramId)>, open: &str| match bound {
                Some((account, program)) => Value::Text(format!("{account} {program}")),
                None => Value::Text(open.into()),
            };
            describe::Description {
                title: "Migrate".into(),
                fields: vec![
                    field("height", Value::Text(height.to_string())),
                    field("first", bound(first, "the first")),
                    field("last", bound(last, "the last")),
                ],
            }
        }
        Op::CarryOn => describe::Description {
            title: "Move activity's older rows on by a page".into(),
            fields: Vec::new(),
        },
        Op::Index { limit } => describe::Description {
            title: "Index".into(),
            fields: vec![field("limit", Value::Text(limit.to_string()))],
        },
        Op::CountDays { limit } => describe::Description {
            title: "Count days".into(),
            fields: vec![field("limit", Value::Text(limit.to_string()))],
        },
    }
}
