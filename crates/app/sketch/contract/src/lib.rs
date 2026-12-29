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
    "A shared board to draw on: boxes, notes, words, pen strokes, and arrows that stay joined to what they connect. For how something runs, a plan being argued over, or whatever is easier to see than to read, once people will move things about and add to it; a diagram they only look at is less work as a mermaid block in a message. Use it too when somebody links a board and asks about it. Everyone on the network sees and edits every board, no board can be private or deleted, and none holds a picture (pages does) or comments: people talk about one in a room, with its link. boards finds one by its title, objects reads what is drawn, create makes a board, and edit draws on it. Somebody who chose objects on a board and asks for a change wants those changed where they stand, never a new drawing beside them. Its guide shows each with the JSON to send: ## Read a board, ## Draw a diagram, ## Change what somebody chose, ## Take an edit back, ## Links."
)]
pub enum Op {
    #[tool_op(ends = at_once, description="Make an empty board. It answers the number that its link ends in. Look through boards first: a board can be renamed (title in an edit) and never deleted. It goes last at the top level of the workspace, seen by everyone at once, until you file it with hierarchy. request is a name you make up for this one op and have used on no board before, such as order-flow-1: an op sent twice under one name is done once, the second is refused, and receipt answers what the first did. Any account.",returns=Receipt,example=crate::examples::create)]
    Create { request: String, title: String },
    #[tool_op(ends = at_once, description="Draw on a board. All of actions lands as one change or none of it does, and the answer names that change (0 where everything asked for stood already) and the number of each object added. add makes an object under a name of your own: a line or an arrow with a start and an end, any other kind with an area, a stroke also with its points, counted from the area's upper left corner. x grows to the right and y downward; words wrap in their area, and what doesn't fit is cut off. An end is {\"bound\": {\"target\": {\"object\": 1}, \"side\": \"right\"}} and then follows that object when it moves ({\"new\": \"<name>\"} for one this same edit adds; never a line or a stroke), or {\"free\": {\"x\": 0, \"y\": 0}}. put writes looks, places and ends, move a place alone, title the board's name: of two such edits the later stands. set writes a text, or a value that depends on what you read, and since is the board's change you read it at: words somebody added to that text meanwhile stay in beside yours, while any other field it writes refuses the edit if it was changed after since. delete takes an object away and is refused where anything of it changed after since. An object stands in one action an edit. guards name whatever else your edit relies on, as in objects. A refusal says who changed what: tell that to whoever asked you, and don't send the edit over it at a newer since. rename is an older title. request is a new name each time, as in create. Any account, on any board.",returns=Receipt,example=crate::examples::edit)]
    Edit { request: String, edit: Edit },
    #[tool_op(ends = at_once, description="Take back an edit of your own, or bring back one you took back. Nobody can do that to another account's: change the values with an edit instead. specific takes the number the edit answered; latest and redo take the one you expect to be next, which board answers as the cursor's undo and redo. It is a new change, and it is refused whole where the same thing was changed since, or a line was joined to what would go. The answer's change is 0 where it stood so already. request is a new name, as in create. Any account.",returns=Receipt,example=crate::examples::reverse)]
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
    #[tool_query(description="One board: its title, its newest change (change: what since and through are counted by) and its highest object number (last: what the find drawing takes), and as cursor the edits of account that reverse would take back or bring back next. Null where there is no such board.",example=crate::examples::board)]
    Board { board: u64, account: u64 },
    #[ask(Reply::Boards(PageResponse<crate::Board>))]
    #[tool_query(description="The boards an account made or changed, the one it changed last first. boards lists everyone's.",example=crate::examples::mine)]
    Mine { account: u64, page: PageRequest },
    #[ask(Reply::Objects(PageResponse<Snapshot>))]
    #[tool_query(description="What is drawn on a board, by find: {\"drawing\": {\"through\": 5}} for all of it, 5 being last as board answers it; {\"objects\": [1, 2]} by number, deleted ones too (their life is false); {\"word\": \"bake\"} for the ones with that word in their text, whole between spaces and in any case; {\"group\": \"<name>\"}; {\"attached\": 1} for the lines that end at object 1; {\"changed\": 4} for what change 4 touched, as it left it. Each object comes as cells, one a field, with the change that wrote it last as version. detached gives the last place of a deleted object that a line still points to, and ink true adds the points of pen strokes. guards refuse the read, saying who changed what, once a field they name (or any, where fields is empty) was changed after since, or the object was deleted: pass them where somebody asks about a board as it stood at one change, and the same ones to edit.",example=crate::examples::objects)]
    Objects {
        board: u64,
        find: Find,
        guards: Vec<Guard>,
        ink: bool,
        page: PageRequest,
    },
    #[ask(Reply::Points(PageResponse<Point>))]
    #[tool_query(description="The points of one pen stroke in the order they were drawn, counted from the upper left corner of its area and stretched to fill it. Refused for any other kind.",example=crate::examples::points)]
    Points {
        board: u64,
        object: u64,
        page: PageRequest,
    },
    #[ask(Reply::Changes(PageResponse<Packet>))]
    #[tool_query(description="What happened on a board after change since, up to through, which is at most its newest change: who made each change, whether it was an edit or took one back, and how many objects it touched. newest true gives the latest first. details true adds the objects as each change left them, and a change that touched many comes in several parts, first saying at which object a part begins.",example=crate::examples::changes)]
    Changes {
        board: u64,
        since: u64,
        through: u64,
        newest: bool,
        details: bool,
        page: PageRequest,
    },
    #[ask(Reply::Receipt(Option<crate::Receipt>))]
    #[tool_query(description="What an account's op under a request name did: the board, its change, and the numbers of what it added. Null while no such op has landed. Read it when you got no answer to an op, before you send that op again under the same name.",example=crate::examples::receipt)]
    Receipt { account: u64, request: String },
    #[ask(Reply::LinkPreviews(Labels))]
    #[tool_query(description="What a link to a board is labelled with: the title, and the change or how many objects it names. A path is the parts of the link after the program's name. Null where there is no such board or change. One a page unless page gives a limit.",example=crate::examples::labels)]
    LinkPreviews(store::labels::LinkPreviews),
    #[ask(Reply::Boards(PageResponse<crate::Board>))]
    #[tool_query(description="Every board of this network, whoever made it, newest made first. Nothing searches their titles by words: to find one that somebody names, read on until next is null.",example=crate::examples::boards)]
    Boards { page: PageRequest },
    #[ask(Reply::Standing(Option<u64>))]
    #[tool_query(description="An account's newest edit of a board that is not taken back and is none of but, or null. Ask it when others drew over your newest edit, with that one in but: it answers which edit before it reverse can try.",example=crate::examples::standing)]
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
