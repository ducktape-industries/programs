//! Every word Pages shows, in one place.
pub(crate) const NAME: &str = "Pages";
pub(crate) const PAGES: &str = "Pages";
pub(crate) const NEW_PAGE: &str = "New page";
pub(crate) const SEARCH: &str = "Search pages";
pub(crate) const SHARED: &str = "Shared";
pub(crate) const MINE: &str = "Mine";
pub(crate) const NONE_YET: &str = "No pages here yet";
pub(crate) const PICK: &str = "Pick a page, or start a new one";
pub(crate) const UNTITLED: &str = "Untitled";
pub(crate) const SAVED: &str = "Saved";
pub(crate) const EDITED: &str = "Edited";
pub(crate) const SAVING: &str = "Saving…";
pub(crate) const COMMENTS: &str = "Comments";
pub(crate) const MARKDOWN: &str = "Markdown";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const NO_COMMENTS: &str = "No comments yet: press a block's comment to start one";
pub(crate) const ALL_COMMENTS: &str = "Every comment on this page";
pub(crate) const REMOVED: &str = "Removed";
pub(crate) const ADDED: &str = "Added";
pub(crate) const REPLY: &str = "Reply, @name to call someone";
pub(crate) const MENTION_HINT: &str = "Comment on this block, @name to call someone";
pub(crate) const COMMENT: &str = "Comment";
pub(crate) const COMMENT_ON: &str = "Add a comment";
pub(crate) const SEND: &str = "Send";
pub(crate) const RESOLVE: &str = "Resolve";
pub(crate) const REOPEN: &str = "Reopen";
pub(crate) const COPY_LINK: &str = "Copy a link to this block";
pub(crate) const HISTORY: &str = "History";
pub(crate) const NO_HISTORY: &str = "No edits yet";
pub(crate) const FREEZE_NOTE: &str = "What this version is, @name to tell someone";
pub(crate) const SINCE: &str = "Changes since";
pub(crate) const MORE: &str = "Older edits";
pub(crate) const NEW: &str = "New";
pub(crate) const EDITING: &str = "Editing";
pub(crate) const OPEN_RUN: &str = "Show what changed";
pub(crate) const VIEW: &str = "View";
pub(crate) const BACK: &str = "Back";
pub(crate) const TURN_INTO: &str = "Turn into";
pub(crate) const BOLD: &str = "Bold";
pub(crate) const ITALIC: &str = "Italic";
pub(crate) const STRIKE: &str = "Strikethrough";
pub(crate) const CODE: &str = "Code";
pub(crate) const LINK: &str = "Link";
pub(crate) const LIST: &str = "Bulleted list";
pub(crate) const TODO: &str = "To-do";
pub(crate) const ADD_BLOCK: &str = "Add a block";
pub(crate) const BLOCKS: &str = "Blocks";
pub(crate) const PAGES_TO_LINK: &str = "Pages to link";
pub(crate) const PEOPLE: &str = "People";
pub(crate) const NO_MATCH: &str = "Nothing matches";
pub(crate) const TYPE_HERE: &str = "Type / for blocks, @ for people, [[ for pages";
pub(crate) const HEADING: &str = "Heading";
pub(crate) const TITLE: &str = "Title";
pub(crate) const TABLE_CELL: &str = "Table cell";
pub(crate) const GONE: &str = "This page no longer exists";
pub(crate) const IN_DOUBT: &str = "No answer from the node yet: the page may still be made";
pub(crate) const NOT_SAVED: &str = "The last edit was refused: the next one sends the page again";
pub(crate) const OPEN_PAGE: &str = "Open page";
pub(crate) const SUB_PAGE: &str = "Sub-page";
pub(crate) const COPY_MARKDOWN: &str = "Copy as markdown";

pub(crate) fn count(n: usize) -> String {
    n.to_string()
}

pub(crate) fn version(n: u64) -> String {
    format!("v{n}")
}

pub(crate) fn freeze(n: u64) -> String {
    format!("Freeze as v{n}")
}

pub(crate) fn blocks(n: usize) -> String {
    match n {
        1 => "1 block".to_owned(),
        n => format!("{n} blocks"),
    }
}

pub(crate) fn place_line(program: &str) -> String {
    format!("program · {program}")
}
