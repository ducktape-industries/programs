//! The `updates` program: whether changes sent together are scheduled together. Its ops end a bulk
//! and refuse where programs took only some of the bulk's changes, so core undoes them (README.md).
//! `offers.rs` is the apps this network could add: all of them, or those a search finds.
mod offers;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use program::Updates;
pub use updates_contract::*;

pub fn describe(op: &Op) -> describe::Description {
    let fields = match op {
        Op::Whole { changes } => {
            let block = |named: &Named| describe::Value::count(named.height);
            let changes = changes.iter();
            let fields = changes.map(|named| describe::field(&named.program, block(named)));
            fields.collect()
        }
        Op::WholeNow { changes, .. } => {
            let code = |brought: &Brought| describe::Value::Hash(brought.code.digest().to_vec());
            let changes = changes.iter();
            let fields = changes.map(|brought| describe::field(&brought.program, code(brought)));
            fields.collect()
        }
    };
    describe::Description {
        title: "Keep these changes together, or none of them".to_owned(),
        fields,
    }
}
