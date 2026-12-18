//! Sketch: a numbered board of editable objects. A person and an agent submit the same actions.
mod edit;
mod examples;
mod history;
mod model;
mod read;
mod state;
#[cfg(test)]
mod tests;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use model::*;
use program::{Error, ExecCtx, MessageId, Outcome, Program, QueryCtx, tools::Tools};
use store::labels::{Labels, LinkPreviews};
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/sketch";
pub struct Sketch;

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "A shared whiteboard for drawings, diagrams and annotations, for when an idea is easier drawn than written. Sketch: a board of objects, strokes and anchored connections. Use objects to inspect a selection and its ends under the guards from the question, then edit with those guards, not a new baseline. Report the resulting board/change/number link. Never replace the drawing. Reverse a requested action by its specific change number."
)]
pub enum Op {
    #[tool_op(description="Create a board, open to everyone on this network. Use a new request name per account and operation. Any account.",returns=Receipt,example=crate::examples::create)]
    Create { request: String, title: String },
    #[tool_op(description="One atomic gesture. Add named shapes with area, or line/arrow with start and end. New refers to a name in this edit. Stroke points are relative to the area. Set checks the fields it writes; specify guards for the other fields you used. Since is the board change seen, not a global lock. Stale means inspect the conflict, not overwrite. Any account.",returns=Receipt,example=crate::examples::edit)]
    Edit { request: String, edit: Edit },
    #[tool_op(description="Undo this account's latest or specific active change, or redo the top undone change. A later conflicting write refuses the whole action. Any account, own actions only.",returns=Receipt,example=crate::examples::reverse)]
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
#[ask(Sketch)]
pub enum Query {
    #[ask(Reply::Board(Option<Head>))]
    #[reads(state::BOARDS, state::CURSORS)]
    #[tool_query(description="Board title, change and last object number plus this account's undo and redo targets. Null when missing.",example=crate::examples::board)]
    Board { board: u64, account: u64 },
    #[ask(Reply::Boards(PageResponse<crate::Board>))]
    #[reads(state::MINE, state::BOARDS)]
    #[tool_query(description="Boards made or edited by this account, newest activity by this account first. A read never changes this list.",example=crate::examples::mine)]
    Mine { account: u64, page: PageRequest },
    #[ask(Reply::Objects(PageResponse<Snapshot>))]
    #[reads(
        state::BOARDS,
        state::OBJECTS,
        state::VISIBLE,
        state::WORDS,
        state::GROUPS,
        state::ATTACHED,
        state::DELTAS,
        state::INK
    )]
    #[tool_query(description="A page by number, word, group, incoming connections or change, or the drawing through the last object at open. Supply question guards even on first read. Fields empty checks the entire object. Life is always checked. Changed reads the after-images of that change.",example=crate::examples::objects)]
    Objects {
        board: u64,
        find: Find,
        guards: Vec<Guard>,
        ink: bool,
        page: PageRequest,
    },
    #[ask(Reply::Points(PageResponse<Point>))]
    #[reads(state::INK)]
    #[tool_query(description="Immutable points of a pen stroke, in order.",example=crate::examples::points)]
    Points {
        board: u64,
        object: u64,
        page: PageRequest,
    },
    #[ask(Reply::Changes(PageResponse<Packet>))]
    #[reads(
        state::CHANGES,
        state::BOARDS,
        state::DELTAS,
        state::OBJECTS,
        state::INK
    )]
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
    #[reads(state::RECEIPTS)]
    #[tool_query(description="The committed result under this author's request name, or null when not observed.",example=crate::examples::receipt)]
    Receipt { account: u64, request: String },
    #[ask(Reply::LinkPreviews(Labels))]
    #[reads(state::BOARDS, state::CHANGES)]
    #[tool_query(description="Board and change link titles.",example=crate::examples::labels)]
    LinkPreviews(store::labels::LinkPreviews),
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
}

impl Program for Sketch {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const TABLES: &'static [program::schema::Table] = state::TABLES;
    fn tools() -> Tools {
        Tools::of::<Op, Query>()
    }
    fn init(_: &ExecCtx, _: &[u8]) -> Result<(), Error> {
        Ok(())
    }
    fn reply(_: &ExecCtx, _: &MessageId, _: &Outcome) -> Result<(), Error> {
        Ok(())
    }
    fn execute(ctx: &ExecCtx, op: Op) -> Result<(), Error> {
        edit::execute(ctx, op)
    }
    fn query(ctx: &QueryCtx, query: Query) -> Result<Reply, Error> {
        read::query(ctx, query)
    }
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::Create { title, .. } => (
            "Create a sketch".to_owned(),
            vec![field("title", Value::text(title.clone()))],
        ),
        Op::Edit { edit, .. } => (
            format!("Edit sketch {}", edit.board),
            vec![field("actions", Value::count(edit.actions.len() as u64))],
        ),
        Op::Reverse { board, action, .. } => (
            format!("Change sketch {board} history"),
            vec![field("action", Value::text(format!("{action:?}")))],
        ),
    };
    describe::Description { title, fields }
}

pub fn written(keys: &[Vec<u8>], board: u64) -> bool {
    let row = state::BOARDS.key(&board);
    keys.contains(&row)
}
