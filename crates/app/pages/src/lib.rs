//! The `ducktape-industries/pages` program: each page as rows of blocks, every edit a small op on
//! one block id, and a text edit read at an older revision carried over what landed since.
mod examples;
pub mod order;
mod program;
mod rules;
mod state;
#[cfg(test)]
mod tests;
pub mod text;

pub use ::program::AccountNumber;
pub use program::Pages;
pub use store::{PageRequest, PageResponse};
pub use text::{Marked, Splice, Style};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/pages";

pub type PageId = u64;
pub type BlockId = u64;

pub const TITLE: BlockId = 0;

pub const KEPT_FOR_THE_FRAME_ANCHOR_WINDOW: u64 = 256;

/// Where a page lives and who edits it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Place {
    /// Everyone's pages: any account edits them.
    Shared,
    /// One account's own pages: only it edits them.
    Home(AccountNumber),
}

impl Place {
    pub fn key(&self) -> Option<AccountNumber> {
        match self {
            Place::Shared => None,
            Place::Home(account) => Some(*account),
        }
    }
}

/// What a block is.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Kind {
    /// The page's title, its block 0.
    Title,
    /// A paragraph.
    Paragraph,
    /// A heading of level one to six.
    Heading(u8),
    /// A bulleted list item.
    Bullet { indent: u8 },
    /// A numbered list item.
    Numbered { indent: u8, number: u32 },
    /// A to-do list item; `checked` on its block says whether it is done.
    Todo { indent: u8 },
    /// A quote.
    Quote,
    /// A callout of a kind, like NOTE.
    Callout(String),
    /// A toggle: its summary is its text, its blocks are its children.
    Toggle { open: bool },
    /// Code in a language.
    Code { lang: String },
    /// A thematic break.
    Divider,
    /// A table: its rows are its children, each column's alignment here.
    Table { aligns: Vec<String> },
    /// A table's row: its cells are its children.
    Row,
    /// A table's cell.
    Cell,
    /// An image.
    Image { url: String },
    /// Markdown kept as it is: HTML, front matter, definitions.
    Raw,
}

/// A page: where it lives, the page it is under, who made it, and how many edits it has had.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Page {
    pub id: PageId,
    pub place: Place,
    pub parent: Option<PageId>,
    pub by: AccountNumber,
    pub made: u64,
    pub seq: u64,
}

/// A block as it stands: its place among its siblings, what it is and says, and its revision.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Block {
    pub id: BlockId,
    pub parent: Option<BlockId>,
    pub pos: Vec<u8>,
    pub kind: Kind,
    pub text: String,
    pub marks: Vec<Marked>,
    pub checked: bool,
    pub rev: u64,
    pub by: AccountNumber,
}

/// One edit of one block.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum BlockEdit {
    /// A new block under `parent` (null: the top level), after sibling `after` (null: first).
    Insert {
        block: BlockId,
        parent: Option<BlockId>,
        after: Option<BlockId>,
        kind: Kind,
        text: String,
        marks: Vec<Marked>,
    },
    /// Splices of the block's text as it stood at `rev`, in UTF-8 bytes.
    EditText {
        block: BlockId,
        rev: u64,
        edits: Vec<Splice>,
    },
    /// A style set over, or cut from, bytes `start..end` of the text as it stood at `rev`.
    Mark {
        block: BlockId,
        rev: u64,
        start: u32,
        end: u32,
        style: Style,
        on: bool,
    },
    /// The block, with its children, under `parent` after its sibling `after`.
    Move {
        block: BlockId,
        parent: Option<BlockId>,
        after: Option<BlockId>,
    },
    /// The block and its children, gone.
    Remove { block: BlockId },
    /// What the block is.
    SetKind { block: BlockId, kind: Kind },
    /// Whether a to-do is done.
    SetChecked { block: BlockId, checked: bool },
}

/// How one edit left its block, as the feed tells it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Change {
    /// A new block.
    Inserted(Block),
    /// The text's splices as they were applied, making `rev`.
    Text {
        block: BlockId,
        rev: u64,
        edits: Vec<Splice>,
    },
    /// A style set or cut over bytes of the text as it stood at `rev`, which this made.
    Marked {
        block: BlockId,
        rev: u64,
        start: u32,
        end: u32,
        style: Style,
        on: bool,
    },
    /// The block's new place.
    Moved {
        block: BlockId,
        rev: u64,
        parent: Option<BlockId>,
        pos: Vec<u8>,
    },
    /// The block and its children, gone.
    Removed { block: BlockId },
    /// What the block is now.
    Kind {
        block: BlockId,
        rev: u64,
        kind: Kind,
    },
    /// Whether the to-do is done now.
    Checked {
        block: BlockId,
        rev: u64,
        checked: bool,
    },
}

/// One op's edits to a page as they landed: `tag` is the one the op carried.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Event {
    pub seq: u64,
    pub height: u64,
    pub by: AccountNumber,
    pub tag: u64,
    pub changes: Vec<Change>,
}

/// What landed on a page after a seq.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Since {
    /// The events after it, oldest first, and whether more follow.
    Events { events: Vec<Event>, more: bool },
    /// The feed no longer holds the event after it: read the page again from `seq`.
    Behind { seq: u64 },
}

/// A page in a listing, with its title.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Listed {
    pub page: Page,
    pub title: String,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Pages, each kept as rows of blocks: every edit is a small op on a block id, and a text edit read at an older revision is carried over what landed since, so two people edit one page without refusing each other."
)]
pub enum Op {
    #[tool_op(description = "Make a page with a client-chosen id, in a place (shared: any account edits it; home: only that account), under a page of the same place or at its top, titled by its block 0. A home page is made only by its account.", example = crate::examples::create_page)]
    CreatePage {
        page: PageId,
        place: Place,
        parent: Option<PageId>,
        title: String,
    },
    #[tool_op(description = "Apply edits to one page's blocks, in order and all or none: insert a block (a client-chosen id), splice its text (UTF-8 bytes, as of a revision: an older one is carried over the edits since, refused stale once the log has let one go), set or cut a style over its text, move it, remove it with its children, set its kind, check a to-do. tag is the caller's own, given back on the page's feed. Answers each edit's block revision after it. Anyone may edit a shared page; a home page only its account.", returns = Vec<u64>, example = crate::examples::edit)]
    Edit {
        page: PageId,
        tag: u64,
        edits: Vec<BlockEdit>,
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
    ::program::Ask,
    ::program::Described,
)]
#[ask(Pages)]
pub enum Query {
    #[ask(Reply::Page(Option<crate::Page>))]
    #[reads(state::PAGES)]
    #[tool_query(description = "One page: its place, parent, maker and the seq of its latest edit; null for none.", example = crate::examples::page)]
    Page { page: PageId },
    #[ask(Reply::Blocks(PageResponse<Block>))]
    #[reads(state::BLOCKS)]
    #[tool_query(description = "A page of one page's blocks in id order, each with its parent, position, kind, text, marks (mentions among them) and revision.", example = crate::examples::blocks)]
    Blocks { page: PageId, list: PageRequest },
    #[ask(Reply::Since(crate::Since))]
    #[reads(state::FEED)]
    #[tool_query(description = "What landed on a page after seq, at most limit events (20 when null), oldest first; behind when the feed has let the next one go, so the page is read again.", example = crate::examples::since)]
    Since {
        page: PageId,
        after: u64,
        limit: Option<u64>,
    },
    #[ask(Reply::Pages(PageResponse<Listed>))]
    #[reads(state::PLACED, state::PAGES, state::BLOCKS)]
    #[tool_query(description = "A page of the pages of a place in id order, each with the page it is under and its title.", example = crate::examples::placed)]
    Placed { place: Place, list: PageRequest },
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Page(Option<Page>),
    Blocks(PageResponse<Block>),
    Since(Since),
    Pages(PageResponse<Listed>),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let (title, fields) = match op {
        Op::CreatePage {
            page, place, title, ..
        } => {
            let place = match place {
                Place::Shared => Value::text("shared"),
                Place::Home(account) => Value::Account(*account),
            };
            (
                format!("Make page {title}"),
                vec![
                    field("page", Value::text(page.to_string())),
                    field("place", place),
                ],
            )
        }
        Op::Edit { page, edits, .. } => (
            format!("Edit {} blocks", edits.len()),
            vec![field("page", Value::text(page.to_string()))],
        ),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(describe::variants::<Op>(), ["CreatePage", "Edit"]);
}

#[test]
fn block_edit_variants_only_append() {
    assert_eq!(
        describe::variants::<BlockEdit>(),
        [
            "Insert",
            "EditText",
            "Mark",
            "Move",
            "Remove",
            "SetKind",
            "SetChecked"
        ]
    );
}

#[test]
fn change_variants_only_append() {
    assert_eq!(
        describe::variants::<Change>(),
        [
            "Inserted", "Text", "Marked", "Moved", "Removed", "Kind", "Checked"
        ]
    );
}
