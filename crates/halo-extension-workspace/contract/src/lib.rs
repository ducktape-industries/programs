//! The workspace extension's words: a tool call harness makes for an agent, routed by the labels it
//! wants of a machine, or to the node it names, and how far each agent's shell reaches on a node. A call
//! answers its node and an http `Response` whole, or streams what `told` names.
use abi::role::halo::Capability;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use identity_contract::AccountNumber;
use serde::Deserialize;

pub use abi::role::halo::http::Response;
pub use halo_queue::{Answer, Delivery, End, Event, Row, stream};
pub use store::{PageRequest, PageResponse};

mod examples;
mod told;

pub use told::{Begun, Edited, Fault, Long, Note, Ran, Refused, Stopped, Told, Written};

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
pub struct ToolCall {
    pub tool: Tool,
    pub every: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Calling {
    pub agent: AccountNumber,
    pub call: ToolCall,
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
pub struct CarriedQuery {
    pub call: u64,
    pub program: String,
    pub query: String,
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

impl Reach {
    pub fn includes(&self, other: &Reach) -> bool {
        match (self, other) {
            (Reach::Unconfined, _) => true,
            (
                Reach::Confined { opened },
                Reach::Confined { opened: theirs } | Reach::Full { opened: theirs, .. },
            ) => opens(opened, theirs),
            (
                Reach::Full { opened, connect },
                Reach::Full {
                    opened: theirs,
                    connect: ports,
                },
            ) => {
                let connects = ports.iter().all(|port| connect.contains(port));
                connects & opens(opened, theirs)
            }
            (Reach::Confined { .. } | Reach::Full { .. }, Reach::Unconfined)
            | (Reach::Full { .. }, Reach::Confined { .. }) => false,
        }
    }
}

fn opens(opened: &[Opened], theirs: &[Opened]) -> bool {
    theirs.iter().all(|other| {
        let covers = |open: &Opened| (open.path == other.path) & (open.writable | !other.writable);
        opened.iter().any(covers)
    })
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Reached {
    pub agent: AccountNumber,
    pub reach: Reach,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "How an agent uses a real computer: a shell, files, screenshots, mouse and keyboard on a node that offers them. Use it for work no program op does, such as running a script or inspecting a machine; builds and tests go to compute. It is also where the owner of a computer says which of its folders an agent may read or change (Reach), so a folder on someone's laptop is asked for here, not in files. An agent runs one thing on a computer with RouteTo, delivery whole, sent as any op is (network_call), and gets what it printed; for what it does often, and to see the screen, it keeps a tool file whose step names workspace, as harness's guide shows under `### Calling a workspace`. Tool calls harness makes for an agent (bash, read, write, edit, grep, glob, stop; screenshot; move, click, drag, scroll, type, key) on a node's workspace placement: handed at once to the node it names, or to the only node whose placement's halo terms take the labels it wants and the agent, on a machine that grants its tool (shell, screen or input), or queued for the first of several to claim. Files and commands live on the node they were made on, so work that goes on where an earlier call left off names that node. Answered whole or streamed, naming the node."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "The node a call was made on answers it whole.", example = crate::examples::answer)]
    Answer { id: u64, answer: Answer } = 2,
    #[tool_op(ends = at_once, description = "The node a streamed call was made on sends what it says before its end, delivered to harness in order.", example = crate::examples::events)]
    Events(Vec<Event>),
    #[tool_op(ends = at_once, description = "The node a streamed call was made on ends its stream after so many events, whole or cut short.", example = crate::examples::end)]
    End { id: u64, events: u64, end: End },
    #[tool_op(ends = at_once, description = "workspace's own scheduled run alone: a call whose caller named a wait and that is unanswered when it runs out expires, refusing harness.", example = crate::examples::expire)]
    Expire { id: u64 },
    #[tool_op(ends = at_once, description = "From the program the agent's script calls only (harness): one tool call for the agent, handed at once to the only placed node whose workspace placement's halo terms carry every label the want names and take the agent, and whose placement holds the grant the tool needs (shell for bash, stop, read, write, edit, grep and glob; screen for screenshot; input for move, click, drag, scroll, type and key). Where several nodes would take it, it is queued for the first of them to claim, so one that is off takes none. Refused at once when no placed node's slot would take it: none whose halo terms carry its labels and take the agent, on a machine that grants its tool. On a node, it is answered whole as that node and its answer, or as a stream and its end, however long it runs: it ends early only when harness withdraws it, when its node leaves workspace, when its node's owner takes back a reach it runs within, when its node's slot no longer takes it as the node comes to start it, or, while it is queued, when no slot takes it any more. wait names a number of blocks after which it ends instead, which what its node sends starts again (null: none), and call's every is no longer read. Whole, it answers Answered: the node and, in output, the borsh of an HTTP Response whose body is the tool's text (a long one's start, then where read goes on) or picture or JSON ({error} where its status is no success). Streamed, its events are text/event-stream lines, `ended` with the tool's JSON (bash: {id, node, log?, exit_code, signal?, stdout or stdout_hex, stderr or stderr_hex, and for an output longer than an answer says, of which only the end is there, stdout_long or stderr_long {bytes, at?, unkept?}: how long it was and the file in the agent's folder that holds all of it}) or `refused` {status, error}, and it answers a Response with no body. An agent sends RouteTo instead, which makes the same call and may name its node.", returns = Answered, example = crate::examples::route)]
    Route {
        want: Want,
        call: ToolCall,
        delivery: Delivery,
        wait: Option<u64>,
    } = 8,
    #[tool_op(ends = at_once, description = "A placed node alone: claims a routed call still queued, when its workspace placement's halo terms carry every label the call wants and take its agent and its placement holds the grant the tool needs; the call is then that node's to answer.", example = crate::examples::claim)]
    Claim { id: u64 },
    #[tool_op(ends = at_once, description = "A node's owner alone: how far an agent's shell reaches on that node. Confined, it writes only its own folder in the placement's and reads the computer's system folders and each path opened to it, read-only or writable, on the computer's network; full, it keeps that folder and those paths but runs as a compute run does, seeing no other process of the computer and reaching only its node and the TCP ports named in connect, and a node whose halo cannot confine fully refuses its calls; unconfined, it reaches what the halo's user reaches. None takes the agent back to confined with nothing opened, as an agent never set is. It counts while the account that set it owns the node. The agent's open calls on the node keep the reach they began with, and one that began with more than the agent now has ends there and then, its command stopped.", example = crate::examples::reach)]
    Reach {
        node: Vec<u8>,
        agent: AccountNumber,
        reach: Option<Reach>,
    } = 10,
    #[tool_op(ends = at_once, description = "The program that made a call waits on it again from this run, naming it by the delivery it asked for: the call answers this op as it would have answered Route, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so. A call answered whole is named only when it was asked with Named; one asked with Whole is named by nothing.", returns = Answered, example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery },
    #[tool_op(ends = at_once, description = "From the program the agent's script calls only (harness): Route, for a call whose command may send ops as the agent while the call is open. carry is the op prefix the requester takes each such op under, the op's Carried appended.", returns = Answered, example = crate::examples::route_carrying)]
    RouteCarrying {
        want: Want,
        call: ToolCall,
        delivery: Delivery,
        wait: Option<u64>,
        carry: Vec<u8>,
    } = 12,
    #[tool_op(ends = at_once, description = "The node a call routed with a carry is on, while the call is open: an op the call's command sends as the call's agent, or, for a call routed with no reads, a query it asks as the agent, written as network_call and network_query write them (a program and its op or query in JSON), handed to the program that made the call under the call's carry with ask, the command's own token for it, so the same ask heard again is the same request; it answers what that program answers. Each one starts the wait the call named, if it named one, again.", returns = CarriedAnswer, example = crate::examples::act)]
    Act {
        id: u64,
        program: String,
        request: CarriedRequest,
        ask: String,
    } = 13,
    #[tool_op(ends = at_once, description = "The program that made a call, streamed or answered whole, ends it, naming it by the delivery it asked for: the run that waits on it is answered queue_withdrawn, a call no node claimed is claimed by none, and the node it is on stops its command. A program that may want to end a call it is answered whole asks it with Named. Refused when no open call, or more than one, is delivered so; one asked with Whole is named by nothing.", example = crate::examples::withdraw)]
    Withdraw { delivery: Delivery } = 14,
    #[tool_op(ends = at_once, description = "halo has the scheduler run it on workspace when a node stops running it or takes less of its work (workspace named it with Hear), and anyone may send it, once a node holds workspace's placement no more: up to limit of the calls it was handed or claimed end refused queue_node_lost. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing. Once none is, a scheduled run goes on to Unroutable.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 15,
    #[tool_op(ends = at_once, description = "Anyone, and as Lost goes on to when halo says a node takes less of workspace's work: of up to limit queued calls after one, each that no node's slot takes any more is refused, as Route would refuse it now. Answers the call to go on after, or null once none is left; a scheduled run books itself again for the next block to go on.", returns = Option<u64>, example = crate::examples::unroutable)]
    Unroutable { after: Option<u64>, limit: u64 } = 16,
    #[tool_op(ends = at_once, description = "Anyone: workspace names Lost to halo as the op it hears each node that stops running it by. workspace's placed code sends it when it loads and halo names no such op for workspace yet.", example = crate::examples::hear)]
    Hear = 17,
    #[tool_op(ends = at_once, description = "A node, with its own key, says that the command of a call it was on, which was withdrawn or expired before the node answered it, is stopped or never started there: the row that asks the node to stop it goes. assigned is the block the call became the node's at.", example = crate::examples::stopped)]
    Stopped { call: u64, assigned: u64 } = 18,
    #[tool_op(ends = at_once, description = "One tool call on a computer for an agent, which sends it itself with delivery whole (network_call: harness makes the call for it), or harness for a tool: as Route makes it, and only for node where one is named (its key, as halo's NodesOf lists an owner's), which its labels and the agent's reach still bind; node null and no labels is any node that takes it. Refused unless the program the agent's script calls makes it. With a carry, a command it runs may send ops as the agent while the call is open, as RouteCarrying says, save one kept in the background. stop goes to the node its command runs on, whichever it names: its id is the command's call, as that command's answer or note says. A bash command is answered when it ends, naming its node; with background its output goes to a log on that node, which read reads, and on a stream it first says a note whose started names its id, node, pid and log.", returns = Answered, example = crate::examples::route_to)]
    RouteTo {
        node: Option<Vec<u8>>,
        want: Want,
        call: ToolCall,
        delivery: Delivery,
        wait: Option<u64>,
        carry: Option<Vec<u8>>,
    } = 19,
    #[tool_op(ends = at_once, description = "Anyone: up to limit of the reaches kept before workspace kept who set them become the nodes' present owners', and one of a node no account owns goes. Answers whether more are left.", returns = bool, example = crate::examples::migrate)]
    Migrate { limit: u64 } = 20,
    #[tool_op(
        ends = at_once,
        description = "The next page of what workspace's rows from earlier builds need. An upgrade starts it and workspace books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn = 21,
    #[tool_op(ends = at_once, description = "From the program the agent's script calls only (harness): RouteTo, for a call whose command's queries take no block. reads is the query prefix the requester answers each such query under, the query's CarriedQuery appended: the node the call is on asks it the requester by its own query door, signed by the node's key, and the requester answers the bytes of a CarriedAnswer. A node signs so for every program placed on it, so the requester learns which node asks and not which of its programs. With no reads, a command's query goes as RouteTo sends it, by Act.", returns = Answered, example = crate::examples::route_asking)]
    RouteAsking {
        node: Option<Vec<u8>>,
        want: Want,
        call: ToolCall,
        delivery: Delivery,
        wait: Option<u64>,
        carry: Option<Vec<u8>>,
        reads: Option<Vec<u8>>,
    } = 22,
    #[tool_op(ends = at_once, description = "A node's owner alone: change how far an agent's shell reaches on that node (Reach says how) path by path and port by port, and leave the rest as it is: open opens each path, or gives one open already the writable named, close closes each, connect and disconnect the TCP ports of a full reach. One that stands so already changes nothing, and neither does opening what the reach covers whole. Refused when the agent would still reach a path it closes, as it reaches /data/private through /data, naming the one open; and when it takes a path from an unconfined reach or a port from one that is not full, as neither lists them: Reach sets the whole. With every path closed the agent still runs commands in its own folder there: what takes it off the computer is halo's ChangeTerms, which takes it from the callers of workspace's slot there, the owner in its place where it is the only one. A call the agent has open ends only when it began with what is taken back.", example = crate::examples::change_reach)]
    ChangeReach {
        node: Vec<u8>,
        agent: AccountNumber,
        open: Vec<Opened>,
        close: Vec<String>,
        connect: Vec<u16>,
        disconnect: Vec<u16>,
    } = 23,
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    ::program::Described,
    ::program::Ask,
)]
#[ask(Contract)]
pub enum Query {
    #[tool_query(description = "The calls made on a node and not answered yet, a page at a time.", example = crate::examples::pending)]
    #[ask(Reply::Pending(PageResponse<Row>))]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "A call still open, or null.", example = crate::examples::request)]
    #[ask(Reply::Request(Option<Row>))]
    Request { id: u64 },
    #[tool_query(description = "How far an agent's shell reaches on a node: confined with nothing opened when its owner never set it.", example = crate::examples::reached)]
    #[ask(Reply::Reach(Reach))]
    Reach { node: Vec<u8>, agent: AccountNumber },
    #[tool_query(description = "Every reach a node's owner set there, by agent, a page at a time: an agent not in it is confined with nothing opened.", example = crate::examples::reaches)]
    #[ask(Reply::Reaches(PageResponse<Reached>))]
    Reaches { node: Vec<u8>, page: PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Pending(PageResponse<Row>),
    Request(Option<Row>),
    Reach(Reach),
    Reaches(PageResponse<Reached>),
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
