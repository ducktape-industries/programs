//! The `pages` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
pub mod discussed;
mod examples;
pub mod markdown;
pub mod order;
pub mod presence;
pub mod text;

pub use ::program::AccountNumber;
use abi::open::Open;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use presence::Presence;
pub use store::{PageRequest, PageResponse, PageRows};
pub use text::{Marked, Splice, Style};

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
    /// A toggle: its summary is its text, its blocks are its children, and `open` says how it starts
    /// for a reader, who folds and unfolds it for themselves alone.
    Toggle { open: bool },
    /// Code in a language. `mermaid` draws as the diagram it writes, `json-render` as the screen it writes, and any other as code.
    Code { lang: String },
    /// A thematic break.
    Divider,
    /// A table: its rows are its children, each column's alignment here.
    Table { aligns: Vec<String> },
    /// A table's row: its cells are its children.
    Row,
    /// A table's cell.
    Cell,
    /// An image: `url` is its path in files, or a files link to it on this network.
    Image { url: String },
    /// Markdown kept as it is: HTML, front matter, definitions.
    Raw,
    /// What a duck:// link names, drawn in place as `show` says.
    Embed { link: String, show: Show },
    /// A table whose columns were sized: its rows are its children, each column's alignment and
    /// its width in hundredths of a rem here.
    SizedTable {
        aligns: Vec<String>,
        widths: Vec<u32>,
    },
}

/// How an embed block draws what its link names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Show {
    /// A card naming what the link names, with no view running.
    Card,
    /// A picture of it that the view that opens it keeps current.
    Picture,
    /// The view that opens it, running in the block while the block is on screen.
    Live,
}

/// A page: where it lives, who made it, and how many edits it has had. Which page it sits under is
/// the workspace's fact (ducktape-industries/hierarchy, where): parent once named one, and is null.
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
pub struct PageBlock {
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

/// Words that stand once in a block, letter for letter, and the inline markdown put in their place.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Rewording {
    pub block: BlockId,
    pub find: String,
    pub with: String,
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
    /// The block cut in two at byte `at` of its text as it stood at `rev`: the words past the cut
    /// as they stand now go to a new block `new` of `kind`, under `parent` after its sibling
    /// `after`. What others wrote right at the cut stays before it.
    Split {
        block: BlockId,
        rev: u64,
        at: u32,
        new: BlockId,
        parent: Option<BlockId>,
        after: Option<BlockId>,
        kind: Kind,
    },
    /// The block's words as they stand put at the end of `into`, its children last under `into`
    /// (first on the page where `into` is the title), and the block gone. One that is gone already
    /// was joined: nothing is written.
    Join { block: BlockId, into: BlockId },
    /// The block and its children, gone as they were read at the page's seq `seq`: all of them
    /// stay when someone has since written in one or put a block under them. One that is gone
    /// already writes nothing.
    RemoveAsRead { block: BlockId, seq: u64 },
}

/// How one edit left its block, as the feed tells it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Change {
    /// A new block.
    Inserted(PageBlock),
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

/// A page of a place by its number and title.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Titled {
    pub page: PageId,
    pub title: String,
}

/// A page a search found: its title, whether the title holds every word, and else its first block
/// that does.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Hit {
    pub page: Page,
    pub title: String,
    pub in_title: bool,
    pub block: Option<PageBlock>,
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
    pub fn of(block: &PageBlock) -> Shape {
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

/// Whether an edit by a run's author would still join it, however long ago the last one was.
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

/// A run without its blocks: the first of them and how many they are.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunHead {
    pub run: u64,
    pub by: AccountNumber,
    pub from_seq: u64,
    pub to_seq: u64,
    pub height: u64,
    pub state: RunState,
    pub first: Option<BlockId>,
    pub blocks: u64,
}

/// One block of a run, before the run and after it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RunBlock {
    pub block: BlockId,
    pub before: Before,
    pub after: After,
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

/// A block that says something else than a version kept of it, and who edited it last.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ChangedBlock {
    pub block: BlockId,
    pub by: AccountNumber,
}

/// A block an open run of edits holds, and that run's author, who may have left long ago.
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
    "Shared documents people write, read and comment on together: specs, reports, plans, notes. Use it for anything a person will read or edit, rather than a long chat message or a file, and look here first for what people here wrote down and for a document someone names by its title: the query {\"search\": {\"place\": \"shared\", \"text\": \"<its title or its words>\"}} finds it, {\"titles\": {\"place\": \"shared\"}} lists them all, and {\"blocks\": {\"page\": <n>}} reads one. To write one, send {\"create_page\": {\"page\": <a number you make up, 12 digits or more>, \"parent\": null, \"place\": \"shared\", \"title\": \"<title>\"}} (shared: everyone reads and edits it; \"place\": {\"home\": <your account>} makes one everyone reads and you alone edit, chosen here and never changed after) and then {\"write_markdown\": {\"page\": <n>, \"parent\": null, \"after\": null, \"tag\": 1, \"text\": \"<markdown>\"}}, which adds blocks and replaces none; to change words that stand there, {\"reword\": {\"page\": <n>, \"tag\": 1, \"changes\": [{\"block\": <id>, \"find\": \"<the words there>\", \"with\": \"<the words instead, with <@N> where they name someone: it tells account N>\"}]}}; to tick a to-do off, {\"edit\": {\"page\": <n>, \"tag\": 1, \"edits\": [{\"set_checked\": {\"block\": <id>, \"checked\": true}}]}}; to see what others changed since someone last read a page, the query {\"unseen\": {\"account\": <their number>, \"page\": <n>, \"list\": {\"after\": null, \"limit\": null}}}, whose blocks each name the hash of what stood before and after, which {\"shapes\": {\"hashes\": [<hash>, ...], \"list\": {\"after\": null, \"limit\": null}}} reads; to keep a page as it stands before you change it, {\"freeze\": {\"page\": <n>, \"note\": \"<why>\", \"marks\": []}}. Pages, each kept as rows of blocks: every edit is a small op on a block id, and a text edit read at an older revision is carried over what landed since, so two people edit one page without refusing each other. Each page keeps its history as runs of one author's edits over blocks and frozen versions, and read cursors. Its comments are posted in conversations (ducktape-industries/conversations), at resource kind page and id the page's number, a comment on one block at the part block:<block id>. A page filed in a Personal Workspace is read and changed by that workspace's owner alone: every op and query naming it refuses anyone else, listings leave it out, and its conversation is the owner's alone."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a page with a client-chosen id, in a place (shared: everyone reads and edits it; home: everyone reads it and only that account edits it), titled by its block 0, which stands as soon as the page is made and holds title already, so a page's words start after it: write_markdown writes them, without the title again. With a parent, a page of the same place, it is filed last under that page's entry (@ducktape-industries/pages/<parent>) in the workspace (ducktape-industries/hierarchy) in the same act, as its maker's filing: under a page in the maker's own Personal Workspace it is the maker's alone from its first moment, and where the workspace would refuse that filing nothing is made. Which page sits under which is the workspace's alone, read with its where and trails and moved with its file. A home page is made only by its account.", example = crate::examples::create_page)]
    CreatePage {
        page: PageId,
        place: Place,
        parent: Option<PageId>,
        title: String,
    } = 0,
    #[tool_op(ends = at_once, description = "Apply edits to one page's blocks, in order and all or none, for what write_markdown (new blocks from markdown) and reword (other words, bold or a mention in a block, found by what it says) do not do, since here every place in a text is counted in bytes: insert a block (a client-chosen id), splice its text (UTF-8 bytes, as of a revision: an older one is carried over the edits since, refused stale once the log has let one go), set or cut a style over its text, move it, remove it with its children, set its kind, check a to-do, split it at an offset or join it to another block. Others may be editing the same block, so prefer the edits that carry only what you change: split and join move the words as they stand when the edit lands, and remove_as_read, naming the page seq you read, leaves a block someone has written in since. A value set to what it already is, a block joined or removed as read that is already gone, write nothing and are not refused. tag is the caller's own, given back on the page's feed. The edit extends its author's run of edits when it stays in the run's blocks, and otherwise closes it and opens another; it closes another author's run on a block it touches. Text never splits a mention: what is typed inside one lands at its end, and a delete that reaches into one takes it whole. A Mention mark of <@N> an edit adds to a block tells account N through attribution (object block <page>.<block>), once while it stays. Answers each edit's block revision after it: a join's is the block it went into, and a block that was gone already is 0. Anyone may edit a shared page; a home page only its account.", returns = Vec<u64>, example = crate::examples::edit)]
    Edit {
        page: PageId,
        tag: u64,
        edits: Vec<BlockEdit>,
    } = 1,
    #[tool_op(ends = at_once, description = "Freeze a page as its next version: close every open run on it and keep each block's shape under the version, with a note (a Mention mark of <@N> tells account N through attribution). Answers the version's number. Anyone who may edit the page.", returns = u64, example = crate::examples::freeze)]
    Freeze {
        page: PageId,
        note: String,
        marks: Vec<Marked>,
    } = 2,
    #[tool_op(ends = at_once, description = "Move your own read cursor on a page to seq, the page seq you have read through: a lower seq leaves it where it is, one past the page's seq is refused. How far you have read, not where you are: which line of a page the others see you on is show_place's. Any account, for its own cursor.", example = crate::examples::seen)]
    Seen { page: PageId, seq: u64 } = 3,
    #[tool_op(ends = at_once, description = "Remove a page, and that page alone (the pages the workspace files under it stay): it leaves placed and behind, page answers null for it, edits and freezes on it are refused, and conversations takes no new comment on it. Nothing is erased: what was written stays readable in the chain's history, and its blocks and comments still read, by whoever could read the page as it was removed: one in a Personal Workspace, its owner alone. A shared page only its maker may remove; a home page only its account. One they removed already stays removed.", example = crate::examples::remove_page)]
    RemovePage { page: PageId } = 7,
    #[tool_op(ends = at_once, description = "Index the runs kept before each block kept its own history: a walk over every page's runs, list.limit runs a call (20 when null), each run's blocks noted in block_runs and its author in authors, a block an edit has noted since left as that edit wrote it. Answers the cursor to pass as list.after for the next call, null once every run is indexed. Anyone: it writes only what the runs already say.", returns = Option<Vec<u8>>, example = crate::examples::index_history)]
    IndexHistory { list: PageRequest } = 8,
    #[tool_op(ends = at_once, description = "Tell conversations, as pages, the hooks it asks pages by about its pages, and the program filling the hierarchy role its keep hooks (alone, kept), and, while pages still holds comment notes from before conversations, offer conversations the records of the keys it takes with them (ownership Offer). Anyone may.", example = crate::examples::discuss)]
    Discuss = 13,
    #[tool_op(ends = at_once, description = "From conversations: it took over the page of pages' comment notes that through names, so pages lets that page go, has conversations follow each page for whom its discussions told, and retells each page whose notes all moved; an empty through says it took everything, and pages withdraws its offer of records.", example = crate::examples::handed)]
    Handed { through: Vec<u8> } = 14,
    #[tool_op(ends = at_once, description = "Write markdown into a page as new blocks under parent (null: the top level), after its child after (null: first), in one edit that lands whole or not at all: headings, lists (a sub-list one level under the item it is indented under), to-dos (- [x] lands checked), quotes, callouts (> [!NOTE]), <details> toggles, fenced code, tables, images, dividers and raw HTML, with **strong**, *emphasis*, `code`, ~~strikethrough~~, [title](url) links, bare https:// and duck:// links and <@N> mentions (shown by the account's identity name) as marks over their words. A leading # heading is a heading block; the page's title stays its own. pages picks the new blocks' ids above every block id the page holds or has removed, and answers them in document order. tag is given back on the page's feed. Anyone who may edit the page.", returns = Vec<u64>, example = crate::examples::write_markdown)]
    WriteMarkdown {
        page: PageId,
        parent: Option<BlockId>,
        after: Option<BlockId>,
        tag: u64,
        text: String,
    } = 15,
    #[tool_op(ends = at_once, description = "Index the words of the pages made before pages kept a word index: a walk over every page's blocks in page and block order, list.limit blocks a call (20 when null), each block's words written as its text stands now, so an edit landing between calls or a walk run twice leaves the index as the edits would have. Answers the cursor to pass as list.after for the next call, null once every block is indexed. Anyone: it writes only what the blocks already say.", returns = Option<Vec<u8>>, example = crate::examples::index_words)]
    IndexWords { list: PageRequest } = 16,
    #[tool_op(ends = at_once, description = "Register with the program filling the hierarchy role the pages made before pages registered each page it makes: a walk over every page in id order, list.limit pages a call (20 when null), each live page registered for everyone, under the parent an earlier build kept for it here where it is filed nowhere, and that parent let go in the same call, so a page taken out since is not put back; the call that reaches the end also says pages registers every page of its own, so the workspace may end the entries of pages removed before. Answers the cursor to pass as list.after for the next call, null once every page is walked. Anyone: it says only what pages already holds.", returns = Option<Vec<u8>>, example = crate::examples::register_existing)]
    RegisterExisting { list: PageRequest } = 18,
    #[tool_op(ends = at_once, description = "From the program filling the hierarchy role alone: a page, by the rest of its address, went into or came out of a Personal Workspace, so pages tells conversations again who reads it.", example = crate::examples::kept)]
    Kept { rest: String } = 19,
    #[tool_op(ends = at_once, description = "Index who has written each page, for the edits a build that kept no writers made: every edit before pages kept its writers, and any a network makes while it runs such a build again. A pass goes over every page in id order from where pages' own last call stopped, up to limit rows a call (each page and each run read counts one): a page whose writers are whole through its latest edit is passed over, and any other has the author of every run of it put among its writers (every edit is in a run of its author's and no run is ever removed) and is whole through its latest edit once they are all read with no edit landing between. Returns true once a whole pass has found every page whole already, so the pass that writes is followed by one more; a call after that starts a new pass. Where the pass stands is pages' alone, so no caller can mark a page whole early. Anyone: it writes only what the authors already say.", returns = bool, example = crate::examples::index_writers)]
    IndexWriters { limit: u32 } = 20,
    #[tool_op(ends = at_once, description = "Tell conversations again who reads each page a Personal Workspace keeps, for a network that ran a pages build knowing no Personal Workspace after pages were kept: conversations keeps the access it read when a discussion opened, so a kept page's discussion first opened under such a build stays open to anyone until pages retells it. A walk over every page in id order, list.limit pages a call (20 when null), each page the program filling the hierarchy role keeps retold. Answers the cursor to pass as list.after for the next call, null once every page is walked. Anyone: it only has conversations read again what pages answers.", returns = Option<Vec<u8>>, example = crate::examples::retell_kept)]
    RetellKept { list: PageRequest } = 21,
    #[tool_op(ends = at_once, description = "Open the live room in which the people reading a page now say which block they are on (presence names it), for the accounts that read the page: each of an account's views publishes one stream track, at/<its account's number>/<a name of the view's own>, and hears every other account's. An object there is the whole place: a u32 length and then, in borsh, the block's id (u64) and whether the caret stands in its words (bool), so they are writing there and not reading; the newest one says where that person is, a track that ends that the view is gone, and bytes past those are a later build's to read. A view says its place again whenever it is told that who listens changed. Nothing said there touches the chain. Whoever opens the room first sends this once and the page keeps it, through a removal or a filing in a Personal Workspace, which end it. Refused for a page that is removed or kept in a Personal Workspace, which shows nobody. Anyone who reads the page.", example = crate::examples::prepare_live)]
    PrepareLive { page: PageId } = 22,
    #[tool_op(ends = at_once, description = "Say whether the others on a page may see which block of it you are on, on every page and from each of your devices; they may until you say otherwise. It hides you from them and nothing from you. It speaks for its sender alone, and an agent, which nobody sees on a page, is refused: what a person wants for themselves is an op to ask that person to sign. Any person, for themselves.", example = crate::examples::show_place)]
    ShowPlace { shown: bool } = 23,
    #[tool_op(
        ends = at_once,
        description = "The next page of what pages' rows from earlier builds need. An upgrade starts it and pages books each next page itself, so nobody has to send it; sent while a page is booked, it moves one more. Writes nothing once every move is done. Anyone."
    )]
    CarryOn = 24,
    #[tool_op(ends = at_once, description = "Change words that stand on a page without counting bytes: each change finds, in its block, the words find, letter for letter as blocks gives that block's text, and puts with in their place. find must stand in the block exactly once, so give more of the words around it where it would not. with is inline markdown: **strong**, *emphasis*, `code`, ~~strikethrough~~, [title](url) and <@N>, a mention, which tells account N. To make standing words bold, find them and put them back between **; an empty with takes them out; in a block of code or raw markdown with is taken as it is. New words keep the style of the ones they replace, and the words find and with share are left as they stand. The changes apply in order, all or none, over the blocks as they stand when they land; block 0 is the page's title. New blocks are write_markdown's, and a block's place, kind, tick or removal is edit's. Answers, for each change, its whole block as it reads after it, in markdown, a to-do with its box (- [ ], or - [x] once ticked): read it to see that the page says what was meant. tag is the caller's own, given back on the page's feed. Anyone may edit a shared page; a home page only its account.", returns = Vec<String>, example = crate::examples::reword)]
    Reword {
        page: PageId,
        tag: u64,
        changes: Vec<Rewording>,
    } = 25,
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
#[ask(Contract)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Query {
    #[ask(Reply::Page(Option<crate::Page>))]
    #[tool_query(description = "One page: its place, parent, maker and the seq of its latest edit; null for none or for a removed page.", example = crate::examples::page)]
    Page { page: PageId } = 0,
    #[ask(Reply::Blocks(PageResponse<PageBlock>))]
    #[tool_query(description = "A page of one page's blocks in id order, each with its parent, position, kind, text, marks (mentions among them) and revision.", example = crate::examples::blocks)]
    Blocks { page: PageId, list: PageRequest } = 1,
    #[ask(Reply::Since(crate::Since))]
    #[tool_query(description = "What landed on a page after seq, at most limit events (20 when null), oldest first; behind when the feed has let the next one go, so the page is read again.", example = crate::examples::since)]
    Since {
        page: PageId,
        after: u64,
        limit: Option<u64>,
    } = 2,
    #[ask(Reply::Pages(PageResponse<Listed>))]
    #[tool_query(description = "A page of the pages of a place in id order, each with the page it is under and its title; a removed page is left out, so a page of answers may hold fewer than its limit and still go on.", example = crate::examples::placed)]
    Placed { place: Place, list: PageRequest } = 3,
    #[ask(Reply::Runs(PageResponse<crate::Run>))]
    #[tool_query(description = "A page of one page's runs, the one edited last first: each is one author's edits over a set of blocks from one seq to another, with each block's shape hash before (new: the run made it) and after (open: the run is not closed, so read it from blocks; removed). A run may hold thousands of blocks: run_heads names each run without them, and run_blocks pages through one run's.", example = crate::examples::runs)]
    Runs { page: PageId, list: PageRequest } = 4,
    #[ask(Reply::Versions(PageResponse<crate::Version>))]
    #[tool_query(description = "A page of one page's frozen versions, newest first: each with its number, the page seq it froze at, who froze it and its note.", example = crate::examples::versions)]
    Versions { page: PageId, list: PageRequest } = 5,
    #[ask(Reply::Frozen(PageResponse<crate::FrozenBlock>))]
    #[tool_query(description = "A page of version n's blocks in id order, each with its shape's hash (read the shapes with shapes).", example = crate::examples::frozen)]
    Frozen {
        page: PageId,
        n: u64,
        list: PageRequest,
    } = 6,
    #[ask(Reply::Shapes(PageResponse<crate::KeptShape>))]
    #[tool_query(description = "PageBlock shapes by hash, as runs and versions name them, a page of the hashes asked at a time: each block's parent, position, kind, text, marks and to-do state; null for a hash with none.", example = crate::examples::shapes)]
    Shapes {
        hashes: Vec<Hash>,
        list: PageRequest,
    } = 7,
    #[ask(Reply::Unseen(PageResponse<crate::Run>))]
    #[tool_query(description = "A page of the runs on a page edited past an account's read cursor, the one edited last first, open ones among them; what changed since it last read the page.", example = crate::examples::unseen)]
    Unseen {
        account: AccountNumber,
        page: PageId,
        list: PageRequest,
    } = 8,
    #[ask(Reply::Unread(PageResponse<crate::Unread>))]
    #[tool_query(description = "The pages of a place edited past an account's read cursor (a page never read counts from 0), in id order, each with its title and the seq the cursor is at; a page of the place is read at a time, so a page of answers may hold fewer than its limit and still go on.", example = crate::examples::behind)]
    Behind {
        account: AccountNumber,
        place: Place,
        list: PageRequest,
    } = 9,
    #[ask(Reply::Editing(PageResponse<crate::Editor>))]
    #[tool_query(description = "A page of the blocks of a page that an open run of edits holds, in block order, each with that run's author. A run stays open, however long ago its last edit was, until another author edits one of its blocks, its author edits elsewhere on the page, or the page is frozen, so this says whose edits belong together and not who is at work now.", example = crate::examples::editing)]
    Editing { page: PageId, list: PageRequest } = 12,
    #[ask(Reply::BlockRuns(PageResponse<crate::BlockRun>))]
    #[tool_query(description = "A page of the runs that edited one block, the one opened last first: each with its author, the seq it opened at, the seq of its last edit to this block, whether it is open, and this block's shape hash before it (new: the run made it) and after it (open: the run is not closed, so read it from blocks; removed).", example = crate::examples::block_runs)]
    BlockRuns {
        page: PageId,
        block: BlockId,
        list: PageRequest,
    } = 13,
    #[ask(Reply::Authors(PageResponse<crate::Author>))]
    #[tool_query(description = "A page of who edited each block of a page, in block order and by account within a block: each with the seq of that account's last edit to the block and the run it was in.", example = crate::examples::authors)]
    Authors { page: PageId, list: PageRequest } = 14,
    #[ask(Reply::Cursor(u64))]
    #[tool_query(description = "An account's read cursor on a page: the page seq it has read through, 0 when it never read the page. Not where it is on the page now, which presence answers and show_place hides.", example = crate::examples::cursor)]
    Cursor {
        account: AccountNumber,
        page: PageId,
    } = 15,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "Labels of pages links, sorted and deduplicated, a page at a time: a page link [page], a block link [page, block], a block's comments link [page, block, comments] and a version link [page, v, n] each read as the page's title; null for a page that is missing or removed, or a path that names none. An omitted limit returns one reference; resume the same paths with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 18,
    #[ask(Reply::Discussable(Option<conversations_contract::Access>))]
    #[tool_query(description = "For conversations: a page's access, or none where pages has no such page. For a page kept in a Personal Workspace only its keeper, conversations and the chain are answered; any other reader gets none.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 19,
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post on a page whose conversation asks: on a page kept in a Personal Workspace, its keeper alone; on a Home page, whoever may edit it.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: ::program::Principal,
    } = 20,
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "What a page, or a block or version pages tells attribution about, is called and where it opens: a page <page> reads as its title and [page], a block <page>.<block> as its page's title and [page, block], a version <page>.v<n> as its page's title and [page, v, n]; null for a removed or missing page, and for a page kept in a Personal Workspace to any reader but its keeper and the chain; conversations is answered for the page itself, whose readers it checks, and not for a block or a version, which have no conversation.", example = crate::examples::label)]
    Label { kind: String, id: String } = 21,
    #[ask(Reply::Held(conversations_contract::Held))]
    #[tool_query(description = "For conversations alone: the next limit rows of the comment notes pages kept before conversations, every note as a message under its block, then whom each page told, then the thread rows they leave.", example = crate::examples::held)]
    Held { limit: u32 } = 22,
    #[ask(Reply::Holds(bool))]
    #[tool_query(description = "For conversations: whether pages still holds a comment note by this message id from before conversations, so no new post takes it while the notes move.", example = crate::examples::holds)]
    Holds { message_id: String } = 23,
    #[ask(Reply::Hearing(Option<conversations_contract::Hearing>))]
    #[tool_query(description = "For conversations: who hears a page by default, its owner (whoever made it) at All; none where pages has no such page, and for a page kept in a Personal Workspace to any reader but its keeper, conversations and the chain.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String } = 24,
    #[ask(Reply::Link(Option<conversations_contract::Linked>))]
    #[tool_query(description = "For conversations: the page a page link's tail, <page>, names.", example = crate::examples::link)]
    Link { tail: Vec<String> } = 25,
    #[ask(Reply::Label(Option<conversations_contract::Label>))]
    #[tool_query(description = "For conversations: what a part of a page is called and pages' link to it: a block [block:<id>] reads as its first line and [page, block, comments]; none for a removed page or block, or another part, and for a page kept in a Personal Workspace to any reader but its keeper, conversations and the chain.", example = crate::examples::part_label)]
    PartLabel {
        kind: String,
        id: String,
        anchor: Vec<conversations_contract::Part>,
    } = 26,
    #[ask(Reply::Hits(PageResponse<crate::Hit>))]
    #[tool_query(description = "Find a page by its title, or by words in it, in a place (shared is every page but the ones in some account's home): the pages holding every whitespace-separated term of text, first those whose title holds them (each with in_title), then those with a block that holds them all (with the first such block), each part newest page first. Text is NFC and case folded and cut into words as chat's TextSearch cuts it: the last word may be the start of one (where many words begin so, a page reads some of them, in order, and next goes on to the others), a letter of a script written without spaces is found inside words, and each term must stand in the text as typed: a page that says money back is not found by refund, so ask again with fewer words, or with others its writer may have used, before saying there is none. A page also ends once it has spent what one question may, so it may hold fewer than its limit, or none, and still go on: read on while next is there. A text with no word is refused. A removed page is left out.", example = crate::examples::search)]
    Search {
        place: Place,
        text: String,
        list: PageRequest,
    } = 27,
    #[ask(Reply::Place(Option<conversations_contract::Address>))]
    #[tool_query(description = "For conversations: the conversation place an object pages tells attribution about sits at: a page <page> and a version <page>.v<n> at the page's own conversation, a block <page>.<block> at the page's [block:<block>] part, where its comments are; null for a removed or missing page or block, and for a page kept in a Personal Workspace to any reader but its keeper, conversations and the chain.", example = crate::examples::place_of)]
    PlaceOf { kind: String, id: String } = 28,
    #[ask(Reply::Editing(PageResponse<crate::Editor>))]
    #[tool_query(description = "Of the blocks of a page given, the ones an open run of edits holds, however long ago its last edit was, in the order asked, each with that run's author, a page at a time. What a reader asks for the blocks a block wrote.", example = crate::examples::editing_of)]
    EditingOf {
        page: PageId,
        blocks: Vec<BlockId>,
        list: PageRequest,
    } = 31,
    #[ask(Reply::Pages(PageResponse<Listed>))]
    #[tool_query(description = "What the page numbers you hold already are called, not a way to find a page: the live pages of the numbers given that stand in a place, in the order asked, each with its title, a page at a time; one removed, in another place or missing is left out. What a reader holding placed asks for the pages a block wrote.", example = crate::examples::pages_of)]
    PagesOf {
        place: Place,
        pages: Vec<PageId>,
        list: PageRequest,
    } = 32,
    #[ask(Reply::Alone(bool))]
    #[tool_query(description = "Whether a page, by the rest of its address, is one account's alone: that account made it and it alone has written it (its Home page, or a shared page no one else has edited; false while it has an edit a build keeping no writers made that IndexWriters has not read). What the program filling the hierarchy role asks before the page goes into that account's Personal Workspace; false for a page kept there already to any reader but its keeper, that program and the chain.", example = crate::examples::alone)]
    Alone {
        rest: String,
        account: AccountNumber,
    } = 33,
    #[ask(Reply::Titles(PageRows<Titled>))]
    #[tool_query(description = "A page of the pages of a place in id order, as Placed lists them, each by its number and title alone: an answer an edit to a page's blocks leaves as it was, so what a reader keeping a place's pages follows. A removed page is left out, so a page of answers may hold fewer than its limit and still go on.", example = crate::examples::titles)]
    Titles { place: Place, list: PageRequest } = 34,
    #[ask(Reply::Words(Option<Box<notifications_contract::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a mention in a block or a version note: the page's title and the link to where it is); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifications_contract::Reported>,
    } = 35,
    #[ask(Reply::Place(Option<conversations_contract::Address>))]
    #[tool_query(description = "For conversations: the conversation place a page link's tail names, read from the tail alone: a page <page> is the page's own conversation, a block <page>/<block>, or its comments <page>/<block>/comments, the page's [block:<block>] part; null for a version, a run or any other tail. It says nothing of whether the page or the block is there.", example = crate::examples::link_place)]
    LinkPlace { tail: Vec<String> } = 36,
    #[ask(Reply::Presence(Option<Open<crate::Presence>>))]
    #[tool_query(description = "Where the people on a page now say which block they are on, the live room prepare_live opens, and whether account lets the others see its own; null for a page that is missing, removed or kept in a Personal Workspace, which shows nobody. Who is there now is in the room's live tracks and never on chain.", example = crate::examples::presence)]
    Presence {
        page: PageId,
        account: AccountNumber,
    } = 37,
    #[ask(Reply::RunHeads(PageRows<crate::RunHead>))]
    #[tool_query(description = "A page of one page's runs without their blocks, the one edited last first: each with its author, the seqs it goes from and to, whether it is open, the first block it edited and how many blocks it holds. What a list of runs shows; run_blocks reads the blocks of the one opened.", example = crate::examples::run_heads)]
    RunHeads { page: PageId, list: PageRequest } = 38,
    #[ask(Reply::RunBlocks(PageRows<crate::RunBlock>))]
    #[tool_query(description = "A page of the blocks of one run of a page, in the order the run first edited them, each with its shape's hash before the run (new: the run made it) and after it (open: the run is not closed, so read it from blocks; removed): read the shapes with shapes. A run the page has none by answers no block.", example = crate::examples::run_blocks)]
    RunBlocks {
        page: PageId,
        run: u64,
        list: PageRequest,
    } = 39,
    #[ask(Reply::Changed(PageRows<crate::ChangedBlock>))]
    #[tool_query(description = "What a page says now that it did not at its version n: the blocks that stand otherwise than the version kept them, or were made since, each once with who edited it last, those of the newest run of edits first. A block removed since is not named. A page reads limit blocks of the runs opened since the version, so it may answer fewer, or none, and still go on: read on while next is there. A version the page has none by is refused.", example = crate::examples::changed_since)]
    ChangedSince {
        page: PageId,
        n: u64,
        list: PageRequest,
    } = 40,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Reply {
    Page(Option<Page>) = 0,
    Blocks(PageResponse<PageBlock>) = 1,
    Since(Since) = 2,
    Pages(PageResponse<Listed>) = 3,
    Runs(PageResponse<Run>) = 4,
    Versions(PageResponse<Version>) = 5,
    Frozen(PageResponse<FrozenBlock>) = 6,
    Shapes(PageResponse<KeptShape>) = 7,
    Unseen(PageResponse<Run>) = 8,
    Unread(PageResponse<Unread>) = 9,
    Editing(PageResponse<Editor>) = 12,
    BlockRuns(PageResponse<BlockRun>) = 13,
    Authors(PageResponse<Author>) = 14,
    Cursor(u64) = 15,
    LinkPreviews(::store::labels::Labels) = 17,
    Discussable(Option<conversations_contract::Access>) = 18,
    MayPost(bool) = 19,
    Label(Option<conversations_contract::Label>) = 20,
    Held(conversations_contract::Held) = 21,
    Holds(bool) = 22,
    Hearing(Option<conversations_contract::Hearing>) = 23,
    Link(Option<conversations_contract::Linked>) = 24,
    Hits(PageResponse<Hit>) = 25,
    Place(Option<conversations_contract::Address>) = 26,
    Alone(bool) = 28,
    Titles(PageRows<Titled>) = 29,
    Words(Option<Box<notifications_contract::Words>>) = 30,
    Presence(Option<Open<Presence>>) = 31,
    RunHeads(PageRows<RunHead>) = 32,
    RunBlocks(PageRows<RunBlock>) = 33,
    Changed(PageRows<ChangedBlock>) = 34,
}

#[test]
fn op_variants_only_append() {
    assert_eq!(
        describe::variants::<Op>(),
        [
            "CreatePage",
            "Edit",
            "Freeze",
            "Seen",
            "-",
            "-",
            "-",
            "RemovePage",
            "IndexHistory",
            "-",
            "-",
            "-",
            "-",
            "Discuss",
            "Handed",
            "WriteMarkdown",
            "IndexWords",
            "-",
            "RegisterExisting",
            "Kept",
            "IndexWriters",
            "RetellKept",
            "PrepareLive",
            "ShowPlace",
            "CarryOn",
            "Reword",
        ]
    );
}

#[test]
fn the_retired_tags_are_refused() {
    let list = abi::encode(&PageRequest::first(1));
    let with = |tag: u8, fields: &[u8]| [&[tag][..], fields].concat();
    let moved = abi::encode(&(7 as PageId, Some(3 as PageId), None::<PageId>));
    let placed = abi::encode(&(Place::Shared, PageRequest::first(1)));
    let spots = abi::encode(&(Place::Shared, vec![7 as PageId], PageRequest::first(1)));
    for (tag, fields) in [(9, &moved), (10, &list), (17, &list)] {
        assert!(abi::decode::<Op>(&with(tag, fields)).is_err(), "op {tag}");
    }
    for (tag, fields) in [(16, &placed), (29, &placed), (30, &spots)] {
        assert!(
            abi::decode::<Query>(&with(tag, fields)).is_err(),
            "query {tag}"
        );
    }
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
            "-",
            "-",
            "Editing",
            "BlockRuns",
            "Authors",
            "Cursor",
            "-",
            "-",
            "LinkPreviews",
            "Discussable",
            "MayPost",
            "Label",
            "Held",
            "Holds",
            "Hearing",
            "Link",
            "PartLabel",
            "Search",
            "PlaceOf",
            "-",
            "-",
            "EditingOf",
            "PagesOf",
            "Alone",
            "Titles",
            "Words",
            "LinkPlace",
            "Presence",
            "RunHeads",
            "RunBlocks",
            "ChangedSince"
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
            "-",
            "-",
            "Editing",
            "BlockRuns",
            "Authors",
            "Cursor",
            "-",
            "LinkPreviews",
            "Discussable",
            "MayPost",
            "Label",
            "Held",
            "Holds",
            "Hearing",
            "Link",
            "Hits",
            "Place",
            "-",
            "Alone",
            "Titles",
            "Words",
            "Presence",
            "RunHeads",
            "RunBlocks",
            "Changed"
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
            "SetChecked",
            "Split",
            "Join",
            "RemoveAsRead"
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

#[test]
fn kind_variants_only_append() {
    assert_eq!(
        describe::variants::<Kind>(),
        [
            "Title",
            "Paragraph",
            "Heading",
            "Bullet",
            "Numbered",
            "Todo",
            "Quote",
            "Callout",
            "Toggle",
            "Code",
            "Divider",
            "Table",
            "Row",
            "Cell",
            "Image",
            "Raw",
            "Embed",
            "SizedTable"
        ]
    );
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
