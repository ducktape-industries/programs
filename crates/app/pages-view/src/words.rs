//! Every word Pages shows, in one place.
pub(crate) const NAME: &str = "Pages";
pub(crate) const PAGES: &str = "Pages";
pub(crate) const NEW_PAGE: &str = "New page";
pub(crate) const SEARCH: &str = "Search pages";
pub(crate) const SHARED: &str = "Shared";
pub(crate) const MINE: &str = "Mine";
pub(crate) const NONE_YET: &str = "No pages here yet";
pub(crate) const UNTITLED: &str = "Untitled";

pub(crate) fn shown_title(title: &str) -> String {
    match title.is_empty() {
        true => UNTITLED.to_owned(),
        false => title.to_owned(),
    }
}

pub(crate) const SAVED: &str = "Saved";
pub(crate) const EDITED: &str = "Edited";
pub(crate) const SAVING: &str = "Saving…";
pub(crate) const COMMENTS: &str = "Comments";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const REMOVED: &str = "Removed";
pub(crate) const ADDED: &str = "Added";
pub(crate) const MENTION_HINT: &str = "Comment on this block, @name to call someone";
pub(crate) const COMMENT: &str = "Comment";
pub(crate) const COMMENT_ON: &str = "Add a comment";
pub(crate) const COPY_LINK: &str = "Copy a link to this block";
pub(crate) const RESOLVE: &str = "Resolve";
pub(crate) const REOPEN: &str = "Reopen";
pub(crate) const RESOLVED: &str = "Resolved";
pub(crate) const SENDING: &str = "Sending…";
pub(crate) const COMMENT_REFUSED: &str = "The comment was refused: it is back in the box";
pub(crate) const COMMENT_LAPSED: &str = "No block took the comment: it is back in the box";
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
pub(crate) const NOT_MADE: &str = "The page wasn't made: try again";
pub(crate) const NOT_SAVED: &str = "The last edit was refused: the next one sends the page again";
pub(crate) const OPEN_PAGE: &str = "Open page";
pub(crate) const SUB_PAGE: &str = "Sub-page";
pub(crate) const COPY_MARKDOWN: &str = "Copy as markdown";

pub(crate) const WIDE: &str = "Wide page";
pub(crate) const DELETE_PAGE: &str = "Delete page";
pub(crate) const DELETE_ASK: &str =
    "Delete this page and every page under it? Deleted pages can't be restored.";
pub(crate) const DELETE: &str = "Delete";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const PAGE_DELETED: &str = "The page was deleted";
pub(crate) const REMOVE_IN_DOUBT: &str =
    "No answer from the node yet: the page may still be deleted";
pub(crate) const MOVE_IN_DOUBT: &str = "No answer from the node yet: the page may still move";
pub(crate) const BLOCK: &str = "Block";
pub(crate) const WRITE_AT_END: &str = "Write at the end of the page";

pub(crate) fn pages_under(title: &str) -> String {
    format!("Pages under {title}")
}

pub(crate) const CHANGED_SINCE_READ: &str = "What changed since you last read";
pub(crate) const CONTENTS: &str = "Contents";

pub(crate) fn editing_here(name: &str) -> String {
    format!("{name} is editing in this section")
}

pub(crate) fn unread(n: usize) -> String {
    format!("+{n}")
}

pub(crate) fn changed_since_read(n: usize) -> String {
    match n {
        1 => "1 block changed since you last read".to_owned(),
        n => format!("{n} blocks changed since you last read"),
    }
}

pub(crate) fn written_by(name: &str) -> String {
    format!("Written by {name}")
}

pub(crate) fn editing(name: &str) -> String {
    format!("{name} is editing this block")
}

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

pub(crate) const TELLS_NO_ONE: &str = "Notifies no one: @name someone";

pub(crate) fn tells(names: &str) -> String {
    format!("Notifies {names}")
}

pub(crate) const DISCUSSION: &str = "Discussion";
pub(crate) const COMMENT_ON_PAGE: &str = "Comment on the page";
pub(crate) const ON: &str = "on";
pub(crate) const REMOVED_BLOCK: &str = "a removed block";
pub(crate) const NOTHING_SAID: &str = "Nothing said here yet";
pub(crate) const PAGE_HINT: &str = "Write to this page, @name to call someone";

pub(crate) fn replies(n: u64) -> String {
    match n {
        0 => "Reply".to_owned(),
        1 => "1 reply".to_owned(),
        n => format!("{n} replies"),
    }
}

pub(crate) fn at_time(millis: u64) -> String {
    format!(
        "{} {}",
        view::design::day(millis),
        view::design::clock(millis)
    )
}

pub(crate) fn at_block(height: u64) -> String {
    format!("block {height}")
}

pub(crate) fn at_time_on_block(millis: u64, height: u64) -> String {
    format!("{} · {}", at_time(millis), at_block(height))
}
