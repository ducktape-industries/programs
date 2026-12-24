//! Every word Pages shows, in one place.
use view::design;
use view::host::Ended;

pub(crate) const NAME: &str = "Pages";
pub(crate) const PAGES: &str = "Pages";
pub(crate) const NEW_PAGE: &str = "New page";
pub(crate) const SEARCH: &str = "Search pages";
pub(crate) const SHARED: &str = "Shared";
pub(crate) const MINE: &str = "Mine";
pub(crate) const NONE_YET: &str = "No pages here yet";
pub(crate) const NO_PAGES_MATCH: &str = "No pages match";
pub(crate) const MORE_FOUND: &str = "More results";
pub(crate) const MORE_PAGES: &str = "Show more pages";
pub(crate) const TRY_AGAIN: &str = "Try again";
pub(crate) const UNTITLED: &str = "Untitled";

pub(crate) fn shown_title(title: &str) -> String {
    match title.is_empty() {
        true => UNTITLED.to_owned(),
        false => title.to_owned(),
    }
}

pub(crate) const SAVED: &str = "Saved";
pub(crate) const EDITED: &str = "Edited";
pub(crate) const SAVING: &str = "Saving";
pub(crate) const COMMENTS: &str = "Comments";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const REMOVED: &str = "Removed";
pub(crate) const ADDED: &str = "Added";
pub(crate) const COMMENT: &str = "Comment";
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
pub(crate) const RESIZE_COLUMN: &str = "Resize the column";
pub(crate) const GONE: &str = "This page no longer exists";
pub(crate) const NEVER_LANDED: &str = "The last edit never reached the network";
pub(crate) const MAY_HAVE_LANDED: &str =
    "Someone changed the same words before it was known whether yours were saved, so look first";

pub(crate) fn left_unsaved(title: &str, why: &str) -> String {
    let why = why.trim_end_matches('.');
    format!("{title} was not saved: {why}. Open it to find what you wrote and save it again.")
}

/// Why what was asked of a program was not done, or that nobody can tell.
pub(crate) fn not_done(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Refused(refusal) | Ended::Unsent(refusal) => Some(design::sentence(refusal)),
        ended => design::ended(ended),
    }
}

pub(crate) const OPEN_PAGE: &str = "Open page";
pub(crate) const SUB_PAGE: &str = "Sub-page";
pub(crate) const EMBED: &str = "Embed";
pub(crate) const COPY_MARKDOWN: &str = "Copy as markdown";
pub(crate) const COPIED: &str = "Copied";
pub(crate) const MORE_ACTIONS: &str = "More actions";
pub(crate) const PAGE_ACTIONS: &str = "Page actions";

pub(crate) const WIDE: &str = "Wide page";
pub(crate) const DELETE_PAGE: &str = "Delete page";
pub(crate) const DELETE_ASK: &str =
    "Delete this page? The pages under it are not deleted. A deleted page can't be restored.";
pub(crate) const SLIDE_TO_DELETE: &str = "Slide to delete";
pub(crate) const DELETING: &str = "Deleting";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const PAGE_DELETED: &str = "The page was deleted";
pub(crate) const BLOCK: &str = "Block";
pub(crate) const WRITE_AT_END: &str = "Write at the end of the page";

pub(crate) fn pages_under(title: &str) -> String {
    format!("Pages under {title}")
}

pub(crate) const CONTENTS: &str = "Contents";

pub(crate) fn editing_here(name: &str) -> String {
    format!("{name} is editing in this section")
}

pub(crate) fn written_by(name: &str) -> String {
    format!("Written by {name}")
}

pub(crate) fn byline(author: &str, changer: Option<&str>) -> String {
    match changer {
        Some(changer) => format!("Written by {author} · changed by {changer}"),
        None => written_by(author),
    }
}

pub(crate) fn commented(name: &str) -> String {
    format!("{name} commented")
}

pub(crate) fn editing(name: &str) -> String {
    format!("{name} is editing this block")
}

pub(crate) fn reading(name: &str) -> String {
    format!("{name} is reading here")
}

pub(crate) fn also_here(names: &[String]) -> String {
    format!("Also here: {}", names.join(", "))
}

pub(crate) const HIDE_MY_PLACE: &str = "Hide where I am from others";
pub(crate) const SHOW_MY_PLACE: &str = "Show others where I am";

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

pub(crate) fn on_blocks(n: usize) -> String {
    match n {
        1 => "Nothing on the page yet. 1 comment on its blocks: open a block's count to read it."
            .to_owned(),
        n => format!(
            "Nothing on the page yet. {n} comments on its blocks: open a block's count to read them."
        ),
    }
}

pub(crate) const DISCUSSION: &str = "Discussion";
pub(crate) const RESIZE_SIDE: &str = "Resize the side panel";
pub(crate) const RESIZE_COMMENTS: &str = "Resize the comments";
pub(crate) const FIND_IN_PAGE: &str = "Find in page";
