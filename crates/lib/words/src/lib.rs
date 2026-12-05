//! How search cuts text into words: NFC and case folded, a run of letters and digits one word, and
//! a letter of a script written without spaces kept a pair of characters at a time.
mod unspaced;

use std::collections::BTreeSet;

use unicode_normalization::UnicodeNormalization;

use crate::unspaced::{UNSPACED_LETTERS, UNSPACED_MARKS};

pub fn fold(text: &str) -> String {
    text.nfc().collect::<String>().to_lowercase()
}

pub fn search_terms(text: &str) -> Vec<String> {
    fold(text).split_whitespace().map(str::to_owned).collect()
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    Between,
    Unspaced,
    Spaced,
    Alone,
}

fn listed(table: &[(char, char)], c: char) -> bool {
    let at = table.partition_point(|(_, last)| *last < c);
    table.get(at).is_some_and(|(first, _)| *first <= c)
}

fn class(c: char) -> Class {
    let separates = c.is_whitespace() || c.is_ascii_punctuation() || c.is_control();
    if separates {
        return Class::Between;
    }
    if listed(&UNSPACED_MARKS, c) {
        return Class::Unspaced;
    }
    if !c.is_alphanumeric() {
        return Class::Alone;
    }
    match listed(&UNSPACED_LETTERS, c) {
        true => Class::Unspaced,
        false => Class::Spaced,
    }
}

fn classed(folded: &str) -> Vec<(usize, usize, Class)> {
    let classes = (folded.char_indices()).map(|(at, c)| (at, at + c.len_utf8(), class(c)));
    classes.collect()
}

pub fn pieces(folded: &str) -> Vec<(&str, bool)> {
    let classes = classed(folded);
    let class_at = |at: usize| classes.get(at).map(|(_, _, class)| *class);
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(&(start, end, class)) = classes.get(at) {
        match class {
            Class::Between => {}
            Class::Alone => found.push((&folded[start..end], true)),
            Class::Spaced => {
                let mut last = at;
                while class_at(last + 1) == Some(Class::Spaced) {
                    last += 1;
                }
                found.push((&folded[start..classes[last].1], true));
                at = last;
            }
            Class::Unspaced => match class_at(at + 1) == Some(Class::Unspaced) {
                true => found.push((&folded[start..classes[at + 1].1], true)),
                false => found.push((&folded[start..end], false)),
            },
        }
        at += 1;
    }
    found
}

/// The words a search asks for: each whole one, and the starts of the last and of a lone letter.
pub struct Wanted {
    whole: BTreeSet<String>,
    starts: BTreeSet<String>,
}

pub fn wanted(terms: &[String]) -> Result<Wanted, String> {
    let mut asked: Vec<(String, bool)> = Vec::new();
    for term in terms {
        let before = asked.len();
        let found = pieces(term).into_iter();
        asked.extend(found.map(|(piece, whole)| (piece.to_owned(), whole)));
        if asked.len() == before {
            return Err(format!("{term} has no word to search for"));
        }
    }
    let last = asked.pop().map(|(piece, _)| piece);
    let (whole, started): (Vec<_>, Vec<_>) = asked.into_iter().partition(|(_, whole)| *whole);
    let whole: BTreeSet<String> = whole.into_iter().map(|(piece, _)| piece).collect();
    let covered = |start: &String| whole.iter().any(|word| word.starts_with(start.as_str()));
    let starts = (started.into_iter().map(|(piece, _)| piece))
        .chain(last)
        .filter(|start| !covered(start))
        .collect();
    Ok(Wanted { whole, starts })
}

impl Wanted {
    pub fn held_by(&self, folded: &str) -> bool {
        let held: BTreeSet<&str> = pieces(folded).into_iter().map(|(word, _)| word).collect();
        let whole = self.whole.iter().all(|word| held.contains(word.as_str()));
        let starts = self.starts.iter().all(|start| {
            let next = held.range::<&str, _>(start.as_str()..).next();
            next.is_some_and(|word| word.starts_with(start.as_str()))
        });
        whole && starts
    }

    pub fn lists(&self) -> Lists {
        match self.whole.is_empty() {
            true => Lists::Starting(self.starts.iter().cloned().collect()),
            false => Lists::Words(self.whole.iter().cloned().collect()),
        }
    }
}

/// The index lists a search walks.
pub enum Lists {
    /// One list per whole word.
    Words(Vec<String>),
    /// One list per start, holding every word that begins with it.
    Starting(Vec<String>),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaced_words_stay_whole_and_unspaced_letters_go_a_pair_at_a_time() {
        let folded = fold("J-371 듣기를 Ferry");
        let expected = [
            ("j", true),
            ("371", true),
            ("듣기", true),
            ("기를", true),
            ("를", false),
            ("ferry", true),
        ];
        assert_eq!(pieces(&folded), expected);
    }

    #[test]
    fn the_last_word_of_a_search_is_a_start() {
        let asked = wanted(&search_terms("Rust fer")).unwrap();
        assert!(asked.held_by(&fold("rust ferry")));
        assert!(!asked.held_by(&fold("rusty ferry")));
        assert!(wanted(&search_terms("->")).is_err());
    }
}
