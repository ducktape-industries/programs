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

/// A change by what it puts under a name, for a sender who cannot know its block yet.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Brought {
    pub program: ProgramId,
    pub code: BlobId,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Carries the Software page, where anyone reads what this network runs beside the newest version of it, from the core of its nodes to each app, and starts the one vote that brings what is new, adds an app or takes a change back. An agent does the same with programs ScheduleTogether, asked of the validators by valset Ask. WholeNow closes the votes of a network from before those two; Whole and Scheduled are kept for pages that still send a set of changes as one $bulk. The program keeps nothing of its own and asks programs what is scheduled."
)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Kept for pages that send their changes as one $bulk; programs ScheduleTogether, sent by the validators' vote, takes several changes in one op and is the one to ask for. Refuse unless every change named is scheduled for its block with its code, or none is. Put it last in a $bulk that schedules or cancels them: a validators' vote counts as a step even where programs refuses the change it passed, and this refusal makes core undo the whole bulk. Where every vote of the bulk is only counted so far none is scheduled, and it applies. Where one passes and another is still being counted it refuses, so vote together only for changes that hold the same votes. It refuses too where one of them waits already for another block, naming who scheduled it and for which: programs takes the very same change sent again as done and leaves it at the block it was first given. Writes nothing. Any account.", example = crate::examples::whole)]
    Whole { changes: Vec<Named> },
    #[tool_op(ends = at_once, description = "What Whole does for votes that schedule each change some blocks after the one that passes it (programs ScheduleOverIn), whose block nobody can name before. For a network whose valset or programs is from before Ask and ScheduleTogether; anywhere else ask for one ScheduleTogether. Put it last in a $bulk that votes for each change: it refuses unless all of them are scheduled for one block, and core then undoes the whole bulk. Say passes where the sender's votes pass every one, and it refuses too where none is scheduled, since programs then refused them all; without it none scheduled is fine, as the votes are still being counted. Writes nothing. Any account.", example = crate::examples::whole_now)]
    WholeNow { changes: Vec<Brought>, passes: bool },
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
    assert_eq!(describe::variants::<Op>(), ["Whole", "WholeNow"]);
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
