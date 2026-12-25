//! The splices that take one text to another: each only over the words that differ, so what someone
//! else writes between two of them stays where it is.
use std::collections::BTreeMap;

use pages_contract::Splice;

use crate::sync::{longest_rising, splice_between};

/// Where a part of a text begins, and the part.
type Part<'a> = (usize, &'a str);

pub(crate) fn moved_by(edits: &[Splice], by: u32) -> Vec<Splice> {
    let moved = edits.iter().map(|splice| Splice {
        at: splice.at + by,
        ..splice.clone()
    });
    moved.collect()
}

fn words(text: &str) -> Vec<Part<'_>> {
    let mut end = 0;
    let words = text.split_inclusive(char::is_whitespace).map(|word| {
        let start = end;
        end += word.len();
        (start, word.trim_end())
    });
    words.filter(|(_, word)| !word.is_empty()).collect()
}

fn letters(text: &str) -> Vec<Part<'_>> {
    let letters = text.char_indices().filter(|(_, c)| !c.is_whitespace());
    let letters = letters.map(|(at, c)| (at, &text[at..at + c.len_utf8()]));
    letters.collect()
}

fn standing_once(parts: Vec<Part<'_>>) -> BTreeMap<&str, usize> {
    let mut at = BTreeMap::new();
    for (start, part) in parts {
        at.entry(part)
            .and_modify(|at| *at = None)
            .or_insert(Some(start));
    }
    let once = at.into_iter().filter_map(|(part, at)| Some((part, at?)));
    once.collect()
}

/// The parts that stand once in each text and in the same order in both: where in the old one,
/// where in the new one, and how long.
fn standing_in_both(old: &str, new: &str, parts: fn(&str) -> Vec<Part<'_>>) -> Vec<[usize; 3]> {
    let (was, now) = (standing_once(parts(old)), standing_once(parts(new)));
    let both = was.into_iter().filter_map(|(part, was)| {
        let now = *now.get(part)?;
        Some((now, was, part.len()))
    });
    let mut both: Vec<_> = both.collect();
    both.sort_unstable();
    let both: Vec<_> = (both.into_iter())
        .map(|(now, was, len)| (was, [was, now, len]))
        .collect();
    let mut standing = longest_rising(&both);
    standing.reverse();
    standing
}

/// Each made on the text the ones before it leave.
pub(crate) fn splices_between(old: &str, new: &str) -> Vec<Splice> {
    let Some(whole) = splice_between(old, new) else {
        return Vec::new();
    };
    let start = whole.at as usize;
    let (gone, put) = (&old[start..start + whole.delete as usize], &whole.insert);
    let mut standing = standing_in_both(gone, put, words);
    if standing.is_empty() {
        standing = standing_in_both(gone, put, letters);
    }
    if standing.is_empty() {
        return vec![whole];
    }
    standing.push([gone.len(), put.len(), 0]);
    let mut splices = Vec::new();
    let (mut from, mut to) = (0, 0);
    for [was, now, len] in standing {
        let between = splices_between(&gone[from..was], &put[to..now]);
        splices.extend(moved_by(&between, (start + to) as u32));
        (from, to) = (was + len, now + len);
    }
    splices
}

#[cfg(test)]
mod tests {
    use super::*;
    use pages_contract::text::apply;

    fn put(at: u32, insert: &str) -> Splice {
        Splice {
            at,
            delete: 0,
            insert: insert.into(),
        }
    }

    #[test]
    fn what_stands_between_two_places_is_in_neither_splice() {
        let both_ends = splices_between("two words here", "a two words here!");
        assert_eq!(both_ends, [put(0, "a "), put(16, "!")]);
        let in_one_word = splices_between("가나다", "x가나다y");
        assert_eq!(in_one_word, [put(0, "x"), put(10, "y")]);
        assert_eq!(splices_between("same", "same"), []);
    }

    #[test]
    fn the_splices_make_the_new_text_of_the_old_one() {
        let texts = [
            "",
            "one",
            "one two three",
            "three two one",
            "one one one",
            "a one b two c three d",
            "하나 둘 셋",
            "셋, 하나 그리고 둘",
            "\n one\n\n two ",
        ];
        for (old, new) in texts.iter().flat_map(|old| texts.map(|new| (*old, new))) {
            let mut text = old.to_owned();
            let splices = splices_between(old, new);
            apply(&mut text, &splices).expect("they fit");
            assert_eq!(text, new, "{old:?} by {splices:?}");
        }
    }
}
