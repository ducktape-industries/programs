//! The workspace extension's words: a tool call harness makes for an agent on a node and the agents a
//! node's owner lets call there. A call answers an http `Response` whole, or event-stream lines
//! (`alive` beats, then `ended` or `refused`) ending in an empty event-stream `Response`.
use abi::role::identity::AccountNumber;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::Deserialize;

pub use abi::role::egress::http::Response;
pub use halo_queue::{Answer, Delivery, End, Event, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "workspace";
pub const HARNESS: &str = "harness";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Deserialize,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Tool {
    Bash {
        command: String,
        #[serde(default)]
        background: bool,
    },
    Stop {
        id: u64,
    },
    Read {
        path: String,
        offset: Option<u64>,
        limit: Option<u64>,
        pages: Option<u32>,
    },
    Write {
        path: String,
        content: String,
    },
    Edit {
        path: String,
        old: String,
        new: String,
        all: Option<bool>,
    },
    Grep {
        pattern: String,
        path: Option<String>,
        glob: Option<String>,
        ignore_case: Option<bool>,
        output_mode: Option<String>,
        before: Option<u64>,
        after: Option<u64>,
        context: Option<u64>,
        multiline: Option<bool>,
    },
    Glob {
        pattern: String,
        path: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    pub tool: Tool,
    pub every: Option<u64>,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Tool calls harness makes for an agent on a node's workspace placement (bash, read, write, edit, grep, glob, stop), answered whole or streamed, for the active agents the node's owner manages and allows there."
)]
pub enum Op {
    #[tool_op(description = "From harness only, for an active agent the node's owner manages and allowed there: one tool call on that node, answered whole or as a stream of beats and its end, within its wait.", example = crate::examples::call)]
    Call {
        node: Vec<u8>,
        call: Call,
        delivery: Delivery,
        wait: Option<u64>,
    },
    #[tool_op(description = "The node's owner says which agents may call there; none lets no one.", example = crate::examples::allow)]
    Allow {
        node: Vec<u8>,
        agents: Vec<AccountNumber>,
    },
    #[tool_op(description = "The node a call was made on answers it whole.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer },
    #[tool_op(description = "The node a streamed call was made on sends its beats, delivered to harness in order.", example = crate::examples::events)]
    Events(Vec<Event>),
    #[tool_op(description = "The node a streamed call was made on ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End },
    #[tool_op(description = "workspace's own scheduled run alone: a call unanswered for its whole wait expires, refusing harness.", example = crate::examples::expire)]
    Expire { id: u64 },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
pub enum Query {
    #[tool_query(description = "The calls made on a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "A call still open, or null.", example = crate::examples::request)]
    Request { id: u64 },
    #[tool_query(description = "The agents a node's owner lets call there.", example = crate::examples::allowed)]
    Allowed { node: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Allowed(Vec<AccountNumber>),
}
