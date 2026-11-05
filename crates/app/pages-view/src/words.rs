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
pub(crate) const NO_COMMENTS: &str = "Select words and press comment to start a thread";
pub(crate) const CHANGED: &str = "The quoted text changed";
pub(crate) const REPLY: &str = "Reply, @ to mention";
pub(crate) const COMMENT: &str = "Comment";
pub(crate) const COMMENT_ON: &str = "Add a comment";
pub(crate) const SEND: &str = "Send";
pub(crate) const RESOLVE: &str = "Resolve";
pub(crate) const REOPEN: &str = "Reopen";
pub(crate) const OPEN_IN_CHAT: &str = "Open in chat";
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

pub(crate) fn chat_room(path: &str) -> String {
    format!("chat · pages{path}")
}

pub(crate) fn place_line(program: &str) -> String {
    format!("program · {program}")
}
