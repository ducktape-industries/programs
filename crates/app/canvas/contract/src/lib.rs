//! canvas's contract: what a view or another program links to draw on a canvas without its code.
mod examples;
mod model;
mod spot;

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use model::*;
use program::schema::Return;
use program::tools::Described;
use program::{BlobId, Interface};
pub use spot::*;
pub use store::{PageRequest, PageResponse};

pub const PROGRAM: &str = "ducktape-industries/canvas";

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, program::Described,
)]
#[tool_about(
    "Drawings of screens, the .grida files that people edit in the app's Canvas, changed the way they change them: you say what to do, a button under this card and 16 apart, and the editor places it, sizes it by its words, moves what stands below and answers what stands there now, with every word that is cut and everything that runs over an edge. Reach for it to draw a screen, to change one that somebody shows you, and to read one: look tells what a canvas holds in lines, frames first, with each node's id, place, size and words. Never write such a file yourself, whole or in part: whoever has it open would lose what they do meanwhile. Whoever has the canvas open sees each draw as it lands, so put a rough one down first, give them its link and go on while they watch. take_back takes one draw back and leaves what others did since. A board of boxes and arrows is sketch's, a picture mash's or image_generate's. Its guide has ## Change a screen, ## Draw a new screen, ## What there is to draw with, ## Take something back and ## Links."
)]
pub enum Op {
    #[tool_op(
        ends = at_once,
        description = "Change a canvas, or begin one where the path has no file yet. steps are done one after another, each on what the one before it left, and land as one edit or not at all: the refusal says which step couldn't be done and why. canvas is the files path, ending in .grida. frames names the screens the steps are for, by id or name as look answers them; the same steps are done in each, so a dark and a light one stay alike. Left out, the whole canvas. A node is named by its id, or by its name where only one node of those frames has it. add puts something new at a place, under a name of your own that nothing there has yet: a button, words, a box, one of Lucide's icons by its name, a shape as an SVG path says it, a picture from files, or a copy of what is drawn already, on this canvas or on another; change sets fields of what is there; move puts it elsewhere; remove takes it out with all inside it, and with close true what stood under it moves up; frame adds an empty screen under the others. A place is under, over, right_of or left_of another node, gap pixels apart, or within one, x and y from its upper left corner. Beside a text the gap counts from its words, not from the width set for it, so to keep a column place within its box at the column's x. Beside another node it makes room: what stood in the way moves on as far as it has to and keeps its distance, and the boxes around grow downwards. Within one it moves nothing. A hidden node cannot anchor a placement. Where a row or column controls placement, the step is refused if that layout overrides the requested position. A button and whatever you leave the look of open take the app's own look, its colours by whether the ground under it is dark, and set's kind gives a box and its words the colours of another of the app's buttons, so a primary one becomes an outline one in one step. A copy takes the colours of the ground it comes to, so a component made in the dark is right on a light screen, and a whole screen copied with dark false is its light one. said is a few words for whoever watches, such as a button under the card. The answer says in stands what the drawing holds now where you touched it, measured after it was laid out, and in faults what is wrong there now that was not before, empty where nothing is: read both, and mend a fault with another draw. edit is what take_back takes; it is null where nothing changed. link is the screen drawn in, from the program on: what you give a person is duck://<this network's id>/ with link after it. Where a list says who writes the canvas's folder, you and this program both have to be on it.",
        returns = Drawn,
        example = examples::draw
    )]
    Draw(Drawing),
    #[tool_op(
        ends = at_once,
        description = "Take one draw back, by its number (edit in its answer, or edits). What it added goes, what it removed comes back, and what it moved or changed is again as it was, except where someone changed that field, order or placement since. A later child of a removed box goes up one level or more to keep its place on the canvas. If that is impossible or the old parent can no longer take a child back, nothing changes. The answer says what stands there now. Refused where it was taken back already. Anyone who may write the canvas may.",
        returns = Drawn,
        example = examples::take_back
    )]
    TakeBack { edit: u64 },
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
    program::Described,
)]
#[tool_about("What a canvas holds, and what was drawn on it.")]
#[ask(Contract)]
pub enum Query {
    #[ask(Reply::Look(Stands))]
    #[tool_query(
        description = "What a canvas holds, a line each. Without node: its frames, which are its screens, each with its id, name, size and place on the canvas. With node (a frame's id or name, or any node's id): all inside it, indented under what holds it, each with its id, name, kind, size, place in its parent and words, and after them each word that is cut and each thing that runs past an edge. An id is what draw's steps name a node by. deep is how many levels down to go, all of them if left out. The answer is one page of lines. Give next as page.after with the same question for the rest; a cursor belongs to this version of the file.",
        example = examples::look
    )]
    Look {
        canvas: String,
        node: Option<String>,
        deep: Option<u32>,
        page: Option<PageRequest>,
    },
    #[ask(Reply::Edits(PageResponse<Edit>))]
    #[tool_query(
        description = "The newest draws on a canvas, the newest first: who asked for each and when, what they said it was, the ids of the nodes it touched, and whether it was taken back. What people do with their own hands in the app is not among them; files keeps who wrote the file last.",
        example = examples::edits
    )]
    Edits { canvas: String, page: PageRequest },
    #[ask(Reply::Work(Work))]
    #[tool_query(
        description = "The new file a draw or a take_back would keep, with nothing written. The op asks it of one of the network's computers, since no block reads what a file holds. Its answer is the whole file: an agent sends the op and reads look.",
        example = examples::work
    )]
    Work { asked: Asked },
    #[ask(Reply::Cover(Option<Vec<u8>>))]
    #[tool_query(
        description = "The screen a canvas is known by among others, which is the first on it that has the shape of one, as a small canvas of its own with the pictures it shows. Null where nothing stands on the canvas. Give the file id in on to refuse a screen from another version. The app draws its list of canvases by it. It is a file and no text: an agent reads look.",
        example = examples::cover
    )]
    Cover { canvas: String, on: Option<BlobId> },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Look(Stands),
    Edits(PageResponse<Edit>),
    Work(Work),
    Cover(Option<Vec<u8>>),
}

pub struct Contract;

impl Interface for Contract {
    const NAME: &'static str = PROGRAM;
    type Op = Op;
    type Query = Query;
    type Reply = Reply;
    const RETURNS: &'static [Return] = <Op as Described>::RETURNS;
}
