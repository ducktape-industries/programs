//! Every word Pages shows, in one place.
use pages_contract::Kind;
use view::Words;
use view::design;
use view::host::Ended;

use crate::history::Content;
use crate::talk_line::COUNTED;

pub(crate) const PAGES: Words = crate::sentences::pages;
pub(crate) const NEW_PAGE: Words = crate::sentences::new_page;
pub(crate) const SEARCH: Words = crate::sentences::search_pages;
pub(crate) const CLEAR_SEARCH: Words = crate::sentences::clear_search;
pub(crate) const WORKSPACE: Words = crate::sentences::workspace;
pub(crate) const MINE: Words = crate::sentences::mine;
pub(crate) const NONE_YET: Words = crate::sentences::no_pages_here_yet;
pub(crate) const READING_PAGES: Words = crate::sentences::reading_pages;
pub(crate) const READING_PAGE: Words = crate::sentences::reading_page;
pub(crate) const SEARCHING: Words = crate::sentences::searching;
pub(crate) const NO_PAGES_MATCH: Words = crate::sentences::no_pages_match;
pub(crate) const MORE_PAGES: Words = crate::sentences::show_more_pages;
pub(crate) const TRY_AGAIN: Words = crate::sentences::try_again;
pub(crate) const UNTITLED: Words = crate::sentences::untitled;

pub(crate) fn shown_title(title: &str) -> String {
    match title.trim().is_empty() {
        true => UNTITLED.to_owned(),
        false => title.to_owned(),
    }
}

pub(crate) const SAVED: Words = crate::sentences::saved;
pub(crate) const EDITED: Words = crate::sentences::edited;
pub(crate) const SAVING: Words = crate::sentences::saving;
pub(crate) const COMMENTS: Words = crate::sentences::comments;
pub(crate) const CLOSE: Words = crate::sentences::close;
pub(crate) const REMOVED: Words = crate::sentences::removed;
pub(crate) const ADDED: Words = crate::sentences::added;
pub(crate) const ADDED_AND_REMOVED: Words = crate::sentences::added_then_removed;
pub(crate) const COMMENT: Words = crate::sentences::comment;
pub(crate) const HISTORY: Words = crate::sentences::history;
pub(crate) const NO_HISTORY: Words = crate::sentences::no_edits_yet;
pub(crate) const FREEZE_NOTE: Words = crate::sentences::what_this_version_is_name;
pub(crate) const NEW: Words = crate::sentences::new;
pub(crate) const BACK: Words = crate::sentences::back;
pub(crate) const TURN_INTO: Words = crate::sentences::turn_into;
pub(crate) const BOLD: Words = crate::sentences::bold;
pub(crate) const ITALIC: Words = crate::sentences::italic;
pub(crate) const STRIKE: Words = crate::sentences::strikethrough;
pub(crate) const CODE: Words = crate::sentences::code;
pub(crate) const LINK: Words = crate::sentences::link;
pub(crate) const LINK_ADDRESS: Words = crate::sentences::link_address;
pub(crate) const COPY_LINK: Words = crate::sentences::copy_link_address;
pub(crate) const CHANGE_LINK: Words = crate::sentences::change_link;
pub(crate) const UNLINK: Words = crate::sentences::remove_link;
pub(crate) const LIST: Words = crate::sentences::bulleted_list;
pub(crate) const TODO: Words = crate::sentences::to_do;
pub(crate) const ADD_BLOCK: Words = crate::sentences::add_block;
pub(crate) const ADD_ROW: Words = crate::sentences::add_row;
pub(crate) const ADD_COLUMN: Words = crate::sentences::add_column;
pub(crate) const DELETE_ROW: Words = crate::sentences::delete_row;
pub(crate) const DELETE_COLUMN: Words = crate::sentences::delete_column;
pub(crate) const UNDO_DELETE: Words = crate::sentences::undo_delete;
pub(crate) const UNDO: Words = crate::sentences::undo;
pub(crate) const BLOCKS: Words = crate::sentences::blocks;
pub(crate) const DRAG_TO_CHOOSE: Words = crate::sentences::drag_from_here_to_choose;
pub(crate) const PAGES_TO_LINK: Words = crate::sentences::pages_to_link;
pub(crate) const PEOPLE: Words = crate::sentences::people;
pub(crate) const NO_MATCH: Words = crate::sentences::nothing_matches;
pub(crate) const TYPE_HERE: Words = crate::sentences::type_for_blocks_for_people;
pub(crate) const ASK_OR_SAY: Words = crate::sentences::ask_or_say_something;
pub(crate) const IN_YOUR_OWN_WORDS: Words = crate::sentences::in_your_own_words;

pub(crate) fn ask_to_write_it(agent: &str) -> String {
    say!(or_ask_agent_to_write, agent)
}

pub(crate) fn say_what_to_keep(agent: &str) -> String {
    say!(write_agent_and_what_you, agent)
}

pub(crate) const TITLE: Words = crate::sentences::title;
pub(crate) const RESIZE_COLUMN: Words = crate::sentences::resize_column;
pub(crate) const SCROLL_TABLE: Words = crate::sentences::scroll_table_sideways;
pub(crate) const GONE: Words = crate::sentences::this_page_no_longer_exists;
pub(crate) const NOTHING_WRITTEN: Words = crate::sentences::nothing_is_written_here_yet;
pub(crate) const GONE_HINT: Words = crate::sentences::it_was_deleted_or_its;
pub(crate) const NEVER_LANDED: Words = crate::sentences::last_edit_never_reached_network;
pub(crate) const KEEP_WHAT_YOU_WRITE: Words = crate::sentences::keep_what_you_write_here;
pub(crate) const MAY_HAVE_LANDED: Words = crate::sentences::someone_changed_same_words_before;

pub(crate) fn left_unsaved(title: &str, why: &str) -> String {
    let why = design::clause(why);
    say!(title_was_not_saved_why, title, why)
}

/// Why what was asked of a program was not done, or that nobody can tell.
pub(crate) fn not_done(ended: &Ended) -> Option<String> {
    match ended {
        Ended::Refused(refusal) | Ended::Unsent(refusal) => Some(design::sentence(refusal)),
        ended => design::ended(ended),
    }
}

pub(crate) fn opens(name: &str) -> String {
    say!(open_name, name)
}

pub(crate) const SUB_PAGE: Words = crate::sentences::sub_page;
pub(crate) const EMBED: Words = crate::sentences::embed;
pub(crate) const COPY_MARKDOWN: Words = crate::sentences::copy_as_markdown;
pub(crate) const COPIED: Words = crate::sentences::copied;
pub(crate) const NOTHING_TO_PASTE: Words = crate::sentences::clipboard_gave_no_text_or;
pub(crate) const COPY_CODE: Words = crate::sentences::copy_code;
pub(crate) const MORE_ACTIONS: Words = crate::sentences::more_actions;
pub(crate) const PAGE_ACTIONS: Words = crate::sentences::page_actions;

pub(crate) const LANGUAGES: Words = crate::sentences::read_in_another_language;
pub(crate) const LANGUAGE_NAMES: Words = crate::sentences::language_names;
pub(crate) const SEARCH_LANGUAGES: Words = crate::sentences::search_languages;
pub(crate) const ORIGINAL: Words = crate::sentences::original;
pub(crate) const AVAILABLE: Words = crate::sentences::language_available;
pub(crate) const ROTTEN: Words = crate::sentences::language_rotten;
pub(crate) const SHOW_ORIGINAL: Words = crate::sentences::show_original;
pub(crate) const TRANSLATE_IT: Words = crate::sentences::translate_it;
pub(crate) const ASK_AGAIN: Words = crate::sentences::ask_again_to_translate;
pub(crate) const TO_EDIT_SHOW_ORIGINAL: Words = crate::sentences::to_edit_show_original;
pub(crate) const NO_AGENT_TO_TRANSLATE: Words = crate::sentences::no_agent_to_translate;
pub(crate) const NOTHING_TO_TRANSLATE: Words = crate::sentences::nothing_to_translate;

pub(crate) fn asking_to_translate(language: &str) -> String {
    say!(asking_to_translate_into, language)
}

pub(crate) fn was_asked_to_translate(agent: &str, language: &str) -> String {
    say!(was_asked_to_translate_into, agent, language)
}

pub(crate) fn is_translating(agent: &str, language: &str) -> String {
    say!(is_translating_into, agent, language)
}

pub(crate) fn goes_on_translating(agent: &str, time: Option<&str>) -> String {
    match time {
        Some(time) => say!(goes_on_translating_at, agent, time),
        None => say!(goes_on_translating_once_there_is_room, agent),
    }
}

pub(crate) fn goes_on_translating_later(agent: &str) -> String {
    say!(goes_on_translating_later, agent)
}

pub(crate) fn stopped_translating(agent: &str) -> String {
    say!(stopped_translating, agent)
}

pub(crate) fn translated_by(language: &str, names: &str, is_short: bool) -> String {
    match is_short {
        true => say!(language_by, language, names),
        false => say!(language_translated_by, language, names),
    }
}

pub(crate) fn parts_translated(done: u64, of: u64) -> String {
    say!(parts_translated, done, of)
}

pub(crate) fn parts_changed_since(count: u64) -> String {
    say!(parts_changed_since, count)
}

pub(crate) fn not_in_language_yet(language: &str) -> String {
    say!(not_in_language_yet, language)
}

pub(crate) const WIDE: Words = crate::sentences::wide_page;
pub(crate) const DELETE_PAGE: Words = crate::sentences::delete_page;
pub(crate) const DELETE_ASK: Words = crate::sentences::delete_this_page_you_can;
pub(crate) const SLIDE_TO_DELETE: Words = crate::sentences::slide_to_delete;
pub(crate) const DELETING: Words = crate::sentences::deleting;
pub(crate) const CANCEL: Words = crate::sentences::cancel;
pub(crate) const DELETED_PAGES: Words = crate::sentences::deleted_pages;
pub(crate) const BRING_BACK: Words = crate::sentences::bring_back;
pub(crate) const OPEN: Words = crate::sentences::open;

pub(crate) fn page_deleted(title: &str) -> String {
    say!(title_was_deleted, title)
}

pub(crate) fn page_is_back(title: &str) -> String {
    say!(title_is_back, title)
}

pub(crate) fn brings_back(title: &str) -> String {
    say!(bring_back_title, title)
}

pub(crate) fn deleted_at(time: u64) -> String {
    let (day, clock) = (design::day(time), design::clock(time));
    say!(deleted_day_clock, day, clock)
}

pub(crate) fn kind(kind: &Kind) -> String {
    match kind {
        Kind::Title => TITLE.to_owned(),
        Kind::Paragraph => say!(text).to_owned(),
        Kind::Heading(level) => say!(heading_level, level),
        Kind::Bullet { .. } => LIST.to_owned(),
        Kind::Numbered { number, .. } => say!(numbered_list_number, number),
        Kind::Todo { .. } => TODO.to_owned(),
        Kind::Quote => say!(quote).to_owned(),
        Kind::Callout(kind) if kind == "NOTE" => say!(callout).to_owned(),
        Kind::Callout(kind) => say!(callout_kind, kind = kind.to_lowercase()),
        Kind::Toggle { .. } => say!(toggle).to_owned(),
        Kind::Code { lang } if lang.is_empty() => CODE.to_owned(),
        Kind::Code { lang } => format!("{CODE}, {lang}"),
        Kind::Divider => say!(divider).to_owned(),
        Kind::Table { .. } | Kind::SizedTable { .. } | Kind::Row | Kind::Cell => TABLE.to_owned(),
        Kind::Image { .. } => IMAGE.to_owned(),
        Kind::Raw => say!(markdown).to_owned(),
        Kind::Embed { .. } => EMBED.to_owned(),
    }
}

const TABLE: Words = crate::sentences::table;
pub(crate) const IMAGE: Words = crate::sentences::image;
pub(crate) const NOT_SHOWN: Words = crate::sentences::this_picture_cant_be_shown;
pub(crate) const NO_PICTURE_YET: Words = crate::sentences::no_picture_here_yet;
pub(crate) const CHOOSE_PICTURE: Words = crate::sentences::choose_picture;
pub(crate) const PUT_CLOSED: Words = crate::sentences::upload_stopped_before_network_held;
pub(crate) const NO_PICTURE_HERE: Words = crate::sentences::pictures_cant_go_in_this;
pub(crate) const NOT_YOUR_PAGE: Words = crate::sentences::only_person_whose_page_this;
const PUT: Words = Words::as_is("Put");
const IN_A_PAGE: Words = Words::as_is("in a page");
const TAKE_OUT: Words = Words::as_is("Take out");
const PLACE_GONE: Words = Words::as_is("whose place in its page is gone");

pub(crate) fn going_up(name: &str) -> String {
    say!(name_is_going_up, name)
}

pub(crate) fn did_not_go_up(name: &str, why: &str) -> String {
    let why = design::clause(why);
    say!(name_did_not_go_up, name, why)
}

pub(crate) fn did_not_go_up_to(title: &str, name: &str, why: &str) -> String {
    let why = design::clause(why);
    say!(name_did_not_go_up_to, name, title, why)
}

pub(crate) fn left_before(names: &[String]) -> String {
    let names = names.join(", ");
    say!(page_was_left_before_names, names)
}

pub(crate) fn not_pictures(names: &[String]) -> String {
    let every = names.join(", ");
    let are_none = match names {
        [name] => say!(name_is_not_picture_page, name),
        _ => say!(every_are_not_pictures_page, every),
    };
    say!(are_none_page_shows_png_jpeg, are_none)
}

pub(crate) fn put_in_a_page(name: &str) -> String {
    format!("{PUT} {name} {IN_A_PAGE}")
}

pub(crate) fn out_of_a_page(name: &str) -> String {
    format!("{TAKE_OUT} {name}, {PLACE_GONE}")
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
        many => design::heard([block, say!(many_chosen, many = blocks(many))]),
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
        Kind::Paragraph => say!(empty_line).to_owned(),
        Kind::Row => say!(table_row).to_owned(),
        Kind::Cell => say!(table_cell).to_owned(),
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
    say!(table_row_of_rows, row = line + 1, rows = lines)
}

pub(crate) fn cell(line: usize, column: usize, head: &str) -> String {
    let (row, column) = (line + 1, column + 1);
    match (line, head.trim()) {
        (0, _) => say!(head_of_column_column, column),
        (_, "") => say!(row_row_column_column, row, column),
        (_, head) => say!(head_row_row, head, row),
    }
}

pub(crate) fn moved_under(above: Option<&str>) -> String {
    match above {
        Some(above) => say!(moved_under_above, above),
        None => say!(moved_to_top).to_owned(),
    }
}
pub(crate) const WRITE_AT_END: Words = crate::sentences::write_at_end_of_page;

pub(crate) fn items_under(title: &str) -> String {
    say!(items_under_title, title)
}

pub(crate) const CONTENTS: Words = crate::sentences::contents;

pub(crate) fn editing_here(name: &str) -> String {
    say!(name_is_editing_in_this, name)
}

pub(crate) fn written_by(name: &str) -> String {
    say!(written_by_name, name)
}

pub(crate) fn byline(author: &str, changer: Option<&str>) -> String {
    match changer {
        Some(changer) => say!(written_by_author_changed_by, author, changer),
        None => written_by(author),
    }
}

pub(crate) fn said_on(name: &str, block: &str, opening: &str) -> String {
    say!(name_commented_on_block_opening, name, block, opening)
}

pub(crate) fn commented(name: &str) -> String {
    say!(name_commented, name)
}

pub(crate) fn editing(name: &str) -> String {
    say!(name_is_editing_this_block, name)
}

pub(crate) fn reading(name: &str) -> String {
    say!(name_is_reading_here, name)
}

pub(crate) fn also_here(names: &[String]) -> String {
    say!(also_here_names, names = names.join(", "))
}

pub(crate) const HIDE_MY_PLACE: Words = crate::sentences::hide_where_i_am_from;
pub(crate) const SHOW_MY_PLACE: Words = crate::sentences::show_others_where_i_am;

pub(crate) fn count(n: usize) -> String {
    n.to_string()
}

pub(crate) fn comments(n: usize) -> String {
    match n {
        1 => say!(n1_comment).to_owned(),
        n => say!(n_comments, n),
    }
}

pub(crate) fn messages(count: u64) -> String {
    match count {
        1 => say!(n1_message).to_owned(),
        COUNTED.. => say!(n_messages_or_more, n = COUNTED - 1),
        n => say!(n_messages, n),
    }
}

pub(crate) fn counted(count: u64) -> String {
    match count {
        COUNTED.. => format!("{}+", COUNTED - 1),
        n => n.to_string(),
    }
}

pub(crate) fn discussion_with(count: u64) -> String {
    say!(discussion_messages, messages = messages(count))
}

pub(crate) fn new_page_in(place: &str) -> String {
    say!(new_page_in_place, place)
}

pub(crate) fn again_in(place: &str) -> String {
    say!(try_again_to_read_place, place)
}

pub(crate) fn on(says: &str, block: &str) -> String {
    say!(says_on_block, says, block)
}

pub(crate) fn version(n: u64) -> String {
    format!("v{n}")
}

pub(crate) fn view_version(n: u64) -> String {
    say!(view_n, n = version(n))
}

pub(crate) fn since_version(n: u64) -> String {
    say!(changes_since_n, n = version(n))
}

pub(crate) fn reading_since(n: u64) -> String {
    say!(reading_what_changed_since_n, n = version(n))
}

pub(crate) fn found_since(n: u64, changed: usize, is_edited: bool) -> String {
    let version = version(n);
    match (changed, is_edited) {
        (0, false) => say!(nothing_has_changed_since_version, version),
        (0, true) => say!(nothing_still_on_page_has, version),
        (some, _) => say!(some_changed_since_version, some = blocks(some), version),
    }
}

pub(crate) fn open_run(who: &str, blocks: &str) -> String {
    say!(who_blocks_show_what_changed, who, blocks)
}

pub(crate) fn go_to_change(said: &str) -> String {
    say!(named_go_to_it_in_page, named = said)
}

pub(crate) fn freeze(n: u64) -> String {
    say!(freeze_as_v_n, n)
}

pub(crate) fn blocks(n: usize) -> String {
    match n {
        1 => say!(n1_block).to_owned(),
        n => say!(n_blocks, n),
    }
}

pub(crate) const DISCUSSION: Words = crate::sentences::discussion;
pub(crate) const RESIZE_SIDE: Words = crate::sentences::resize_side_panel;
pub(crate) const RESIZE_COMMENTS: Words = crate::sentences::resize_comments;
pub(crate) const FIND_IN_PAGE: Words = crate::sentences::find_in_page;
