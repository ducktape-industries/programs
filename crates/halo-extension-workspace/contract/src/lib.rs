//! The workspace extension's words: a tool call harness makes for an agent, on a node or routed by
//! the labels it wants of a machine, and the rights a node's owner gives each agent there. A call
//! answers an http `Response` whole (a routed one with its node), or event-stream lines.
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use serde::Deserialize;

pub use abi::role::halo::http::Response;
pub use halo_queue::{Answer, Delivery, End, Event, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "workspace";
pub const HARNESS: &str = "harness";
pub const SCREENSHOT: &str = "application/x-ducktape-screenshot";

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum Right {
    Shell,
    Screen,
    Input,
}

impl Right {
    pub fn grant(self) -> Capability {
        match self {
            Right::Shell => Capability::Shell,
            Right::Screen => Capability::Screen,
            Right::Input => Capability::Input,
        }
    }

    pub fn name(self) -> &'static str {
        self.grant().as_str()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Allowed {
    pub agent: AccountNumber,
    pub rights: Vec<Right>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Want {
    pub labels: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Answered {
    pub node: Vec<u8>,
    pub output: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Screenshot {
    pub blob: abi::BlobId,
    pub len: u64,
    pub width: u32,
    pub height: u32,
    pub display: String,
}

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
    Screenshot {
        longest: Option<u32>,
    },
    Move {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
    Click {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        button: Option<Button>,
        count: Option<u8>,
    },
    Drag {
        from: (u32, u32),
        to: (u32, u32),
        width: u32,
        height: u32,
        button: Option<Button>,
    },
    Scroll {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        dx: i32,
        dy: i32,
    },
    Type {
        text: String,
    },
    Key {
        keys: Vec<String>,
    },
}

impl Tool {
    pub fn right(&self) -> Right {
        match self {
            Tool::Screenshot { .. } => Right::Screen,
            Tool::Move { .. }
            | Tool::Click { .. }
            | Tool::Drag { .. }
            | Tool::Scroll { .. }
            | Tool::Type { .. }
            | Tool::Key { .. } => Right::Input,
            Tool::Bash { .. }
            | Tool::Stop { .. }
            | Tool::Read { .. }
            | Tool::Write { .. }
            | Tool::Edit { .. }
            | Tool::Grep { .. }
            | Tool::Glob { .. } => Right::Shell,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Call {
    pub tool: Tool,
    pub every: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Calling {
    pub agent: AccountNumber,
    pub call: Call,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Tool calls harness makes for an agent (bash, read, write, edit, grep, glob, stop; screenshot; move, click, drag, scroll, type, key) on a node's workspace placement: queued for a node whose placement's halo terms take the labels it wants and the agent, on a machine that grants its tool (shell, screen or input), to claim, or named to a node whose owner gave the agent that right there. Answered whole or streamed."
)]
pub enum Op {
    #[tool_op(description = "From harness only, for an agent the node's owner allowed there: one tool call on that node, answered whole or as a stream of beats and its end, within its wait.", example = crate::examples::call)]
    Call {
        node: Vec<u8>,
        call: Call,
        delivery: Delivery,
        wait: Option<u64>,
    },
    #[tool_op(description = "The node's owner says which agents may call there and with which rights: shell (bash, stop, read, write, edit, grep, glob), screen (screenshot), input (move, click, drag, scroll, type, key); none lets no one. An open call whose agent no longer holds its tool's right there fails.", example = crate::examples::allow)]
    Allow { node: Vec<u8>, agents: Vec<Allowed> },
    #[tool_op(description = "The node a call was made on answers it whole.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer },
    #[tool_op(description = "The node a streamed call was made on sends its beats, delivered to harness in order.", example = crate::examples::events)]
    Events(Vec<Event>),
    #[tool_op(description = "The node a streamed call was made on ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End },
    #[tool_op(description = "workspace's own scheduled run alone: a call unanswered for its whole wait expires, refusing harness.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "Anyone: moves at most limit nodes' allow lists kept in the old shape to rights, each agent on them keeping shell.", example = crate::examples::migrate)]
    Migrate { limit: u32 },
    #[tool_op(description = "Anyone, and Allow itself: fails each open call named to the node, a page at a time, whose agent no longer holds the right its tool needs there, and runs again for the next page.", example = crate::examples::withdraw)]
    Withdraw { node: Vec<u8>, page: PageRequest },
    #[tool_op(description = "From harness only: one tool call for the agent, queued until a placed node claims it whose workspace placement's halo terms carry every label the want names and take the agent, and whose placement holds the grant the tool needs (shell for bash, stop, read, write, edit, grep and glob; screen for screenshot; input for move, click, drag, scroll, type and key). Unclaimed for its whole wait, it expires; claimed, it is answered whole as that node and its answer, or as a stream of beats and its end, within its wait.", example = crate::examples::route)]
    Route {
        want: Want,
        call: Call,
        delivery: Delivery,
        wait: Option<u64>,
    },
    #[tool_op(description = "A placed node alone: claims a routed call still queued, when its workspace placement's halo terms carry every label the call wants and take its agent and its placement holds the grant the tool needs; the call is then that node's to answer within its wait.", example = crate::examples::claim)]
    Claim { id: u64 },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
pub enum Query {
    #[tool_query(description = "The calls made on a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "A call still open, or null.", example = crate::examples::request)]
    Request { id: u64 },
    #[tool_query(description = "The agents a node's owner lets call there, each with its rights.", example = crate::examples::allowed)]
    Allowed { node: Vec<u8> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Allowed(Vec<Allowed>),
}
