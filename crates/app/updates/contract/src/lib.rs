//! The `updates` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod examples;

pub use ::program::{BlobId, ProgramId};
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
    "Makes several changes to what a network runs be scheduled together or not at all; each then lands once its own code is ready and what it was scheduled to land after (programs' ScheduleAfter) has landed. Use it when you schedule or cancel more than one program or view: Whole ends the $bulk they go in, or the one request of approvals an agent asks a person for them in. It keeps nothing of its own and asks programs what is scheduled. The Apps page, where a person adds each app, updates it and takes a change back before it lands, comes with it."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Refuse unless every change named is scheduled for its block with its code, or none is. Put it last in a $bulk that schedules or cancels them. An agent's network_call sends one op and no $bulk: ask a person for the changes and this, last, as one request of approvals (ask_from, target ops), which goes as one $bulk once they approve, at heights far enough ahead that they are still 60 blocks off by then. A validators' vote counts as a step even where programs refuses the change it passed, and this refusal makes core undo the whole bulk. Where every vote of the bulk is only counted so far none is scheduled, and it applies. Where one passes and another is still being counted it refuses, so vote together only for changes that hold the same votes. It refuses too where one of them waits already for another block, naming who scheduled it and for which: programs takes the very same change sent again as done and leaves it at the block it was first given. Writes nothing. Anyone.", example = crate::examples::whole)]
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
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Scheduled(Vec<Named>))]
    #[tool_query(description = "Which of the changes asked stand scheduled in programs, each for its block with its code, in the order asked.", example = crate::examples::scheduled)]
    Scheduled { changes: Vec<Named> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Scheduled(Vec<Named>),
}

#[test]
fn every_enum_only_appends() {
    assert_eq!(describe::variants::<Op>(), ["Whole"]);
    assert_eq!(describe::variants::<Query>(), ["Scheduled"]);
    assert_eq!(describe::variants::<Reply>(), ["Scheduled"]);
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [::program::schema::Return] =
        <Op as ::program::tools::Described>::RETURNS;
}
