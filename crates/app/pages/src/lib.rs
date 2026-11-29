//! The `ducktape-industries/pages` program: each page as rows of blocks, every edit a small op on
//! one block id, and a text edit read at an older revision carried over what landed since.
mod examples;
mod history;
mod notes;
pub mod order;
mod program;
mod rules;
mod seen;
mod state;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_history;
#[cfg(test)]
mod tests_labels;
#[cfg(test)]
mod tests_tree;
pub mod text;
mod tree;

pub use ::program::AccountNumber;
pub use notes::{Previous, Told, mentioned_in_order, said_to, thread_key, told_of_note};
pub use program::Pages;
pub use store::{PageRequest, PageResponse};
pub use text::{Marked, Splice, Style};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub const PROGRAM: &str = "ducktape-industries/pages";

pub mod attributed {
    pub const ANSWER: &str = "answer";
    pub const FOLLOW: &str = "follow";
}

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

pub type Hash = [u8; 32];

/// A block's whole contents as history keeps them: every field of a block but id, rev and by.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Shape {
    pub parent: Option<BlockId>,
    pub pos: Vec<u8>,
    pub kind: Kind,
    pub text: String,
    pub marks: Vec<Marked>,
    pub checked: bool,
}

impl Shape {
    pub fn of(block: &Block) -> Shape {
        Shape {
            parent: block.parent,
            pos: block.pos.clone(),
            kind: block.kind.clone(),
            text: block.text.clone(),
            marks: block.marks.clone(),
            checked: block.checked,
        }
    }
}

pub fn shape_hash(shape: &Shape) -> Hash {
    use sha2::Digest;
    sha2::Sha256::digest(abi::encode(shape)).into()
}

/// A block as a run opened on it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Before {
    /// Not there yet: the run made it.
    New,
    /// Its shape, by hash.
    Shape(Hash),
}

/// A block as a run left it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum After {
    /// The run is still open: the block reads as it stands.
    Open,
    /// The block was removed.
    Removed,
    /// Its shape, by hash.
    Shape(Hash),
}

/// Whether a run's author is still editing its blocks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum RunState {
    /// Its author's edits still extend it.
    Open,
    /// Its author moved on, someone else edited one of its blocks, or the page was frozen.
    Closed,
}

/// One author's run of edits over a set of blocks, from seq to seq, each block before and after.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Run {
    pub run: u64,
    pub by: AccountNumber,
    pub from_seq: u64,
    pub to_seq: u64,
    pub height: u64,
    pub state: RunState,
    pub blocks: Vec<(BlockId, Before, After)>,
}

/// One run's part in one block: its author, the seq it opened at, the seq of its last edit to the
/// block, whether it is open, and the block before and after it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct BlockRun {
    pub run: u64,
    pub by: AccountNumber,
    pub from_seq: u64,
    pub to_seq: u64,
    pub height: u64,
    pub state: RunState,
    pub before: Before,
    pub after: After,
}

/// An account that edited a block: the seq of its last edit to the block and the run it was in.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Author {
    pub block: BlockId,
    pub by: AccountNumber,
    pub to_seq: u64,
    pub run: u64,
}

/// A block someone is editing now: the author whose open run of edits holds it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Editor {
    pub block: BlockId,
    pub by: AccountNumber,
}

/// A frozen version of a page: its number, the page seq it froze at, who froze it and its note.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Version {
    pub n: u64,
    pub seq: u64,
    pub by: AccountNumber,
    pub height: u64,
    pub note: String,
    pub marks: Vec<Marked>,
}

/// One block of a frozen version and its shape's hash.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FrozenBlock {
    pub block: BlockId,
    pub hash: Hash,
}

/// A shape asked for by its hash; null for a hash pages keeps none under.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct KeptShape {
    pub hash: Hash,
    pub shape: Option<Shape>,
}

/// A comment thread on one block: who opened it and how many notes it holds.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Thread {
    pub thread: u64,
    pub block: BlockId,
    pub by: AccountNumber,
    pub height: u64,
    pub notes: u64,
}

/// One note of a thread, its text and marks as a block's (a mention is `<@N>`), and its block's time once notes kept it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Note {
    pub n: u64,
    pub by: AccountNumber,
    pub height: u64,
    pub time: Option<u64>,
    pub text: String,
    pub marks: Vec<Marked>,
}

/// A thread with whether it is resolved and its opening note.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Threaded {
    pub thread: Thread,
    pub resolved: bool,
    pub opening: Note,
}

/// A page edited past an account's read cursor, with its title and the seq the cursor is at.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Unread {
    pub page: Page,
    pub title: String,
    pub seen: u64,
}

#[derive(
    Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema, ::program::Described,
)]
#[tool_about(
    "Pages, each kept as rows of blocks: every edit is a small op on a block id, and a text edit read at an older revision is carried over what landed since, so two people edit one page without refusing each other. Each page keeps its history as runs of one author's edits over blocks and frozen versions, read cursors, and comment threads on blocks."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(description = "Make a page with a client-chosen id, in a place (shared: any account edits it; home: only that account), under a page of the same place or at its top, titled by its block 0. A home page is made only by its account.", example = crate::examples::create_page)]
    CreatePage {
        page: PageId,
        place: Place,
        parent: Option<PageId>,
        title: String,
    },
    #[tool_op(description = "Apply edits to one page's blocks, in order and all or none: insert a block (a client-chosen id), splice its text (UTF-8 bytes, as of a revision: an older one is carried over the edits since, refused stale once the log has let one go), set or cut a style over its text, move it, remove it with its children, set its kind, check a to-do. tag is the caller's own, given back on the page's feed. The edit extends its author's run of edits when it stays in the run's blocks, and otherwise closes it and opens another; it closes another author's run on a block it touches. Text never splits a mention: what is typed inside one lands at its end, and a delete that reaches into one takes it whole. A Mention mark of <@N> an edit adds to a block tells account N through attribution (object block <page>.<block>), once while it stays. Answers each edit's block revision after it. Anyone may edit a shared page; a home page only its account.", returns = Vec<u64>, example = crate::examples::edit)]
    Edit {
        page: PageId,
        tag: u64,
        edits: Vec<BlockEdit>,
    },
    #[tool_op(description = "Freeze a page as its next version: close every open run on it and keep each block's shape under the version, with a note (a Mention mark of <@N> tells account N through attribution). Answers the version's number. Anyone who may edit the page.", returns = u64, example = crate::examples::freeze)]
    Freeze {
        page: PageId,
        note: String,
        marks: Vec<Marked>,
    },
    #[tool_op(description = "Move your own read cursor on a page to seq, the page seq you have read through: a lower seq leaves it where it is, one past the page's seq is refused. Any account, for its own cursor.", example = crate::examples::seen)]
    Seen { page: PageId, seq: u64 },
    #[tool_op(description = "Comment on a block of a page, text and marks as a block's: the note joins the page's followers to its writer and whom it mentions, and tells through attribution (object note <page>.<thread>.<n>, detail a Placed of place <page>.<thread> and its mentions in order) each account it mentions (Mention), else whom it answers (Defined answer: the previous note's writer, or for the first note the page's creator), and every other follower and the creator (Defined follow), never its writer: the note joins the block's discussion, opening one if the block has none and opening it again if it was resolved. The note keeps its block's height and time. Refused on a page whose threads MoveThreads or whose notes MoveNotes has not moved yet. Answers the discussion's thread number. Anyone who may edit the page.", returns = u64, example = crate::examples::comment)]
    Comment {
        page: PageId,
        block: BlockId,
        text: String,
        marks: Vec<Marked>,
    },
    #[tool_op(description = "Add a note to a comment thread, text and marks as a block's, told as a comment's note is (its mentions, else whom it answers, else the page's followers and creator), opening it again if it was resolved. Refused on a page whose threads MoveThreads or whose notes MoveNotes has not moved yet. Answers the note's number. Anyone who may edit the page.", returns = u64, example = crate::examples::reply)]
    Reply {
        page: PageId,
        thread: u64,
        text: String,
        marks: Vec<Marked>,
    },
    #[tool_op(description = "Mark a comment thread resolved, or open it again. Refused on a page whose threads MoveThreads has not moved yet. Anyone who may edit the page.", example = crate::examples::resolve)]
    Resolve {
        page: PageId,
        thread: u64,
        resolved: bool,
    } = 6,
    #[tool_op(description = "Remove a page with every page under it: it leaves placed and behind, page answers null for it, and edits, comments, replies, resolves and freezes on it are refused. Nothing is erased: what was written stays readable in the chain's history, and its blocks and threads still read. A shared page only its maker may remove; a home page only its account.", example = crate::examples::remove_page)]
    RemovePage { page: PageId } = 7,
    #[tool_op(description = "Index the runs kept before each block kept its own history: a walk over every page's runs, list.limit runs a call (20 when null), each run's blocks noted in block_runs and its author in authors, a block an edit has noted since left as that edit wrote it. Answers the cursor to pass as list.after for the next call, null once every run is indexed. Anyone: it writes only what the runs already say.", returns = Option<Vec<u8>>, example = crate::examples::index_history)]
    IndexHistory { list: PageRequest },
    #[tool_op(description = "Move a page under parent (null: the top of its place), right after page after among parent's pages (null: first), with every page under it. The parent is a page of the same place, never the page itself or a page under it; after is another page under that parent. Links to the page in other pages stay as they are. Anyone who may edit the page.", example = crate::examples::move_page)]
    MovePage {
        page: PageId,
        parent: Option<PageId>,
        after: Option<PageId>,
    },
    #[tool_op(description = "Place the pages made before pages kept an order among siblings: a walk over every page in id order, list.limit pages a call (20 when null), each one with no place put last among its siblings. Answers the cursor to pass as list.after for the next call, null once every page is placed. Anyone: it places only pages that have no place.", returns = Option<Vec<u8>>, example = crate::examples::index_tree)]
    IndexTree { list: PageRequest },
    #[tool_op(description = "Move the comment threads kept in the old rows into the threads table: a walk over the old rows in key order, list.limit threads a call (20 when null), each kept with its block, opener, height and note count, its resolved mark kept beside it, and taken out of the old table. Until a page's threads are moved, comments and replies on it are refused. Answers the cursor to pass as list.after for the next call, null once every thread is moved. Anyone: it moves only rows still in the old table.", returns = Option<Vec<u8>>, example = crate::examples::move_threads)]
    MoveThreads { list: PageRequest },
    #[tool_op(description = "Move the comment notes kept in the old rows, from before each note kept its block's time, into the notes table: a walk over the old rows in key order, list.limit notes a call (20 when null), each kept with its writer, height, text and marks and no time, and taken out of the old table. Until a page's notes are moved, comments and replies on it are refused. Answers the cursor to pass as list.after for the next call, null once every note is moved. Anyone: it moves only rows still in the old table.", returns = Option<Vec<u8>>, example = crate::examples::move_notes)]
    MoveNotes { list: PageRequest },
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
    #[reads(state::PAGES, state::REMOVED)]
    #[tool_query(description = "One page: its place, parent, maker and the seq of its latest edit; null for none or for a removed page.", example = crate::examples::page)]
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
    #[reads(state::PLACED, state::PAGES, state::BLOCKS, state::REMOVED)]
    #[tool_query(description = "A page of the pages of a place in id order, each with the page it is under and its title; a page under a removed one is left out, so a page of answers may hold fewer than its limit and still go on.", example = crate::examples::placed)]
    Placed { place: Place, list: PageRequest },
    #[ask(Reply::Runs(PageResponse<crate::Run>))]
    #[reads(state::LATEST, state::RUNS)]
    #[tool_query(description = "A page of one page's runs, the one edited last first: each is one author's edits over a set of blocks from one seq to another, with each block's shape hash before (new: the run made it) and after (open: still being edited, so read it from blocks; removed).", example = crate::examples::runs)]
    Runs { page: PageId, list: PageRequest },
    #[ask(Reply::Versions(PageResponse<crate::Version>))]
    #[reads(state::FROZEN)]
    #[tool_query(description = "A page of one page's frozen versions, newest first: each with its number, the page seq it froze at, who froze it and its note.", example = crate::examples::versions)]
    Versions { page: PageId, list: PageRequest },
    #[ask(Reply::Frozen(PageResponse<crate::FrozenBlock>))]
    #[reads(state::FROZEN_BLOCKS)]
    #[tool_query(description = "A page of version n's blocks in id order, each with its shape's hash (read the shapes with shapes).", example = crate::examples::frozen)]
    Frozen {
        page: PageId,
        n: u64,
        list: PageRequest,
    },
    #[ask(Reply::Shapes(PageResponse<crate::KeptShape>))]
    #[reads(state::SHAPES)]
    #[tool_query(description = "Block shapes by hash, as runs and versions name them, a page of the hashes asked at a time: each block's parent, position, kind, text, marks and to-do state; null for a hash with none.", example = crate::examples::shapes)]
    Shapes {
        hashes: Vec<Hash>,
        list: PageRequest,
    },
    #[ask(Reply::Unseen(PageResponse<crate::Run>))]
    #[reads(state::SEEN, state::LATEST, state::RUNS)]
    #[tool_query(description = "A page of the runs on a page edited past an account's read cursor, the one edited last first, open ones among them; what changed since it last read the page.", example = crate::examples::unseen)]
    Unseen {
        account: AccountNumber,
        page: PageId,
        list: PageRequest,
    },
    #[ask(Reply::Unread(PageResponse<crate::Unread>))]
    #[reads(
        state::PLACED,
        state::PAGES,
        state::SEEN,
        state::BLOCKS,
        state::REMOVED
    )]
    #[tool_query(description = "The pages of a place edited past an account's read cursor (a page never read counts from 0), in id order, each with its title and the seq the cursor is at; a page of the place is read at a time, so a page of answers may hold fewer than its limit and still go on.", example = crate::examples::behind)]
    Behind {
        account: AccountNumber,
        place: Place,
        list: PageRequest,
    },
    #[ask(Reply::Threads(PageResponse<crate::Threaded>))]
    #[reads(state::THREADS, state::ON_BLOCK, state::NOTES)]
    #[tool_query(description = "A page of a page's comment threads, newest first, or of one block's when block is given: each with its block, how many notes it holds and its opening note. Refused on a page whose notes MoveNotes has not moved yet.", example = crate::examples::threads)]
    Threads {
        page: PageId,
        block: Option<BlockId>,
        list: PageRequest,
    },
    #[ask(Reply::Notes(PageResponse<crate::Note>))]
    #[reads(state::NOTES)]
    #[tool_query(description = "A page of one comment thread's notes in order: who wrote each, its block's height and time (null for a note kept before notes kept it), and its text and marks. Refused on a page whose notes MoveNotes has not moved yet.", example = crate::examples::notes)]
    Notes {
        page: PageId,
        thread: u64,
        list: PageRequest,
    },
    #[ask(Reply::Editing(PageResponse<crate::Editor>))]
    #[reads(state::OPEN_BLOCK)]
    #[tool_query(description = "A page of the blocks of a page someone is editing now, in block order: each with the author whose open run of edits holds it, until another author edits the block, the author moves to other blocks, or the page is frozen.", example = crate::examples::editing)]
    Editing { page: PageId, list: PageRequest },
    #[ask(Reply::BlockRuns(PageResponse<crate::BlockRun>))]
    #[reads(state::BLOCK_RUNS, state::RUNS)]
    #[tool_query(description = "A page of the runs that edited one block, the one opened last first: each with its author, the seq it opened at, the seq of its last edit to this block, whether it is open, and this block's shape hash before it (new: the run made it) and after it (open: still being edited, so read it from blocks; removed).", example = crate::examples::block_runs)]
    BlockRuns {
        page: PageId,
        block: BlockId,
        list: PageRequest,
    },
    #[ask(Reply::Authors(PageResponse<crate::Author>))]
    #[reads(state::AUTHORS)]
    #[tool_query(description = "A page of who edited each block of a page, in block order and by account within a block: each with the seq of that account's last edit to the block and the run it was in.", example = crate::examples::authors)]
    Authors { page: PageId, list: PageRequest },
    #[ask(Reply::Cursor(u64))]
    #[reads(state::SEEN)]
    #[tool_query(description = "An account's read cursor on a page: the page seq it has read through, 0 when it never read the page.", example = crate::examples::cursor)]
    Cursor {
        account: AccountNumber,
        page: PageId,
    },
    #[ask(Reply::Pages(PageResponse<Listed>))]
    #[reads(state::TREE, state::PAGES, state::BLOCKS, state::REMOVED)]
    #[tool_query(description = "A page of the pages of a place in tree order: grouped by the page they are under, and under each in the order they stand (a page made goes last, a moved one where it was put), each with its parent and title. A page under a removed one is left out, so a page of answers may hold fewer than its limit and still go on.", example = crate::examples::tree)]
    Tree { place: Place, list: PageRequest },
    #[ask(Reply::Followers(PageResponse<AccountNumber>))]
    #[reads(state::FOLLOWERS)]
    #[tool_query(description = "A page of the accounts that follow a page's discussions, by account: each one that wrote a note on it or was mentioned in one. The page's creator follows it too, and is not listed. Each new note tells every follower but its writer.", example = crate::examples::followers)]
    Followers { page: PageId, list: PageRequest },
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[reads(state::PAGES, state::BLOCKS, state::REMOVED)]
    #[tool_query(description = "Labels of pages links, sorted and deduplicated, a page at a time: a page link [page], a block link [page, block] and a version link [page, v, n] each read as the page's title; null for a page that is missing or removed, or a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews),
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Reply {
    Page(Option<Page>),
    Blocks(PageResponse<Block>),
    Since(Since),
    Pages(PageResponse<Listed>),
    Runs(PageResponse<Run>),
    Versions(PageResponse<Version>),
    Frozen(PageResponse<FrozenBlock>),
    Shapes(PageResponse<KeptShape>),
    Unseen(PageResponse<Run>),
    Unread(PageResponse<Unread>),
    Threads(PageResponse<Threaded>),
    Notes(PageResponse<Note>),
    Editing(PageResponse<Editor>),
    BlockRuns(PageResponse<BlockRun>),
    Authors(PageResponse<Author>),
    Cursor(u64),
    Followers(PageResponse<AccountNumber>),
    LinkPreviews(::store::labels::Labels),
}

pub fn describe(op: &Op) -> describe::Description {
    use describe::{Value, field};
    let page_field = |page: &PageId| field("page", Value::text(page.to_string()));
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
            vec![page_field(page)],
        ),
        Op::Freeze { page, note, .. } => (format!("Freeze: {note}"), vec![page_field(page)]),
        Op::Seen { page, seq } => (format!("Read through edit {seq}"), vec![page_field(page)]),
        Op::Comment { page, text, .. } => (format!("Comment: {text}"), vec![page_field(page)]),
        Op::Reply { page, text, .. } => (format!("Reply: {text}"), vec![page_field(page)]),
        Op::Resolve { page, resolved, .. } => {
            let title = match resolved {
                true => "Resolve a comment",
                false => "Open a comment again",
            };
            (title.to_owned(), vec![page_field(page)])
        }
        Op::RemovePage { page } => ("Remove a page".to_owned(), vec![page_field(page)]),
        Op::IndexHistory { .. } => ("Index each block's history".to_owned(), Vec::new()),
        Op::MovePage { page, .. } => ("Move a page".to_owned(), vec![page_field(page)]),
        Op::IndexTree { .. } => ("Place each page in its tree".to_owned(), Vec::new()),
        Op::MoveThreads { .. } => ("Move each comment thread".to_owned(), Vec::new()),
        Op::MoveNotes { .. } => ("Move each comment note".to_owned(), Vec::new()),
    };
    describe::Description { title, fields }
}

describe::export!(Op, describe);

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "CreatePage",
            "Edit",
            "Freeze",
            "Seen",
            "Comment",
            "Reply",
            "Resolve",
            "RemovePage",
            "IndexHistory",
            "MovePage",
            "IndexTree",
            "MoveThreads",
            "MoveNotes"
        ]
    );
}

#[test]
fn query_variants_only_append() {
    assert_eq!(
        describe::variants::<Query>(),
        [
            "Page",
            "Blocks",
            "Since",
            "Placed",
            "Runs",
            "Versions",
            "Frozen",
            "Shapes",
            "Unseen",
            "Behind",
            "Threads",
            "Notes",
            "Editing",
            "BlockRuns",
            "Authors",
            "Cursor",
            "Tree",
            "Followers",
            "LinkPreviews"
        ]
    );
}

#[test]
fn reply_variants_only_append() {
    assert_eq!(
        describe::variants::<Reply>(),
        [
            "Page",
            "Blocks",
            "Since",
            "Pages",
            "Runs",
            "Versions",
            "Frozen",
            "Shapes",
            "Unseen",
            "Unread",
            "Threads",
            "Notes",
            "Editing",
            "BlockRuns",
            "Authors",
            "Cursor",
            "Followers",
            "LinkPreviews"
        ]
    );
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
