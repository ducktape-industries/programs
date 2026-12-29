//! The lines of a list: what Enter goes on with at the end of one, and the dashes a press puts before the lines of the
//! selection or takes away.
use std::ops::Range;

use conversations_contract::message::{ListMarker, list_marker};
use view::{ElementId, TextField, wire};

use crate::{Rewrite, lines_of};

const BULLET: &str = "- ";

/// What Enter at the end of a list's line makes: a line with the next marker, or on a line that holds a marker alone
/// the end of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NextItem {
    pub is_numbered: bool,
    pub ends_the_list: bool,
    pub asks: Rewrite,
}

pub(crate) fn next_item(text: &str, caret: usize) -> Option<NextItem> {
    let line = lines_of(text, caret..caret);
    if line.end != caret {
        return None;
    }
    let said = &text[line.clone()];
    let item = said.trim_start_matches(' ');
    let indent = &said[..said.len() - item.len()];
    let (marker, words) = list_marker(item)?;
    let is_numbered = matches!(marker, ListMarker::Ordered(_));
    if words.is_empty() {
        let cursor = line.start;
        return Some(NextItem {
            is_numbered,
            ends_the_list: true,
            asks: Rewrite::new(line, String::new(), cursor),
        });
    }
    let next = match marker {
        ListMarker::Bullet => item[..item.len() - words.len()].to_owned(),
        ListMarker::Ordered(number) => format!("{}. ", number.checked_add(1)?),
    };
    let next = format!("\n{indent}{next}");
    let cursor = caret + next.len();
    Some(NextItem {
        is_numbered,
        ends_the_list: false,
        asks: Rewrite::new(caret..caret, next, cursor),
    })
}

// Where the words of each line of the selection begin, blank lines left out unless there is nothing else.
fn begin(text: &str, selection: Range<usize>) -> Vec<usize> {
    let lines = lines_of(text, selection);
    let mut at = lines.start;
    let mut begin = Vec::new();
    for line in text[lines.clone()].split('\n') {
        let words = line.trim_start_matches(' ');
        if !words.trim().is_empty() {
            begin.push(at + line.len() - words.len());
        }
        at += line.len() + 1;
    }
    match begin.is_empty() {
        true => vec![lines.start],
        false => begin,
    }
}

fn is_bullet(text: &str, at: usize) -> bool {
    matches!(list_marker(&text[at..]), Some((ListMarker::Bullet, _)))
}

pub(crate) fn is_listed(text: &str, selection: Range<usize>) -> bool {
    begin(text, selection)
        .into_iter()
        .all(|at| is_bullet(text, at))
}

// Each edit names its place in the text as it stands, and the host rebases it over those before it: the caret of the
// last is the one that stays.
pub(crate) fn press(field: &TextField, editor: &ElementId) -> Vec<wire::WidgetCommand> {
    let (text, selection) = (field.text(), field.selection());
    let begin = begin(&text, selection.clone());
    let takes_away = begin.iter().all(|at| is_bullet(&text, *at));
    let edit = |at: usize| {
        let caret = selection.end.max(at);
        match takes_away {
            true => {
                let marker = at..at + BULLET.len();
                let caret = caret.max(marker.end) - BULLET.len();
                field.replace(editor.clone(), marker, String::new(), None, caret)
            }
            false => field.replace(editor.clone(), at..at, BULLET, None, caret + BULLET.len()),
        }
    };
    begin.into_iter().map(edit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // `written` with its caret where the bar stands, after Enter.
    fn entered(written: &str) -> Option<String> {
        let caret = written.find('|').expect("a caret");
        let text = written.replacen('|', "", 1);
        let asks = next_item(&text, caret)?.asks;
        let mut made = asks.makes(&text);
        made.insert(asks.cursor, '|');
        Some(made)
    }

    #[test]
    fn enter_goes_on_with_the_list_it_stands_at_the_end_of_and_ends_it_on_an_empty_item() {
        for (written, next) in [
            ("- milk|", "- milk\n- |"),
            ("* milk|\nbread", "* milk\n* |\nbread"),
            ("a\n  - milk|", "a\n  - milk\n  - |"),
            ("1. milk|", "1. milk\n2. |"),
            ("1. milk\n  9. tea|", "1. milk\n  9. tea\n  10. |"),
            ("- milk\n- |", "- milk\n|"),
            ("1. milk\n  9. |", "1. milk\n|"),
        ] {
            assert_eq!(entered(written).as_deref(), Some(next), "{written:?}");
        }
        for written in [
            "milk|",
            "- mi|lk",
            "-milk|",
            "1.milk|",
            "x - milk|",
            "|",
            "--- |",
        ] {
            assert_eq!(entered(written), None, "{written:?}");
        }
    }

    #[test]
    fn the_words_of_each_line_begin_after_its_indent_and_a_blank_line_is_no_item() {
        assert_eq!(begin("milk\n\n  tea\nbread", 1..9), [0, 8]);
        assert_eq!(begin("milk\n\ntea", 5..5), [5]);
        assert!(is_listed("- milk\n\n* tea", 0..12));
        assert!(!is_listed("- milk\ntea", 0..10));
        assert!(!is_listed("1. milk", 3..3));
    }
}
