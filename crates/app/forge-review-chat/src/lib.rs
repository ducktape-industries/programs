//! The `forge-review-chat` program: it hears forge's change events (forge `Watch`) and posts each
//! as one notice in the chat room the network's rules map the change's source branch to.
mod examples;
mod program;
mod rooms;
mod rules;
mod state;
#[cfg(test)]
mod tests;

pub use program::ForgeReviewChat;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/forge-review-chat";

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rule {
    pub branch: String,
    pub room: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Mirror {
    pub repo: String,
    pub n: u64,
    pub room: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Posts forge's change events into chat rooms: a change whose source branch a rule matches as it opens has its opening, reviews, each check that ends on its commits, leaving a merge queue, merge and close each told as one notice in the room the rule names, while chat holds that room open to post. The change's conversation stays in its own forge room."
)]
pub enum Op {
    #[tool_op(
        description = "From forge only: one change event it tells its watchers.",
        example = crate::examples::watched
    )]
    Watched(forge::Watched),
    #[tool_op(
        description = "Set the network's rules, tried in order: a change opened from refs/heads/<name> is mirrored into the room of the first rule whose branch matches the start of name, where {} in branch matches one or more characters other than / (the longest run the rest of the pattern follows) and fills {} in room. The first write claims the rules as its writer's, and their ownership policy decides every later write.",
        example = crate::examples::set_rules
    )]
    SetRules { rules: Vec<Rule> },
    #[tool_op(
        description = "Set whose commit statuses are told: a status that passed, failed or errored on a mirrored change's commit is told in its room only when one of these reported it (a network's CI, such as actions' account). Empty, the default, tells none. It writes the rules row again as it stands, so only whom the rules' ownership policy admits sets it.",
        example = crate::examples::set_reporters
    )]
    SetReporters {
        reporters: Vec<::program::Principal>,
    },
    #[tool_op(
        description = "Any account: fill in the changes each room was mirrored before RoomChanges kept them, from the commits a status on which is told there, limit of them a block, booking the next page with the scheduler until every one is read. Once done it does nothing.",
        example = crate::examples::index_rooms
    )]
    IndexRooms { limit: u64 },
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
#[ask(ForgeReviewChat)]
pub enum Query {
    #[ask(Reply::Rules(Vec<Rule>))]
    #[tool_query(
        description = "The network's rules, in the order they are tried.",
        example = crate::examples::rules
    )]
    Rules,
    #[ask(Reply::Room(Option<String>))]
    #[tool_query(
        description = "The room change n of repo is mirrored into, or null: not opened under a rule, or merged or closed since.",
        example = crate::examples::room
    )]
    Room { repo: String, n: u64 },
    #[ask(Reply::Mirrored(store::PageResponse<Mirror>))]
    #[tool_query(
        description = "A page of every open change mirrored into a room, by repository then number, each with its room.",
        example = crate::examples::mirrored
    )]
    Mirrored { page: store::PageRequest },
    #[ask(Reply::Reporters(Vec<::program::Principal>))]
    #[tool_query(
        description = "Whose commit statuses are told in a mirrored change's room.",
        example = crate::examples::reporters
    )]
    Reporters,
    #[ask(Reply::RoomChanges(store::PageResponse<Mirror>))]
    #[tool_query(
        description = "A page of every change mirrored into any of rooms, open, merged or closed, by room then repository then number: what a room's changes are read from.",
        example = crate::examples::room_changes
    )]
    RoomChanges {
        rooms: Vec<String>,
        page: store::PageRequest,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Rules(Vec<Rule>),
    Room(Option<String>),
    Mirrored(store::PageResponse<Mirror>),
    Reporters(Vec<::program::Principal>),
    RoomChanges(store::PageResponse<Mirror>),
}

pub fn watching() -> Vec<u8> {
    vec![0]
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Watched(_) => ("Hear a change event from forge".to_owned(), Vec::new()),
        Op::SetRules { rules } if rules.is_empty() => {
            ("Mirror no change into chat".to_owned(), Vec::new())
        }
        Op::SetRules { rules } => (
            "Set where changes are mirrored in chat".to_owned(),
            vec![field(
                "rules",
                Value::List(
                    rules
                        .iter()
                        .map(|rule| Value::text(format!("{} to {}", rule.branch, rule.room)))
                        .collect(),
                ),
            )],
        ),
        Op::SetReporters { reporters } if reporters.is_empty() => {
            ("Tell no commit status in chat".to_owned(), Vec::new())
        }
        Op::SetReporters { reporters } => (
            "Set whose commit statuses are told in chat".to_owned(),
            vec![field(
                "reporters",
                Value::List(
                    reporters
                        .iter()
                        .map(|reporter| Value::text(format!("{reporter:?}")))
                        .collect(),
                ),
            )],
        ),
        Op::IndexRooms { limit } => (
            "Fill in the changes each room was mirrored".to_owned(),
            vec![field("a block", Value::text(limit.to_string()))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        ["Watched", "SetRules", "SetReporters", "IndexRooms"]
    );
}

#[test]
fn query_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        ["Rules", "Room", "Mirrored", "Reporters", "RoomChanges"]
    );
}
