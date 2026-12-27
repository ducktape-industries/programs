//! The `sketch` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
mod address;
pub mod examples;
pub mod model;

pub use address::Address;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use model::*;
use store::labels::{Labels, LinkPreviews};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/sketch";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "A shared whiteboard for drawings, diagrams and annotations, for when an idea is easier drawn than written. A drawing someone names is found by its title in boards, and changes says who drew what on it. Sketch: a board of objects, strokes and anchored connections. A link names a board by its number, <board>, one change of it, <board>/change/<n>, or the objects someone chose to ask about, <board>/change/<n>/objects/<id>/<id>, as they stood at change n. Asked about such objects, read those and both ends of each connection among them with objects, under guards since n from the very first read on, then edit under the same guards, never a newer baseline: one that fails means someone changed what you were asked about, so say who changed what instead of writing over it. Make one edit of what was asked, never a new drawing in place of theirs, and answer with the <board>/change/<n> link of the change it made. Reverse a requested action by its specific change number."
)]
pub enum Op {
    #[tool_op(ends = at_once, description="Create a board, open to everyone on this network. Use a new request name per account and operation. Any account.",returns=Receipt,example=crate::examples::create)]
    Create { request: String, title: String },
    #[tool_op(ends = at_once, description="One atomic gesture. Add named shapes with area, or line/arrow with start and end. New refers to a name in this edit. Stroke points are relative to the area. Set writes a text, or anything that depends on what you read, over the board change you saw (since): words others wrote in that text after it stay in with yours, and any other field someone changed after it makes the edit stale. Put writes choices (color, size, layer, group, ends, area), Move where a shape stands and Title the board's name with no since: the later one stands. Specify guards for the other fields you used. Stale says who changed what and at which change: inspect it, don't overwrite. An edit that asks only for what already stands writes nothing and its receipt's change is 0. Any account.",returns=Receipt,example=crate::examples::edit)]
    Edit { request: String, edit: Edit },
    #[tool_op(ends = at_once, description="Undo this account's latest or specific active change, or redo the top undone change. A later conflicting write refuses the whole action. One already undone, or already redone, stays so: the receipt's change is 0. Any account, own actions only.",returns=Receipt,example=crate::examples::reverse)]
    Reverse {
        request: String,
        board: u64,
        action: Reversal,
    },
}

#[derive(
    Clone,
    Debug,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    program::Ask,
    program::Described,
)]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Board(Option<Head>))]
    #[tool_query(description="Board title, change and last object number plus this account's undo and redo targets. Null when missing.",example=crate::examples::board)]
    Board { board: u64, account: u64 },
    #[ask(Reply::Boards(PageResponse<crate::Board>))]
    #[tool_query(description="Boards made or edited by this account, newest activity by this account first. A read never changes this list. Boards lists everyone's.",example=crate::examples::mine)]
    Mine { account: u64, page: PageRequest },
    #[ask(Reply::Objects(PageResponse<Snapshot>))]
    #[tool_query(description="A page by number, word, group, incoming connections or change, or the drawing through the last object at open. Supply question guards even on first read. Fields empty checks the entire object. Life is always checked. Changed reads the after-images of that change.",example=crate::examples::objects)]
    Objects {
        board: u64,
        find: Find,
        guards: Vec<Guard>,
        ink: bool,
        page: PageRequest,
    },
    #[ask(Reply::Points(PageResponse<Point>))]
    #[tool_query(description="Immutable points of a pen stroke, in order.",example=crate::examples::points)]
    Points {
        board: u64,
        object: u64,
        page: PageRequest,
    },
    #[ask(Reply::Changes(PageResponse<Packet>))]
    #[tool_query(description="Committed actions after since through the specified head, oldest first for replay or newest first for history. Details includes affected objects and stroke data in the same stream; first is the offset within this change, collect through change.objects before applying.",example=crate::examples::changes)]
    Changes {
        board: u64,
        since: u64,
        through: u64,
        newest: bool,
        details: bool,
        page: PageRequest,
    },
    #[ask(Reply::Receipt(Option<crate::Receipt>))]
    #[tool_query(description="The committed result under this author's request name, or null when not observed.",example=crate::examples::receipt)]
    Receipt { account: u64, request: String },
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description="Board and change link titles.",example=crate::examples::labels)]
    LinkPreviews(store::labels::LinkPreviews),
    #[ask(Reply::Boards(PageResponse<crate::Board>))]
    #[tool_query(description="Every board of this network, whoever made it, newest made first: where to look for one by its title.",example=crate::examples::boards)]
    Boards { page: PageRequest },
    #[ask(Reply::Standing(Option<u64>))]
    #[tool_query(description="This account's newest edit of the board that still stands and is none of but, or null when it has none: what Specific can take back once later work overlaps the ones in but.",example=crate::examples::standing)]
    Standing {
        board: u64,
        account: u64,
        but: Vec<u64>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Board(Option<Head>),
    Boards(PageResponse<Board>),
    Objects(PageResponse<Snapshot>),
    Points(PageResponse<Point>),
    Changes(PageResponse<Packet>),
    Receipt(Option<Receipt>),
    LinkPreviews(Labels),
    Standing(Option<u64>),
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
