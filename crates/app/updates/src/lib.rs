//! The `updates` program: whether changes sent together are scheduled together. Its op ends a bulk
//! and refuses where programs took only some of the bulk's changes, so core undoes them (README.md).
mod examples;
mod program;
mod rules;
#[cfg(test)]
mod tests;

pub use ::program::{BlobId, ProgramId};
pub use program::Updates;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/updates";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Named {
    pub height: u64,
    pub program: ProgramId,
    pub code: BlobId,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Makes several changes to what a network runs land together or not at all. Use it when you schedule or cancel more than one program or view in one $bulk: end the bulk with Whole. It keeps nothing of its own and asks programs what is scheduled. The Updates page, where each app's live code stands beside the code it can update to, comes with it."
)]
pub enum Op {
    #[tool_op(description = "Refuse unless every change named is scheduled for its block with its code, or none is. Put it last in a $bulk that schedules or cancels them: a validators' vote counts as a step even where programs refuses the change it passed, and this refusal makes core undo the whole bulk. Where every vote of the bulk is only counted so far none is scheduled, and it applies. Where one passes and another is still being counted it refuses, so vote together only for changes that hold the same votes. Writes nothing. Anyone.", example = crate::examples::whole)]
    Whole { changes: Vec<Named> },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Ask,
    ::program::Described,
)]
#[ask(Updates)]
pub enum Query {
    #[ask(Reply::Scheduled(Vec<Named>))]
    #[tool_query(description = "Which of the changes asked stand scheduled in programs, each for its block with its code, in the order asked.", example = crate::examples::scheduled)]
    Scheduled { changes: Vec<Named> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Scheduled(Vec<Named>),
}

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

#[test]
fn every_enum_only_appends() {
    assert_eq!(describe::variants::<Op>(), ["Whole"]);
    assert_eq!(describe::variants::<Query>(), ["Scheduled"]);
    assert_eq!(describe::variants::<Reply>(), ["Scheduled"]);
}
