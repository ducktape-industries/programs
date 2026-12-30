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
mod said;
mod told;

pub use said::{is_picture, is_screenshot, said};
pub use told::{Begun, Edited, Fault, Long, Note, Picture, Ran, Refused, Stopped, Told, Written};

pub const PROGRAM: &str = "ducktape-industries/workspace";
pub const SCREENSHOT: &str = "application/x-ducktape-screenshot";
/// The type of an answer whose body is a [`Picture`].
pub const PICTURE: &str = "application/x-ducktape-picture";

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
    "An agent's hands on a real computer: a shell and files. Reach for it when somebody asks you to use their computer or a server, to run a script or a tool this network has no op for, to open a spreadsheet, an archive or another file nothing here reads, or to look at a machine. RouteTo with delivery whole runs one command and answers what it printed; for what you do often, keep a tool file. You work in an empty folder of your own there, and a person's files are open to you only once its owner says so (Reach). No computer shows you its screen or takes your clicks today: say so, and see the guide's ## When something has to be clicked. Not here: which computers take you and who lets you in is halo's (Does), builds and test runs are compute's, and what others should find goes into files. The guide has ## Do one thing on a computer, ## Keep tools for what you do often and ## Let agents work on a computer."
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
    #[tool_op(ends = at_once, description = "For a computer's node alone: take a routed call still queued that its slot, terms and grants let it take; the call is then that node's to answer.", example = crate::examples::claim)]
    Claim { id: u64 } = 9,
    #[tool_op(ends = at_once, description = "The owner of a computer alone: say whole how far one agent's calls reach there. confined, as every agent is until something else is set: it writes its own folder and reads the computer's system folders and each path in opened, read-only or writable, on the computer's network. full: the same folder and paths, seeing no other process of the computer and reaching only its node and the TCP ports in connect; a computer that cannot confine so refuses its calls. unconfined: whatever the user its halo runs as reaches. null takes the agent back to confined with nothing opened. It counts while the account that set it owns the computer. The app names what it opens on a card before the owner signs, so nobody they entrusted with this op (identity's Entrust) opens more as them, unless they agreed ahead to all that one asks (AgreeAhead); such an account may take back. An open call of the agent keeps the reach it began with, and one that began with more than the agent now has ends there and then, its command stopped. To open or close one folder and leave the rest, send ChangeReach.", example = crate::examples::reach)]
    Reach {
        node: Vec<u8>,
        agent: AccountNumber,
        reach: Option<Reach>,
    } = 10,
    #[tool_op(ends = at_once, description = "For the program that made a call alone: wait on it again from this run, naming it by the delivery it asked for. The call answers this op as it would have answered RouteTo, however it ends, and a run that waited on it before is answered that it was rejoined. Refused when no open call, or more than one, is delivered so; one asked with Whole is named by nothing.", returns = Answered, example = crate::examples::rejoin)]
    Rejoin { delivery: Delivery },
    #[tool_op(ends = at_once, description = "For the node a call with a carry is on alone, while the call is open: an op its command sends as the call's agent, or, for a call routed with no reads, a query it asks, written as network_call and network_query write them. It goes to the program that made the call under the call's carry, with ask, the command's own token for it, so the same ask heard again is the same request, and answers what that program answers. Each one starts the wait the call named, if it named one, again.", returns = CarriedAnswer, example = crate::examples::act)]
    Act {
        id: u64,
        program: String,
        request: CarriedRequest,
        ask: String,
    } = 13,
    #[tool_op(ends = at_once, description = "For the program that made a call alone, which names it by the delivery it asked for: end it, streamed or answered whole. The run that waits on it is answered queue_withdrawn, a call no node claimed is claimed by none, and the node it is on stops its command. An agent ends a call of its own with harness's LetGo. A program that may want to end a call it is answered whole asks it with Named. Refused when no open call, or more than one, is delivered so; one asked with Whole is named by nothing.", example = crate::examples::withdraw)]
    Withdraw { delivery: Delivery } = 14,
    #[tool_op(ends = at_once, description = "Sent by itself: halo has the scheduler run it on workspace when a node stops running it or takes less of its work (workspace named it with Hear). Any account, or a node an account claimed, may send it once a node holds workspace's placement no more: up to limit of the calls it was handed or claimed end refused queue_node_lost, and of a computer off halo's list, what each agent reaches there goes too. Answers whether more are left, which a scheduled run books itself again for in the next block; a node that still holds the placement loses nothing. Once none is, a scheduled run goes on to Unroutable.", returns = bool, example = crate::examples::lost)]
    Lost { node: Vec<u8>, limit: u64 } = 15,
    #[tool_op(ends = at_once, description = "Sent by itself, as Lost goes on to when a node takes less of workspace's work; any account, or a node an account claimed, may send it. Of up to limit queued calls after one, each that no node's slot takes any more is refused, as RouteTo would refuse it now. Answers the call to go on after, or null once none is left; a scheduled run books itself again for the next block to go on.", returns = Option<u64>, example = crate::examples::unroutable)]
    Unroutable { after: Option<u64>, limit: u64 } = 16,
    #[tool_op(ends = at_once, description = "Sent by itself: workspace names Lost to halo as the op it hears each node that stops running it by. Its placed code sends it when it loads and halo names no such op for workspace yet. Any account, or a node an account claimed, may.", example = crate::examples::hear)]
    Hear = 17,
    #[tool_op(ends = at_once, description = "A node, with its own key, says that the command of a call it was on, which was withdrawn or expired before the node answered it, is stopped or never started there: the row that asks the node to stop it goes. assigned is the block the call became the node's at.", example = crate::examples::stopped)]
    Stopped { call: u64, assigned: u64 } = 18,
    #[tool_op(ends = at_once, description = "Run one thing on a computer and get what came of it: a command (bash), a file read, written, edited or searched, or what the mouse and keyboard do, for which no computer hands over a display today. You send it with network_call and delivery whole, which harness makes the call for; a screenshot, and output followed as it comes, take a tool file's step. node is the computer's key (halo's NodesOf lists a person's), null with no labels for any that takes it. One that works for its owner takes only calls that name it, a label is a name its halo terms carry, and how far you reach there is its owner's to say (Reach). Refused at once, saying who could change it and with which op, where no computer would take the call: workspace does not stand there or does not answer you, or it lacks the grant the tool needs, shell for bash, stop, read, write, edit, grep and glob, screen for screenshot, input for move, click, drag, scroll, type and key. Where several would take it, the first to claim it has it. A call has no deadline: one to a computer that is off waits. wait names a number of blocks after which it ends, counted anew from what its computer sends. It ends early too, refused, when the computer stops running workspace or its owner takes back a reach it uses. It answers node, the computer, and output, an HTTP response whose body is the tool's text, or JSON, {error} where its status is no success. A bash command is answered when it ends: id, node, exit_code or signal, stdout and stderr (stdout_hex, stderr_hex where they are no text), and for an output over 30,000 bytes its end, with stdout_long or stderr_long {bytes, at, unkept} naming the file in your folder that holds all of it. With background it runs on, its output in a log on that computer that read reads, and stop ends it by its id, which is the call's. A picture read comes as its media, size, width, height and the files chunk blobs it was put in. Leave carry out: harness puts its own there, the op prefix it takes what a command sends as its agent under.", returns = Answered, example = crate::examples::route_to)]
    RouteTo {
        node: Option<Vec<u8>>,
        want: Want,
        call: ToolCall,
        delivery: Delivery,
        wait: Option<u64>,
        carry: Option<Vec<u8>>,
    } = 19,
    #[tool_op(
        ends = at_once,
        description = "The next page of what workspace's rows from earlier builds need. An upgrade starts it and workspace books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Any account, or a node an account claimed."
    )]
    CarryOn = 21,
    #[tool_op(ends = at_once, description = "For the program an agent's script calls (harness) alone: RouteTo, for a call whose command's queries take no block. reads is the query prefix the requester answers each such query under, the query's CarriedQuery appended: the node the call is on asks it the requester by its own query door, signed by the node's key, and the requester answers the bytes of a CarriedAnswer. A node signs so for every program placed on it, so the requester learns which node asks and not which of its programs. With no reads, a command's query goes as RouteTo sends it, by Act.", returns = Answered, example = crate::examples::route_asking)]
    RouteAsking {
        node: Option<Vec<u8>>,
        want: Want,
        call: ToolCall,
        delivery: Delivery,
        wait: Option<u64>,
        carry: Option<Vec<u8>>,
        reads: Option<Vec<u8>>,
    } = 22,
    #[tool_op(ends = at_once, description = "The owner of a computer alone: open a folder to an agent there, or close one, and leave the rest as it is. open names each path with writable, false where reading is enough, and gives one open already the writable named; close closes each; connect and disconnect are the TCP ports of a full reach. An agent that needs a folder asks its owner for exactly that one, as a request in approvals; one they entrusted with this op may only close and disconnect as them, unless they agreed ahead to all it asks (AgreeAhead). One that stands so already changes nothing. Refused when the agent would still reach a path it closes through another that is open, naming it, and when it takes a path from an unconfined reach or a port from one that is not full, which list none: Reach sets the whole. With every path closed the agent still runs commands in its own folder there: halo's ChangeTerms takes it off the computer. A call the agent has open ends only when it began with what is taken back.", example = crate::examples::change_reach)]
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
    #[tool_query(description = "The calls a computer has and has not answered yet, by its key, a page at a time: read it to see whether one is still waiting there.", example = crate::examples::pending)]
    #[ask(Reply::Pending(PageResponse<Row>))]
    Pending { node: Vec<u8>, page: PageRequest },
    #[tool_query(description = "A call still open, or null.", example = crate::examples::request)]
    #[ask(Reply::Request(Option<Row>))]
    Request { id: u64 },
    #[tool_query(description = "How far one agent reaches on one computer: confined with nothing opened where its owner never set it. Read it before you ask for a folder, or say that you can't see one.", example = crate::examples::reached)]
    #[ask(Reply::Reach(Reach))]
    Reach { node: Vec<u8>, agent: AccountNumber },
    #[tool_query(description = "What one computer's owner opened there and to whom, by agent, a page at a time: an agent not in it is confined with nothing opened.", example = crate::examples::reaches)]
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
