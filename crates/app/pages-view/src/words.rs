//! Every word Pages shows, in one place.
use pages_contract::Kind;
use view::design;
use view::host::Ended;

use crate::history::Content;

pub(crate) const NAME: &str = "Pages";
pub(crate) const PAGES: &str = "Pages";
pub(crate) const NEW_PAGE: &str = "New page";
pub(crate) const SEARCH: &str = "Search pages";
pub(crate) const CLEAR_SEARCH: &str = "Clear search";
pub(crate) const SHARED: &str = "Shared";
pub(crate) const MINE: &str = "Mine";
pub(crate) const NONE_YET: &str = "No pages here yet";
pub(crate) const READING_PAGES: &str = "Reading the pages";
pub(crate) const READING_PAGE: &str = "Reading the page";
pub(crate) const SEARCHING: &str = "Searching";
pub(crate) const NO_PAGES_MATCH: &str = "No pages match";
pub(crate) const MORE_PAGES: &str = "Show more pages";
pub(crate) const TRY_AGAIN: &str = "Try again";
pub(crate) const UNTITLED: &str = pages_contract::UNTITLED;

pub(crate) fn shown_title(title: &str) -> String {
    pages_contract::called(title).to_owned()
}

pub(crate) const SAVED: &str = "Saved";
pub(crate) const EDITED: &str = "Edited";
pub(crate) const SAVING: &str = "Saving";
pub(crate) const COMMENTS: &str = "Comments";
pub(crate) const CLOSE: &str = "Close";
pub(crate) const REMOVED: &str = "Removed";
pub(crate) const ADDED: &str = "Added";
pub(crate) const ADDED_AND_REMOVED: &str = "Added, then removed";
pub(crate) const COMMENT: &str = "Comment";
pub(crate) const HISTORY: &str = "History";
pub(crate) const NO_HISTORY: &str = "No edits yet";
pub(crate) const FREEZE_NOTE: &str = "What this version is, @name to tell someone";
pub(crate) const SINCE: &str = "Changes since";
pub(crate) const NEW: &str = "New";
pub(crate) const VIEW: &str = "View";
pub(crate) const BACK: &str = "Back";
pub(crate) const TURN_INTO: &str = "Turn into";
pub(crate) const BOLD: &str = "Bold";
pub(crate) const ITALIC: &str = "Italic";
pub(crate) const STRIKE: &str = "Strikethrough";
pub(crate) const CODE: &str = "Code";
pub(crate) const LINK: &str = "Link";
pub(crate) const LINK_ADDRESS: &str = "Link address";
pub(crate) const COPY_LINK: &str = "Copy link address";
pub(crate) const CHANGE_LINK: &str = "Change link";
pub(crate) const UNLINK: &str = "Remove link";
pub(crate) const LIST: &str = "Bulleted list";
pub(crate) const TODO: &str = "To-do";
pub(crate) const ADD_BLOCK: &str = "Add a block";
pub(crate) const ADD_ROW: &str = "Add row";
pub(crate) const ADD_COLUMN: &str = "Add column";
pub(crate) const DELETE_ROW: &str = "Delete row";
pub(crate) const DELETE_COLUMN: &str = "Delete column";
pub(crate) const UNDO_DELETE: &str = "Undo delete";
pub(crate) const UNDO: &str = "Undo";
pub(crate) const BLOCKS: &str = "Blocks";
pub(crate) const DRAG_TO_CHOOSE: &str = "Drag from here to choose blocks";
pub(crate) const PAGES_TO_LINK: &str = "Pages to link";
pub(crate) const PEOPLE: &str = "People";
pub(crate) const NO_MATCH: &str = "Nothing matches";
pub(crate) const TYPE_HERE: &str = "Type / for blocks, @ for people, [[ for pages";
pub(crate) const IN_YOUR_OWN_WORDS: &str = "In your own words";

pub(crate) fn ask_to_write_it(agent: &str) -> String {
    format!("Or ask {agent} to write it")
}

pub(crate) fn say_what_to_keep(agent: &str) -> String {
    format!("Write @{agent} and what you want on this page.")
}

pub(crate) const TITLE: &str = "Title";
pub(crate) const RESIZE_COLUMN: &str = "Resize the column";
pub(crate) const SCROLL_TABLE: &str = "Scroll the table sideways";
pub(crate) const GONE: &str = "This page no longer exists";
pub(crate) const NOTHING_WRITTEN: &str = "Nothing is written here yet";
pub(crate) const GONE_HINT: &str = "It was deleted, or its link is wrong.";
pub(crate) const NEVER_LANDED: &str = "The last edit never reached the network";
pub(crate) const MAY_HAVE_LANDED: &str =
    "Someone changed the same words before it was known whether yours were saved, so look first";

pub(crate) fn left_unsaved(title: &str, why: &str) -> String {
    let why = design::clause(why);
    format!("{title} was not saved: {why}. Open it to find what you wrote and save it again.")
}

/// Why what was asked of a program was not done, or that nobody can tell.
pub(crate) fn not_done(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Refused(refusal) | Ended::Unsent(refusal) => Some(design::sentence(refusal)),
        ended => design::ended(ended),
    }
}

pub(crate) fn opens(name: &str) -> String {
    format!("Open {name}")
}

pub(crate) const SUB_PAGE: &str = "Sub-page";
pub(crate) const EMBED: &str = "Embed";
pub(crate) const COPY_MARKDOWN: &str = "Copy as markdown";
pub(crate) const COPIED: &str = "Copied";
pub(crate) const NOTHING_TO_PASTE: &str = "The clipboard gave no text or picture to paste";
pub(crate) const COPY_CODE: &str = "Copy code";
pub(crate) const MORE_ACTIONS: &str = "More actions";
pub(crate) const PAGE_ACTIONS: &str = "Page actions";

pub(crate) const WIDE: &str = "Wide page";
pub(crate) const DELETE_PAGE: &str = "Delete page";
pub(crate) const DELETE_ASK: &str = "Delete this page? The pages under it are not deleted.";
pub(crate) const SLIDE_TO_DELETE: &str = "Slide to delete";
pub(crate) const DELETING: &str = "Deleting";
pub(crate) const CANCEL: &str = "Cancel";
pub(crate) const PAGE_DELETED: &str = "The page was deleted";

pub(crate) fn kind(kind: &Kind) -> String {
    match kind {
        Kind::Title => TITLE.to_owned(),
        Kind::Paragraph => "Text".to_owned(),
        Kind::Heading(level) => format!("Heading {level}"),
        Kind::Bullet { .. } => LIST.to_owned(),
        Kind::Numbered { number, .. } => format!("Numbered list, {number}"),
        Kind::Todo { .. } => TODO.to_owned(),
        Kind::Quote => "Quote".to_owned(),
        Kind::Callout(kind) if kind == "NOTE" => "Callout".to_owned(),
        Kind::Callout(kind) => format!("Callout, {}", kind.to_lowercase()),
        Kind::Toggle { .. } => "Toggle".to_owned(),
        Kind::Code { lang } if lang.is_empty() => CODE.to_owned(),
        Kind::Code { lang } => format!("{CODE}, {lang}"),
        Kind::Divider => "Divider".to_owned(),
        Kind::Table { .. } | Kind::SizedTable { .. } | Kind::Row | Kind::Cell => TABLE.to_owned(),
        Kind::Image { .. } => IMAGE.to_owned(),
        Kind::Raw => "Markdown".to_owned(),
        Kind::Embed { .. } => EMBED.to_owned(),
    }
}

const TABLE: &str = "Table";
pub(crate) const IMAGE: &str = "Image";
pub(crate) const NOT_SHOWN: &str = "This picture can't be shown here";
pub(crate) const NO_PICTURE_YET: &str = "No picture here yet";
pub(crate) const CHOOSE_PICTURE: &str = "Choose a picture";
pub(crate) const PUT_CLOSED: &str = "The upload stopped before the network held the picture";
pub(crate) const NO_PICTURE_HERE: &str = "Pictures can't go in this page yet. Only you can open it, but everyone on the network could open the picture.";
pub(crate) const NOT_YOUR_PAGE: &str =
    "Only the person whose page this is can put a picture in it.";

pub(crate) fn going_up(name: &str) -> String {
    format!("{name} is going up")
}

pub(crate) fn did_not_go_up(name: &str, why: &str) -> String {
    format!("{name} did not go up: {}.", design::clause(why))
}

pub(crate) fn did_not_go_up_to(title: &str, name: &str, why: &str) -> String {
    format!("{name} did not go up to {title}: {}.", design::clause(why))
}

pub(crate) fn left_before(names: &[String]) -> String {
    format!("The page was left before {} could go in.", names.join(", "))
}

pub(crate) fn not_pictures(names: &[String]) -> String {
    let are_none = match names {
        [name] => format!("{name} is not a picture a page shows"),
        names => format!("{} are not pictures a page shows", names.join(", ")),
    };
    format!("{are_none}. A page shows PNG, JPEG, GIF, WebP and BMP.")
}

pub(crate) fn put_in_a_page(name: &str) -> String {
    format!("Put {name} in a page")
}

pub(crate) fn out_of_a_page(name: &str) -> String {
    format!("Take out {name}, whose place in its page is gone")
}

pub(crate) fn block(kind: &str, text: &str) -> String {
    match text.trim() {
        "" => kind.to_owned(),
        text => format!("{kind}, {text}"),
    }
}

pub(crate) fn chosen(block: String, count: usize) -> String {
    match count {
        0 | 1 => block,
        many => design::heard([block, format!("{} chosen", blocks(many))]),
    }
}

pub(crate) fn changed(before: Option<&Content>, after: Option<&Content>) -> [String; 2] {
    let is_wordless = |held: &Content| held.text.trim().is_empty();
    let both = [before, after];
    if both.iter().flatten().all(|held| is_wordless(held)) {
        return both.map(|held| held.map(|held| wordless(&held.kind)).unwrap_or_default());
    }
    both.map(|held| held.map(|held| held.text.clone()).unwrap_or_default())
}

fn wordless(kind: &Kind) -> String {
    match kind {
        Kind::Paragraph => "Empty line".to_owned(),
        Kind::Row => "Table row".to_owned(),
        Kind::Cell => "Table cell".to_owned(),
        kind => self::kind(kind),
    }
}

pub(crate) fn or_kind(text: &str, kind: &Kind) -> String {
    match text.trim() {
        "" => self::kind(kind),
        text => text.to_owned(),
    }
}

pub(crate) fn table_row(line: usize, lines: usize) -> String {
    format!("{TABLE}, row {} of {lines}", line + 1)
}

pub(crate) fn cell(line: usize, column: usize, head: &str) -> String {
    let (row, column) = (line + 1, column + 1);
    match (line, head.trim()) {
        (0, _) => format!("Head of column {column}"),
        (_, "") => format!("Row {row}, column {column}"),
        (_, head) => format!("{head}, row {row}"),
    }
}

pub(crate) fn moved_under(above: Option<&str>) -> String {
    match above {
        Some(above) => format!("Moved under {above}"),
        None => "Moved to the top".to_owned(),
    }
}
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

pub(crate) fn said_on(name: &str, block: &str, opening: &str) -> String {
    format!("{name} commented on {block}: {opening}")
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

pub(crate) fn comments(n: usize) -> String {
    match n {
        1 => "1 comment".to_owned(),
        n => format!("{n} comments"),
    }
}

pub(crate) fn new_page_in(place: &str) -> String {
    format!("{NEW_PAGE} in {place}")
}

pub(crate) fn again_in(place: &str) -> String {
    format!("{TRY_AGAIN} to read {place}")
}

pub(crate) fn on(says: &str, block: &str) -> String {
    format!("{says} on {block}")
}

pub(crate) fn version(n: u64) -> String {
    format!("v{n}")
}

pub(crate) fn view_version(n: u64) -> String {
    format!("{VIEW} {}", version(n))
}

pub(crate) fn since_version(n: u64) -> String {
    format!("{SINCE} {}", version(n))
}

pub(crate) fn reading_since(n: u64) -> String {
    format!("Reading what changed since {}", version(n))
}

pub(crate) fn found_since(n: u64, changed: usize, is_edited: bool) -> String {
    let version = version(n);
    match (changed, is_edited) {
        (0, false) => format!("Nothing has changed since {version}"),
        (0, true) => format!("Nothing still on the page has changed since {version}"),
        (some, _) => format!("{} changed since {version}", blocks(some)),
    }
}

pub(crate) fn open_run(who: &str, blocks: &str) -> String {
    format!("{who}, {blocks}: show what changed")
}

pub(crate) fn go_to_change(said: &str) -> String {
    format!("{said}: go to it in the page")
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
