//! The `activity` program: the frames each account acted in, newest first, and how many it sent
//! each program, as the kernel tells its hooks. Every frame, and every frame by signing key, is the
//! node's to list (`chain.blocks`, `/v1/activity`); views list what an account did from here.
mod kept;
mod program;
mod rules;
#[cfg(test)]
mod tests;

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
        Op::Index { limit } => describe::Description {
            title: "Index".into(),
            fields: vec![field("limit", Value::Text(limit.to_string()))],
        },
    }
}
