//! The `pages` program's contract: the ops it takes, the questions it answers and the rows
//! it keeps, for whoever speaks to it without its code.
#![allow(deprecated)]
mod before;
pub mod discussed;
mod examples;
pub mod markdown;
pub mod order;
pub mod presence;
pub mod text;
mod translation;

pub use ::program::AccountNumber;
use abi::open::Open;
pub use before::Held;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
pub use presence::Presence;
pub use store::{PageRequest, PageResponse, PageRows};
pub use text::{Marked, Splice, Style};
pub use translation::*;

pub const PROGRAM: &str = "ducktape-industries/pages";

/// The folder at files' root under which each page's pictures are put, in a folder of the page's
/// number.
pub const FILES_ROOT: &str = "pages";

pub type PageId = u64;
pub type BlockId = u64;

pub const TITLE: BlockId = 0;

/// What a page with no title is called.
pub const UNTITLED: &str = "Untitled";

/// What a page is called wherever it is named: its title, or [`UNTITLED`] where that holds no word.
pub fn called(title: &str) -> &str {
    match title.trim().is_empty() {
        true => UNTITLED,
        false => title,
    }
}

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
    /// An image: its words are its name, and `url` is its path in files or a files link to it on
    /// this network, empty while its picture is yet to come.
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

/// A page that was removed: its title, the block it was removed in, and that block's time in
/// milliseconds, null for a removal from before pages kept it.
#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct RemovedPage {
    pub page: PageId,
    pub title: String,
    pub height: u64,
    pub time: Option<u64>,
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
    "Documents people and agents write, read and comment on together: specs, reports, plans, minutes, notes, how-tos. Reach for it whenever somebody will read something through, edit it or come back to it, rather than for a long message or a file, and look here first for what people here have written down: {\"search\": {\"place\": \"shared\", \"text\": \"<one or two of its words>\"}} finds a page by its title or its words, {\"blocks\": {\"page\": <n>}} reads it. To write one, create_page and then write_markdown; to change words that stand, reword; to tick a to-do off, move or remove, edit. Everyone on the network reads a page, but for one in somebody's personal folder, which its owner alone writes and reads, so no agent makes one for a person. Which folder a page stands in is hierarchy's, its comments are conversations' (kind page, id its number). Its guide goes through whole pieces of work: ## Write a page, ## Write so that people read it through, ## Change what stands on a page, ## See what changed, ## Read a page in another language, ## Show a page to somebody with no account."
)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum Op {
    #[tool_op(ends = at_once, description = "Make a page. page is a number you make up, with 12 digits or more so that nobody has it: a taken one is refused, naming one that is free. place says who edits it, for good: shared is everyone, {home: <account>} that account alone, which alone may make it. title is block 0 and stands at once, so what you write next with write_markdown doesn't repeat it. With a parent, a page of the same place, the new one is filed last under it in the workspace (hierarchy) in the same act; under a page in your own personal folder it is yours alone from its first moment, and where the workspace would refuse you the filing, no page is made. With none it goes last at the workspace's top level, seen by everyone at once, until someone files it (hierarchy, ## File what you make). Every comment on a page you made reaches you. Any account.", example = crate::examples::create_page)]
    CreatePage {
        page: PageId,
        place: Place,
        parent: Option<PageId>,
        title: String,
    } = 0,
    #[tool_op(ends = at_once, description = "Change blocks that stand, by number, in order and all or none: tick a to-do (set_checked), move one, remove one with what is under it, change its kind, cut it in two (split), join it to another; also insert one, splice its text or set a style over it, where every place is counted in UTF-8 bytes. reword and write_markdown do those last without counting. Others may be in the same block, so prefer the edits that carry only what you change: text read at an older revision is carried over what landed since, and refused stale once the block no longer keeps that far back (read it again); split and join move the words as they stand when the edit lands; remove_as_read, with the seq the page had as you read it, leaves a block someone has written in since, which remove does not. What stands so already (the kind, the tick, a block joined or removed as read before) writes nothing and is not refused. What is typed inside a mention lands behind it, and a deletion that reaches into one takes it whole. A new block takes a number the page doesn't hold. A Mention mark of <@N> tells account N, once while it stays in that block. tag is any number of yours, given back on the page's feed. Answers each edit's block revision after it: a join's is that of the block it went into, and 0 means the block was gone already. Any account on a shared page; on a home page its account alone.", returns = Vec<u64>, example = crate::examples::edit)]
    Edit {
        page: PageId,
        tag: u64,
        edits: Vec<BlockEdit>,
    } = 1,
    #[tool_op(ends = at_once, description = "Keep a page as it stands now as its next version, which people can set beside the page in its History: before much of it is rewritten, or when it was agreed on. note says what this version is; a Mention mark of <@N> over a name in it tells account N, and marks is [] for none. Answers the version's number. Whoever may edit the page.", returns = u64, example = crate::examples::freeze)]
    Freeze {
        page: PageId,
        note: String,
        marks: Vec<Marked>,
    } = 2,
    #[tool_op(ends = at_once, description = "Say how far you have read a page: seq is the one page answered as you read it. behind and unseen then answer only what came after. A lower one than before changes nothing, one past the page's is refused. Your own edits count as unread until you send it. Anyone can ask how far an account has read (cursor). Any account, for itself.", example = crate::examples::seen)]
    Seen { page: PageId, seq: u64 } = 3,
    #[tool_op(ends = at_once, description = "Take a page away, and that page alone: it leaves every list and search, page answers null for it, and it takes no edit and no comment. The pages filed under it stay, and are Ungrouped until someone files them. Nothing is erased: whoever could read it can still ask for its blocks and comments, and bring_back returns it whole. A shared page's maker alone, or a home page's account. One they removed already stays removed, and is not refused.", example = crate::examples::remove_page)]
    RemovePage { page: PageId } = 7,
    #[deprecated(note = "pages holds no comments: whoever keeps its conversations has them all")]
    #[tool_op(ends = at_once, description = "Changes nothing: it told pages which of the comments it once kept itself had been taken over.")]
    Handed { through: Vec<u8> } = 14,
    #[tool_op(ends = at_once, description = "Write markdown into a page as new blocks after the block after, which stands right under parent (parent null: the page itself; after null: first there), all or none. It changes and replaces nothing that stands. It reads headings, lists (a sub-list under the item it is indented under), to-dos (- [x] lands ticked), quotes, callouts (> [!NOTE]), <details> toggles, tables, dividers, raw HTML and fenced code, of which mermaid and json-render are drawn; ![name](/path/in/files.png) is a picture that lies in files, and <duck://...> alone on a line a card of what it names. In the words, **strong**, *emphasis*, `code`, ~~strikethrough~~, [title](url), bare https:// and duck:// links, and <@N>, which shows account N's name and tells them. The page's title is not among it: a leading # is a heading. Answers the new blocks' numbers in the order they stand, a table's or a toggle's before those inside it: the next part goes after the last one that stands right under parent. tag is any number of yours, given back on the page's feed. Whoever may edit the page.", returns = Vec<u64>, example = crate::examples::write_markdown)]
    WriteMarkdown {
        page: PageId,
        parent: Option<BlockId>,
        after: Option<BlockId>,
        tag: u64,
        text: String,
    } = 15,
    #[tool_op(ends = at_once, description = "Sent by the program in the hierarchy role alone: a page, by the rest of its address, went into or came out of a personal folder, so pages has conversations ask again who reads it.", example = crate::examples::kept)]
    Kept { rest: String } = 19,
    #[tool_op(ends = at_once, description = "Sent by a page's view, once in the page's life: open the live room in which the people on the page now say which block they are on (presence names it). Each of an account's views publishes one stream track, at/<its account's number>/<a name of the view's own>, and hears every other account's. An object there is the whole place: a u32 length and then, in borsh, the block's id (u64) and whether the caret stands in its words (bool); the newest one says where that person is, a track that ends that the view is gone, and bytes past those are a later build's to read. A view says its place again whenever it is told that who listens changed. Nothing said there touches the chain. Refused for a page that is missing, removed or in a personal folder, which shows nobody. Any account.", example = crate::examples::prepare_live)]
    PrepareLive { page: PageId } = 22,
    #[tool_op(ends = at_once, description = "Say whether the others on a page may see which block of it you are on, on every page and from each of your devices; they may until you say otherwise. It hides you from them and nothing from you. Any person, for themselves: an agent, which nobody sees on a page, is refused, and asks the person it is for to sign this.", example = crate::examples::show_place)]
    ShowPlace { shown: bool } = 23,
    #[tool_op(
        ends = at_once,
        description = "Nobody has to send it: the next step of what an upgrade of pages began over rows of earlier builds, which pages books for itself. Writes nothing once all is done. Any account."
    )]
    CarryOn = 24,
    #[tool_op(ends = at_once, description = "Change words that stand on a page, found by what they say: in its block, find is replaced by with. find is matched letter for letter against the block's text as blocks gives it, which holds no markdown, and has to stand there exactly once: take in more of the words around it where it would not. with is markdown within a line: **strong**, *emphasis*, `code`, ~~strikethrough~~, [title](url) and <@N>, a mention, which tells account N. So bold is the words themselves put back between **, and an empty with takes them out; in a block of code or raw markdown it is taken as it is. New words keep the style of the ones they replace. Block 0 is the page's title. The changes apply in order, all or none, over the blocks as they stand when they land. Answers each change's whole block as it reads now, in markdown, a to-do with its box: read it to see that the page says what was meant. tag is any number of yours, given back on the page's feed. Any account on a shared page; on a home page its account alone.", returns = Vec<String>, example = crate::examples::reword)]
    Reword {
        page: PageId,
        tag: u64,
        changes: Vec<Rewording>,
    } = 25,
    #[tool_op(ends = at_once, description = "Bring back a page that was removed, with all that was written on it, its versions, comments and links. The workspace puts it where it sat, with the pages it held, but for one that somebody has filed elsewhere since; where that place is gone it is Ungrouped, or, for a page of a personal folder, last in its owner's. removed lists the pages an account may bring back: the ones it may remove. A page that stands stays as it is, and is not refused.", example = crate::examples::bring_back)]
    BringBack { page: PageId } = 26,
    #[tool_op(ends = at_once, description = "Ask for a page in another language, for somebody who reads it: the agent that made the page is asked, or, where a person did or that agent doesn't answer you, the first agent that does, and it puts the blocks that are left into the language with translate, a few at a time. What was put into it before stands, and only blocks written or changed since are left. language is its tag, like ja, pt-BR or zh-Hant, in any spelling. Answers the account asked, or null where nothing is left: translated reads it. Your own number means that the work is yours: go on with to_translate. While the agent asked last is still at it nobody is asked again. link_standings with [page, in, language] says whether it is done. The page stays as it was written. Refused for a page in a personal folder, which no agent reads, and where no agent answers you. Any account that reads the page.", returns = Option<AccountNumber>, example = crate::examples::ask_translation)]
    AskTranslation { page: PageId, language: String } = 27,
    #[tool_op(ends = at_once, description = "Put blocks of a page into another language, beside the page, which stays as it was written. Each part names its block, the of that to_translate gave with its words, and text, the words in the language as markdown within a line, or null where they read the same there. Links, <@N> and `code` stay as they stand in the part's text. Send the parts in the order they stand, four or five in an op and one op right after another: whoever reads the page in that language sees each as it lands. A part sent again takes the place of the one before. Answers how many blocks are left and every part that was not kept, with why, such as words that changed since you read them; the others stand. At 0 the page is whole in the language. Whoever may edit the page, and the agent asked for it with ask_translation.", returns = crate::Translated, example = crate::examples::translate)]
    Translate {
        page: PageId,
        language: String,
        parts: Vec<TranslatedPart>,
    } = 28,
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
    #[tool_query(description = "One page: its place, its maker, the block height it was made at, and seq, which counts its edits. Null where there is none or it was removed. parent is always null: hierarchy's where answers what a page sits under.", example = crate::examples::page)]
    Page { page: PageId } = 0,
    #[ask(Reply::Blocks(PageResponse<PageBlock>))]
    #[tool_query(description = "Read a page: its blocks, 20 at a time unless list says more, on while next is there. They come by number, not in the order they stand: the blocks under one parent stand in the order of their pos, compared as text, and block 0 is the title. Each has its kind, text, marks (styles, links and mentions, over UTF-8 bytes of the text), whether a to-do is ticked, its revision, and who made it. A removed page's still read.", example = crate::examples::blocks)]
    Blocks { page: PageId, list: PageRequest } = 1,
    #[ask(Reply::Since(crate::Since))]
    #[tool_query(description = "The edits that landed on a page after a seq, oldest first, 20 unless limit says more; behind once the page no longer keeps the next one, so read the page again. For whoever keeps a copy of a page: unseen says what changed for a reader.", example = crate::examples::since)]
    Since {
        page: PageId,
        after: u64,
        limit: Option<u64>,
    } = 2,
    #[ask(Reply::Pages(PageResponse<Listed>))]
    #[tool_query(description = "The pages of a place by number, each with its title and its seq. titles lists the newest first, and search finds one. A removed page is left out, so an answer may hold fewer than its limit and still go on.", example = crate::examples::placed)]
    Placed { place: Place, list: PageRequest } = 3,
    #[ask(Reply::Runs(PageResponse<crate::Run>))]
    #[tool_query(description = "The edits of a page as runs, the one edited last first: a run is what one author changed in one go, over a set of blocks, each with the hash of its shape before (new: the run made it) and after (removed, or open: the run is not closed, so read the block from blocks). shapes reads a hash. A run may hold thousands of blocks: run_heads names each run without them.", example = crate::examples::runs)]
    Runs { page: PageId, list: PageRequest } = 4,
    #[ask(Reply::Versions(PageResponse<crate::Version>))]
    #[tool_query(description = "The versions a page was frozen at, newest first: each one's number, its note, who froze it, and the seq and block height it was frozen at.", example = crate::examples::versions)]
    Versions { page: PageId, list: PageRequest } = 5,
    #[ask(Reply::Frozen(PageResponse<crate::FrozenBlock>))]
    #[tool_query(description = "The blocks of a page's version n, by number, each with the hash of its shape, which shapes reads.", example = crate::examples::frozen)]
    Frozen {
        page: PageId,
        n: u64,
        list: PageRequest,
    } = 6,
    #[ask(Reply::Shapes(PageResponse<crate::KeptShape>))]
    #[tool_query(description = "What blocks said, by the hashes that runs, unseen and frozen give: each block's kind, text, marks, tick, parent and pos. As many hashes at a time as list says; null for a hash pages doesn't know.", example = crate::examples::shapes)]
    Shapes {
        hashes: Vec<Hash>,
        list: PageRequest,
    } = 7,
    #[ask(Reply::Unseen(PageResponse<crate::Run>))]
    #[tool_query(description = "What changed on a page since an account last said how far it has read (seen), its own edits among it: the runs edited since, the one edited last first, each block with the hash of what stood before and after, which shapes reads.", example = crate::examples::unseen)]
    Unseen {
        account: AccountNumber,
        page: PageId,
        list: PageRequest,
    } = 8,
    #[ask(Reply::Unread(PageResponse<crate::Unread>))]
    #[tool_query(description = "The pages of a place with edits an account has not read, by number, each with its title and the seq the account has read through, 0 for a page it never read. unseen says what they are. An answer may hold fewer than its limit and still go on.", example = crate::examples::behind)]
    Behind {
        account: AccountNumber,
        place: Place,
        list: PageRequest,
    } = 9,
    #[ask(Reply::Editing(PageResponse<crate::Editor>))]
    #[tool_query(description = "Which blocks of a page an open run of edits holds, and whose. A run stays open until its author edits elsewhere on the page, another edits one of its blocks, or the page is frozen, however long that takes, so this says whose edits belong together and not who is at work.", example = crate::examples::editing)]
    Editing { page: PageId, list: PageRequest } = 12,
    #[ask(Reply::BlockRuns(PageResponse<crate::BlockRun>))]
    #[tool_query(description = "Everyone who had a hand in one block, the run opened last first: each run's author, its seqs, whether it is open, and the hash of the block before it (new: the run made it) and after it (removed, or open: read the block from blocks). shapes reads a hash.", example = crate::examples::block_runs)]
    BlockRuns {
        page: PageId,
        block: BlockId,
        list: PageRequest,
    } = 13,
    #[ask(Reply::Authors(PageResponse<crate::Author>))]
    #[tool_query(description = "Who wrote each block of a page, in block order: every account that edited it, with the seq of its last edit there and the run that was in.", example = crate::examples::authors)]
    Authors { page: PageId, list: PageRequest } = 14,
    #[ask(Reply::Cursor(u64))]
    #[tool_query(description = "How far an account has read a page: the seq it last sent with seen, 0 for never. Where it is on the page now is presence's.", example = crate::examples::cursor)]
    Cursor {
        account: AccountNumber,
        page: PageId,
    } = 15,
    #[ask(Reply::LinkPreviews(::store::labels::Labels))]
    #[tool_query(description = "What links into pages are called, by the parts after the program: [page], [page, block], [page, block, comments], [page, v, n] and [page, run, n] each read as the page's title, and [page, in, language] as that with the language; null for a page that is missing or removed, or a path that names none. One unless page says more; go on with next.", example = crate::examples::link_previews)]
    LinkPreviews(::store::labels::LinkPreviews) = 18,
    #[ask(Reply::Discussable(Option<resource_trait::before::Access>))]
    #[tool_query(description = "For conversations: a page's access, or none where pages has no such page. For a page kept in a personal folder only its keeper, conversations and the chain are answered; any other reader gets none.", example = crate::examples::discussable)]
    Discussable { kind: String, id: String } = 19,
    #[ask(Reply::MayPost(bool))]
    #[tool_query(description = "For conversations: whether a sender may post on a page whose conversation asks: on a page kept in a personal folder, its keeper alone; on a Home page, whoever may edit it.", example = crate::examples::may_post)]
    MayPost {
        kind: String,
        id: String,
        sender: ::program::Principal,
    } = 20,
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "What an object of pages is called, and the parts of the link that opens it: a page <page>, a block <page>.<block>, a version <page>.v<n> or a translation <page>/in/<language>, each by its page's title. Null for a missing or removed page, and for one in a personal folder to anyone but its owner.", example = crate::examples::label)]
    Label { kind: String, id: String } = 21,
    #[deprecated(note = "pages holds no comments: ask whoever keeps its conversations for them")]
    #[ask(Reply::Held(crate::Held))]
    #[tool_query(
        description = "Answers no rows: it handed over the comments pages once kept itself."
    )]
    Held { limit: u32 } = 22,
    #[deprecated(note = "pages holds no comments: ask whoever keeps its conversations for them")]
    #[ask(Reply::Holds(bool))]
    #[tool_query(
        description = "Answers false: it said whether pages still kept a comment by this message id itself."
    )]
    Holds { message_id: String } = 23,
    #[ask(Reply::Hearing(Option<resource_trait::Hearing>))]
    #[tool_query(description = "For conversations: who hears a page by default, its owner (whoever made it) at All; none where pages has no such page, and for a page kept in a personal folder to any reader but its keeper, conversations and the chain.", example = crate::examples::hearing)]
    Hearing { kind: String, id: String } = 24,
    #[ask(Reply::Link(Option<resource_trait::before::Linked>))]
    #[tool_query(description = "For conversations: the page a page link's tail, <page>, names.", example = crate::examples::link)]
    Link { tail: Vec<String> } = 25,
    #[ask(Reply::Label(Option<resource_trait::Label>))]
    #[tool_query(description = "For conversations: what a part of a page is called and pages' link to it: a block [block:<id>] reads as its first line and [page, block, comments]; none for a removed page or block, or another part, and for a page kept in a personal folder to any reader but its keeper, conversations and the chain.", example = crate::examples::part_label)]
    PartLabel {
        kind: String,
        id: String,
        anchor: Vec<resource_trait::Part>,
    } = 26,
    #[ask(Reply::Hits(PageResponse<crate::Hit>))]
    #[tool_query(description = "Find a page by its title or by words in it, in one place (shared is every page but those in somebody's home): first the pages whose title holds every word of text (in_title), then those with one block that does, with the first such block, the newest page first in each. Words are matched as they are typed, in capitals or not: a page that says money back is not found by refund, so ask again with fewer words, or with others its writer may have used, before you say there is none. The last word may be the start of one, and letters of a script written without spaces are found inside words. An answer may hold fewer than its limit, or none, and still go on: read on while next is there. A text with no word in it is refused.", example = crate::examples::search)]
    Search {
        place: Place,
        text: String,
        list: PageRequest,
    } = 27,
    #[ask(Reply::Place(Option<resource_trait::Address>))]
    #[tool_query(description = "For conversations: the conversation place an object pages tells attribution about sits at: a page <page> and a version <page>.v<n> at the page's own conversation, a block <page>.<block> at the page's [block:<block>] part, where its comments are, and a translation <page>/in/<language> at its own; null for a removed or missing page or block, and for a page kept in a personal folder to any reader but its keeper, conversations and the chain.", example = crate::examples::place_of)]
    PlaceOf { kind: String, id: String } = 28,
    #[ask(Reply::Editing(PageResponse<crate::Editor>))]
    #[tool_query(description = "As editing, for the blocks given alone, in the order asked. For a view that reads again what a block of the chain wrote.", example = crate::examples::editing_of)]
    EditingOf {
        page: PageId,
        blocks: Vec<BlockId>,
        list: PageRequest,
    } = 31,
    #[ask(Reply::Pages(PageResponse<Listed>))]
    #[tool_query(description = "The titles of pages whose numbers you hold already, in the order asked; one that is removed, missing or in another place is left out. search and titles find a page.", example = crate::examples::pages_of)]
    PagesOf {
        place: Place,
        pages: Vec<PageId>,
        list: PageRequest,
    } = 32,
    #[ask(Reply::Alone(bool))]
    #[tool_query(description = "For the program in the hierarchy role, before a page goes into an account's personal folder: whether that account made the page, by the rest of its address, and nobody else has written in it. False while edits of an earlier build are still being read, and for a page kept there already to any reader but its owner, that program and the chain.", example = crate::examples::alone)]
    Alone {
        rest: String,
        account: AccountNumber,
    } = 33,
    #[ask(Reply::Titles(PageRows<Titled>))]
    #[tool_query(description = "Every page of a place by number and title, the one made last first. A removed page is left out, so an answer may hold fewer than its limit and still go on.", example = crate::examples::titles)]
    Titles { place: Place, list: PageRequest } = 34,
    #[ask(Reply::Words(Option<Box<notifier_trait::Words>>))]
    #[tool_query(description = "For the notifications role alone, which hands it on to the one a notice concerns: the words of the notice change names, as this program reported it (a mention in a block or a version note: the page's title and the link to where it is); null where it words none.", example = crate::examples::words)]
    Words {
        change: Box<notifier_trait::Reported>,
    } = 35,
    #[ask(Reply::Place(Option<resource_trait::Address>))]
    #[tool_query(description = "For conversations: the conversation place a page link's tail names, read from the tail alone: a page <page> is the page's own conversation, a block <page>/<block>, or its comments <page>/<block>/comments, the page's [block:<block>] part, a page in a language <page>/in/<language> the translation's own; null for a version, a run or any other tail. It says nothing of whether the page or the block is there.", example = crate::examples::link_place)]
    LinkPlace { tail: Vec<String> } = 36,
    #[ask(Reply::Presence(Option<Open<crate::Presence>>))]
    #[tool_query(description = "The live room where the people on a page now say which block they are on, and whether account lets the others see its own; null for a page that is missing, removed or in a personal folder, which shows nobody. Who is there is in the room's live tracks and never on chain.", example = crate::examples::presence)]
    Presence {
        page: PageId,
        account: AccountNumber,
    } = 37,
    #[ask(Reply::RunHeads(PageRows<crate::RunHead>))]
    #[tool_query(description = "The edits of a page as runs, without their blocks, the one edited last first: each one's author, seqs, block height, whether it is open, the first block it edited and how many it holds. run_blocks reads the blocks of one.", example = crate::examples::run_heads)]
    RunHeads { page: PageId, list: PageRequest } = 38,
    #[ask(Reply::RunBlocks(PageRows<crate::RunBlock>))]
    #[tool_query(description = "The blocks of one run of a page, in the order it first edited them, each with the hash of its shape before (new: the run made it) and after (removed, or open: read the block from blocks). shapes reads a hash. None for a run the page doesn't have.", example = crate::examples::run_blocks)]
    RunBlocks {
        page: PageId,
        run: u64,
        list: PageRequest,
    } = 39,
    #[ask(Reply::Changed(PageRows<crate::ChangedBlock>))]
    #[tool_query(description = "What a page says now that it did not at its version n: the blocks that stand otherwise or were made since, each once with who edited it last, those edited last first. A block removed since is not named: frozen has what the version held. An answer may hold fewer than its limit, or none, and still go on: read on while next is there. A version the page doesn't have is refused.", example = crate::examples::changed_since)]
    ChangedSince {
        page: PageId,
        n: u64,
        list: PageRequest,
    } = 40,
    #[ask(Reply::LinksFound(::store::found::Found))]
    #[tool_query(description = "The pages that text finds, for whoever looks for something without saying which program keeps it: first each of the reader's own and of the shared ones whose title holds every word of it, as its link and title, then each whose text does, as the link of its first block that holds them, that block's words from the first one found on and the page's title. A page may hold fewer than its limit, or none, and still have next.", example = crate::examples::links_found)]
    LinksFound(::store::found::LinksFound) = 41,
    #[ask(Reply::Removed(PageRows<RemovedPage>))]
    #[tool_query(description = "The removed pages an account may bring back with bring_back, the one removed last first: each one's number and title, and when it was removed, as a block height and in milliseconds (null for one removed before pages kept the time). Asked of anyone's account, but for a page removed in a personal folder, of which its owner alone is told.", example = crate::examples::removed)]
    Removed {
        account: AccountNumber,
        list: PageRequest,
    } = 42,
    #[ask(Reply::LinkThings(::store::things::Things))]
    #[tool_query(description = "The page each link into pages is in, as a line of a list keeps it for whoever asks, a page at a time: a page, its blocks, comments, versions and runs answer that page by its title, empty where nobody titled it. One removed, or not the asker's to read, leaves lists. Null for a number no page has; a link that names no page leads to no one thing.", example = crate::examples::link_things)]
    LinkThings(::store::things::LinkThings) = 45,
    #[ask(Reply::LinksListed(::store::things::Listed))]
    #[tool_query(description = "The pages pages lists for whoever asks, a page at a time: the shared ones, the one made last first, then those of the asker's own Home. A page may hold fewer than its limit, or none, and still have next. Titles answers one place's.", example = crate::examples::links_listed)]
    LinksListed(::store::things::LinksListed) = 46,
    #[ask(Reply::RemovedBy(Option<AccountNumber>))]
    #[tool_query(description = "The account that removed page and alone may bring it back (bring_back); null for a page that stands and for a number no page has. What a reader asks whose page has gone, to know whether it was their own doing: Removed lists every page an account removed. A page removed in a personal folder is its owner's to ask about.", example = crate::examples::removed_by)]
    RemovedBy { page: PageId } = 47,
    #[ask(Reply::ToTranslate(crate::ToTranslate))]
    #[tool_query(description = "What of a page is yet to be put into a language, for whoever does it with translate: the next blocks in the order they stand, some 12,000 bytes of them, each with its kind, its words as markdown, the of to send back with them, and, where it was put into the language before its words changed, how it read there (before), so that only what changed has to. left counts all that are left, those answered with them: ask again until it is 0. Blocks that read the same in every language, such as code, pictures and bare numbers, are not among them.", example = crate::examples::to_translate)]
    ToTranslate { page: PageId, language: String } = 48,
    #[ask(Reply::Translated(PageRows<TranslatedBlock>))]
    #[tool_query(description = "A page in another language: each block that was put into it, by number, with who did it and its words there, their marks over UTF-8 bytes of them. words is null where the block's own words changed since, so show those; of names the words the block has now, to send with better ones by translate. blocks has the page itself, where each block stands and what it is, and every block that is not named here reads as it does there. Nobody is asked for anything by this: ask_translation does that.", example = crate::examples::translated)]
    Translated {
        page: PageId,
        language: String,
        list: PageRequest,
    } = 49,
    #[ask(Reply::Translations(PageRows<PageLanguage>))]
    #[tool_query(description = "The languages a page was put into or is being put into: for each, how many blocks are left (0: it reads whole as the page stands now, more: the page changed since or nobody finished), when it last was whole, in milliseconds and null for never, and the agent asked for it last, by whom and when.", example = crate::examples::translations)]
    Translations { page: PageId, list: PageRequest } = 50,
    #[ask(Reply::LinkStandings(::store::standings::Standings))]
    #[tool_query(description = "How what a link names stands: a page in a language, [page, in, language], is under way from the time an agent was asked for it until nothing is left to put into the language, and over then. Null for a language nobody asked for and for any other link into pages, since a page is never finished.", example = crate::examples::link_standings)]
    LinkStandings(::store::standings::LinkStandings) = 51,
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
    Discussable(Option<resource_trait::before::Access>) = 18,
    MayPost(bool) = 19,
    Label(Option<resource_trait::Label>) = 20,
    Held(Held) = 21,
    Holds(bool) = 22,
    Hearing(Option<resource_trait::Hearing>) = 23,
    Link(Option<resource_trait::before::Linked>) = 24,
    Hits(PageResponse<Hit>) = 25,
    Place(Option<resource_trait::Address>) = 26,
    Alone(bool) = 28,
    Titles(PageRows<Titled>) = 29,
    Words(Option<Box<notifier_trait::Words>>) = 30,
    Presence(Option<Open<Presence>>) = 31,
    RunHeads(PageRows<RunHead>) = 32,
    RunBlocks(PageRows<RunBlock>) = 33,
    Changed(PageRows<ChangedBlock>) = 34,
    LinksFound(::store::found::Found) = 35,
    Removed(PageRows<RemovedPage>) = 36,
    LinkThings(::store::things::Things) = 39,
    LinksListed(::store::things::Listed) = 40,
    RemovedBy(Option<AccountNumber>) = 41,
    ToTranslate(ToTranslate) = 42,
    Translated(PageRows<TranslatedBlock>) = 43,
    Translations(PageRows<PageLanguage>) = 44,
    LinkStandings(::store::standings::Standings) = 45,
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
            "-",
            "-",
            "-",
            "-",
            "-",
            "-",
            "Handed",
            "WriteMarkdown",
            "-",
            "-",
            "-",
            "Kept",
            "-",
            "-",
            "PrepareLive",
            "ShowPlace",
            "CarryOn",
            "Reword",
            "BringBack",
            "AskTranslation",
            "Translate",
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
            "ChangedSince",
            "LinksFound",
            "Removed",
            "-",
            "-",
            "LinkThings",
            "LinksListed",
            "RemovedBy",
            "ToTranslate",
            "Translated",
            "Translations",
            "LinkStandings"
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
            "Changed",
            "LinksFound",
            "Removed",
            "-",
            "-",
            "LinkThings",
            "LinksListed",
            "RemovedBy",
            "ToTranslate",
            "Translated",
            "Translations",
            "LinkStandings"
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
