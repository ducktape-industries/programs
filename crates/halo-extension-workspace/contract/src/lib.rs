//! The workspace extension's words: a tool call harness makes for an agent, routed by the labels it
//! wants of a machine to a node that takes it, and how far each agent's shell reaches on
//! a node. A call answers its node and an http `Response` whole, or event-stream lines.
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use serde::Deserialize;

pub use abi::role::halo::http::Response;
pub use halo_queue::{Answer, Delivery, End, Event, Row};
pub use store::{PageRequest, PageResponse};

mod examples;

pub const PROGRAM: &str = "ducktape-industries/workspace";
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
    pub fn grant(&self) -> Capability {
        match self {
            Tool::Screenshot { .. } => Capability::Screen,
            Tool::Move { .. }
            | Tool::Click { .. }
            | Tool::Drag { .. }
            | Tool::Scroll { .. }
            | Tool::Type { .. }
            | Tool::Key { .. } => Capability::Input,
            Tool::Bash { .. }
            | Tool::Stop { .. }
            | Tool::Read { .. }
            | Tool::Write { .. }
            | Tool::Edit { .. }
            | Tool::Grep { .. }
            | Tool::Glob { .. } => Capability::Shell,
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

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Carried {
    pub call: u64,
    pub agent: AccountNumber,
    pub program: String,
    pub request: CarriedRequest,
    pub ask: String,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CarriedRequest {
    Op(String),
    Query(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum CarriedAnswer {
    Answered(String),
    Refused(String),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Opened {
    pub path: String,
    pub writable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reach {
    Confined {
        opened: Vec<Opened>,
    },
    Unconfined,
    Full {
        opened: Vec<Opened>,
        connect: Vec<u16>,
    },
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How an agent uses a real computer: a shell, files, screenshots, mouse and keyboard on a node that offers them. Use it for work no program op does, such as running a script or inspecting a machine; builds and tests go to compute. Tool calls harness makes for an agent (bash, read, write, edit, grep, glob, stop; screenshot; move, click, drag, scroll, type, key) on a node's workspace placement: handed at once to the only node whose placement's halo terms take the labels it wants and the agent, on a machine that grants its tool (shell, screen or input), or queued for the first of several to claim. Answered whole or streamed."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "The node a call was made on answers it whole.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer } = 2,
    #[tool_op(description = "The node a streamed call was made on sends its beats, delivered to harness in order.", example = crate::examples::events)]
    Events(Vec<Event>),
    #[tool_op(description = "The node a streamed call was made on ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End },
    #[tool_op(description = "workspace's own scheduled run alone: a call unanswered for its whole wait expires, refusing harness.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(description = "From the program the agent's script calls only (harness): one tool call for the agent, handed at once to the only placed node whose workspace placement's halo terms carry every label the want names and take the agent, and whose placement holds the grant the tool needs (shell for bash, stop, read, write, edit, grep and glob; screen for screenshot; input for move, click, drag, scroll, type and key). Where several nodes would take it, it is queued for the first of them to claim, so one that is off takes none. Refused at once when no placed node's slot would take it: none whose halo terms carry its labels and take the agent, on a machine that grants its tool. Unclaimed for its whole wait, it expires; on a node, it is answered whole as that node and its answer, or as a stream of beats and its end, within its wait, which each beat and each Act starts again.", example = crate::examples::route)]
    Route {
        want: Want,
        call: Call,
        delivery: Delivery,
        wait: Option<u64>,
    } = 8,
    #[tool_op(description = "A placed node alone: claims a routed call still queued, when its workspace placement's halo terms carry every label the call wants and take its agent and its placement holds the grant the tool needs; the call is then that node's to answer within its wait.", example = crate::examples::claim)]
    Claim { id: u64 },
    #[tool_op(description = "A node's owner alone: how far an agent's shell reaches on that node. Confined, it writes only its own folder in the placement's and reads the computer's system folders and each path opened to it, read-only or writable, on the computer's network; full, it keeps that folder and those paths but runs as a compute run does, seeing no other process of the computer and reaching only its node and the TCP ports named in connect, and a node whose halo cannot confine fully refuses its calls; unconfined, it reaches what the halo's user reaches. None takes the agent back to confined with nothing opened, as an agent never set is.", example = crate::examples::reach)]
    Reach {
        node: Vec<u8>,
        agent: AccountNumber,
        reach: Option<Reach>,
    } = 10,
    #[tool_op(description = "The program that made a call waits on it again from this run, naming it by the delivery it asked for: the call answers this op as it would have answered Route, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so; a call delivered whole is named by no delivery.", example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery },
    #[tool_op(description = "From the program the agent's script calls only (harness): Route, for a call whose command may send ops as the agent while the call is open. carry is the op prefix the requester takes each such op under, the op's Carried appended.", example = crate::examples::route_carrying)]
    RouteCarrying {
        want: Want,
        call: Call,
        delivery: Delivery,
        wait: Option<u64>,
        carry: Vec<u8>,
    } = 12,
    #[tool_op(description = "The node a call routed with a carry is on, while the call is open: an op the call's command sends as the call's agent, or a query it asks as the agent, written as network_call and network_query write them (a program and its op or query in JSON), handed to the program that made the call under the call's carry with ask, the command's own token for it, so the same ask heard again is the same request; it answers what that program answers. Each one starts the call's wait again.", example = crate::examples::act)]
    Act {
        id: u64,
        program: String,
        request: CarriedRequest,
        ask: String,
    } = 13,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
pub enum Query {
    #[tool_query(description = "The calls made on a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "A call still open, or null.", example = crate::examples::request)]
    Request { id: u64 },
    #[tool_query(description = "How far an agent's shell reaches on a node: confined with nothing opened when its owner never set it.", example = crate::examples::reached)]
    Reach { node: Vec<u8>, agent: AccountNumber },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Reach(Reach),
}

pub struct Contract;

impl ::program::Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
}
