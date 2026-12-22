//! The `updates` program: whether changes sent together are scheduled together. Its op ends a bulk
//! and refuses where programs took only some of the bulk's changes, so core undoes them (README.md).
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use program::Updates;
pub use updates_contract::*;

pub fn describe(op: &Op) -> describe::Description {
    let Op::Whole { changes } = op;
    let fields = changes
        .iter()
        .map(|named| describe::field(&named.program, describe::Value::count(named.height)))
        .collect();
    describe::Description {
        title: "Keep these changes together, or none of them".to_owned(),
        fields,
    }
}
