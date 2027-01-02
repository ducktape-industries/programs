//! How search cuts text into words: NFC and case folded, a run of letters and digits one word, and
//! a letter of a script written without spaces kept a pair of characters at a time. [`Fit`] is the
//! one judgement of how well a row fits what was typed to find it by name, [`Index`] the words a
//! program keeps of texts of its own and the walk that finds them, and [`Sought`] what is looked for
//! in contents read through without an index.
mod budget;
mod fit;
mod index;
mod unspaced;

use std::collections::BTreeSet;
use std::ops::Range;

use unicode_normalization::{IsNormalized, UnicodeNormalization, is_nfc_quick};

pub use crate::budget::{Budget, FUEL_OF_A_BYTE_LOOKED_THROUGH};
pub use crate::fit::Fit;
pub use crate::index::Index;
use crate::unspaced::{UNSPACED_LETTERS, UNSPACED_MARKS};

// Nearly every text is composed as it comes, and to compose one costs several times what it does to
// see that it is.
pub fn fold(text: &str) -> String {
    match is_nfc_quick(text.chars()) {
        IsNormalized::Yes => text.to_lowercase(),
        IsNormalized::No | IsNormalized::Maybe => text.nfc().collect::<String>().to_lowercase(),
    }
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
    if c.is_ascii_alphanumeric() {
        return Class::Spaced;
    }
    if store::found::is_between_words(c) {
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

pub fn starts(folded: &str) -> impl Iterator<Item = usize> + '_ {
    let mut before = Class::Between;
    folded.char_indices().filter_map(move |(at, c)| {
        let class = class(c);
        let is_inside = (class == Class::Spaced) & (before == Class::Spaced);
        let is_a_start = (class != Class::Between) & !is_inside & !listed(&UNSPACED_MARKS, c);
        before = class;
        is_a_start.then_some(at)
    })
}

pub fn found_ranges(text: &str, terms: &[String]) -> Vec<Range<usize>> {
    let mut folded = String::new();
    let mut origin: Vec<Range<usize>> = Vec::new();
    for (at, character) in text.char_indices() {
        folded.extend(character.to_lowercase());
        origin.resize(folded.len(), at..at + character.len_utf8());
    }
    let mut found: Vec<Range<usize>> = terms
        .iter()
        .filter(|term| !term.is_empty())
        .flat_map(|term| {
            let origin = &origin;
            folded
                .match_indices(term.as_str())
                .map(move |(at, term)| origin[at].start..origin[at + term.len() - 1].end)
        })
        .collect();
    found.sort_by_key(|range| range.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for range in found {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged
}

pub fn excerpt(text: &str, terms: &[String]) -> (String, Vec<Range<usize>>) {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let found = found_ranges(&line, terms);
    let first = found.first().map(|range| range.start).unwrap_or(0);
    let word_start = line[..first].rfind(' ').map(|at| at + 1).unwrap_or(0);
    let lead = match word_start > 0 {
        true => "…",
        false => "",
    };
    let moved = |at: usize| at - word_start + lead.len();
    let marked = (found.into_iter())
        .map(|range| moved(range.start)..moved(range.end))
        .collect();
    (format!("{lead}{}", &line[word_start..]), marked)
}

pub fn from_the_word_found(text: &str, terms: &[String]) -> String {
    let (line, _) = excerpt(text, terms);
    program::preview::first_lines(&line, 1).concat()
}

/// The words a search asks for: each whole one, and the starts of the last and of a lone letter.
pub struct Wanted {
    whole: BTreeSet<String>,
    starts: BTreeSet<String>,
}

pub fn wanted(terms: &[String]) -> Result<Wanted, String> {
    let mut asked: Vec<(String, bool)> = (terms.iter())
        .flat_map(|term| pieces(term.as_str()))
        .map(|(piece, whole)| (piece.to_owned(), whole))
        .collect();
    let Some((last, _)) = asked.pop() else {
        return Err(format!("{} has no word to search for", terms.join(" ")));
    };
    let (whole, started): (Vec<_>, Vec<_>) = asked.into_iter().partition(|(_, whole)| *whole);
    let whole: BTreeSet<String> = whole.into_iter().map(|(piece, _)| piece).collect();
    let covered = |start: &String| whole.iter().any(|word| word.starts_with(start.as_str()));
    let starts = (started.into_iter().map(|(piece, _)| piece))
        .chain([last])
        .filter(|start| !covered(start))
        .collect();
    Ok(Wanted { whole, starts })
}

impl Wanted {
    // what a text without one of these letters in it can't hold, told without cutting it into words
    fn may_be_in(&self, folded: &str) -> bool {
        let mut asked = self.whole.iter().chain(&self.starts);
        asked.all(|piece| folded.contains(piece.as_str()))
    }

    pub fn held_by(&self, folded: &str, budget: &mut Budget) -> bool {
        if !self.may_be_in(folded) {
            return false;
        }
        budget.cut(folded);
        let held: BTreeSet<&str> = pieces(folded).into_iter().map(|(word, _)| word).collect();
        let whole = self.whole.iter().all(|word| held.contains(word.as_str()));
        let starts = self.starts.iter().all(|start| {
            let next = held.range::<&str, _>(start.as_str()..).next();
            next.is_some_and(|word| word.starts_with(start.as_str()))
        });
        whole && starts
    }

    pub fn lists(&self) -> Lists {
        Lists {
            whole: self.whole.iter().cloned().collect(),
            start: self.starts.iter().max_by_key(|start| start.len()).cloned(),
        }
    }
}

/// Several texts looked for at once in what is read through line by line, each held by a line that has
/// every word of it.
pub struct Sought(Vec<(Vec<String>, Wanted)>);

impl Sought {
    pub fn of(texts: &[String]) -> Result<Sought, String> {
        let asked = texts.iter().map(|text| {
            let terms = search_terms(text);
            let wanted = wanted(&terms)?;
            Ok((terms, wanted))
        });
        Ok(Sought(asked.collect::<Result<_, String>>()?))
    }

    /// The first line that holds each text it holds. Once the budget is spent it looks no further, so
    /// what it answers then is no answer to what it has not found.
    pub fn held_by(&self, read: &str, budget: &mut Budget) -> Vec<Line> {
        let folded = fold(read);
        let first = |(text, (terms, wanted)): (usize, &(Vec<String>, Wanted))| {
            if !wanted.may_be_in(&folded) {
                return None;
            }
            let mut holding = read.lines().zip(folded.lines()).zip(1..);
            let ((line, _), number) = holding
                .find(|((_, folded), _)| !budget.is_spent() && wanted.held_by(folded, budget))?;
            Some(Line {
                text,
                number,
                says: from_the_word_found(line, terms),
            })
        };
        self.0.iter().enumerate().filter_map(first).collect()
    }
}

/// A line that holds one of several texts: the text's place among those asked, the line's number from
/// one, and what it says from the word found on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: usize,
    pub number: u64,
    pub says: String,
}

/// What a search looks up in an index: whole words, and the start fewest words begin with.
pub struct Lists {
    pub whole: Vec<String>,
    pub start: Option<String>,
}

/// A set of words for each one a text must hold, and the word the next page starts from.
pub type Joined = (Vec<Vec<String>>, Option<String>);

impl Lists {
    pub fn of(word: String) -> Lists {
        Lists {
            whole: vec![word],
            start: None,
        }
    }

    pub fn want(&self, word: &str) -> bool {
        let is_whole = self.whole.iter().any(|whole| whole == word);
        let begins_so = |start: &str| word.starts_with(start);
        is_whole | self.start.as_deref().is_some_and(begins_so)
    }

    pub fn joined<E>(
        &self,
        first_words_starting: impl FnOnce(&str) -> Result<(Vec<String>, Option<String>), E>,
    ) -> Result<Joined, E> {
        let mut joined: Vec<Vec<String>> =
            self.whole.iter().map(|word| vec![word.clone()]).collect();
        let Some(start) = &self.start else {
            return Ok((joined, None));
        };
        let (words, more) = first_words_starting(start)?;
        if joined.is_empty() {
            return Ok((vec![words], more));
        }
        let are_all = more.is_none();
        if are_all {
            joined.push(words);
        }
        Ok((joined, None))
    }
}

pub fn starts_before(folded: &str, start: &str, from: &str, budget: &mut Budget) -> bool {
    budget.cut(folded);
    let before = |word: &str| word.starts_with(start) & (word < from);
    pieces(folded).into_iter().any(|(word, _)| before(word))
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
    fn a_text_folds_the_same_whether_its_letters_come_composed_or_in_parts() {
        let written = [
            "Café Ångström",
            "카페 여는 시각",
            "plain ASCII",
            "q\u{0307}\u{0323}",
        ];
        for text in written {
            let in_parts: String = text.nfd().collect();
            let composed: String = text.nfc().collect();
            assert_eq!(fold(&in_parts), composed.to_lowercase());
            assert_eq!(fold(&composed), composed.to_lowercase());
        }
    }

    #[test]
    fn a_text_without_the_letters_looked_for_is_not_cut_into_words() {
        let sought = Sought::of(&["submarine".to_owned()]).unwrap();
        let budget = &mut Budget::of_a_page();
        let left = budget.left();
        assert!(sought.held_by("Our\nopening hours", budget).is_empty());
        let asked = wanted(&search_terms("submarine")).unwrap();
        assert!(!asked.held_by(&fold("opening hours"), budget));
        assert_eq!(budget.left(), left);
    }

    #[test]
    fn each_text_sought_is_told_by_the_first_line_that_has_all_its_words() {
        let texts = ["영업시간", "opening hours", "hours fair", "closed"].map(str::to_owned);
        let sought = Sought::of(&texts).unwrap();
        let read =
            "# The shop\r\nOur Opening\nWe tell the opening hours here\n영업시간은 열 시부터\nfair";
        let held = sought.held_by(read, &mut Budget::of_a_page());
        let told: Vec<(usize, u64, &str)> = (held.iter())
            .map(|line| (line.text, line.number, line.says.as_str()))
            .collect();
        let expected = [
            (0, 4, "영업시간은 열 시부터"),
            (1, 3, "…opening hours here"),
        ];
        assert_eq!(told, expected);
        assert!(Sought::of(&["->".to_owned()]).is_err());
    }

    #[test]
    fn a_name_starts_at_each_word_and_at_each_letter_written_without_spaces() {
        let from = |text: &str| {
            let folded = fold(text);
            let parts = starts(&folded).map(|at| folded[at..].to_owned());
            parts.collect::<Vec<_>>()
        };
        assert_eq!(from("Ada (King)"), ["ada (king)", "king)"]);
        assert_eq!(from("김철수 A1"), ["김철수 a1", "철수 a1", "수 a1", "a1"]);
        assert_eq!(from("->"), Vec::<String>::new());
    }

    #[test]
    fn the_last_word_of_a_search_is_a_start() {
        let budget = &mut Budget::of_a_page();
        let asked = wanted(&search_terms("Rust fer")).unwrap();
        assert!(asked.held_by(&fold("rust ferry"), budget));
        assert!(!asked.held_by(&fold("rusty ferry"), budget));
        assert!(wanted(&search_terms("->")).is_err());
    }

    #[test]
    fn a_term_with_no_word_is_skipped_and_only_a_search_with_none_is_refused() {
        let budget = &mut Budget::of_a_page();
        let asked = wanted(&search_terms("Q3 - plan")).unwrap();
        assert!(asked.held_by(&fold("Q3 - planning"), budget));
        assert!(wanted(&search_terms("A & B")).is_ok());
        assert!(wanted(&search_terms("- &")).is_err());
    }

    #[test]
    fn found_ranges_name_each_term_where_it_stands_in_the_text_as_written() {
        let terms = search_terms("rules 듣기");
        let text = "The RULES of 듣기";
        let marked: Vec<&str> = (found_ranges(text, &terms).into_iter())
            .map(|range| &text[range])
            .collect();
        assert_eq!(marked, ["RULES", "듣기"]);
    }

    #[test]
    fn an_excerpt_starts_at_the_word_holding_the_first_found_term() {
        let terms = search_terms("rules");
        let (line, marked) = excerpt("the listening\nrules say", &terms);
        assert_eq!(line, "…rules say");
        assert_eq!(
            marked
                .iter()
                .map(|range| &line[range.clone()])
                .collect::<Vec<_>>(),
            ["rules"]
        );
        let long = format!("the listening\n{}", "rules say ".repeat(2000));
        let line = from_the_word_found(&long, &terms);
        assert!(line.starts_with("…rules say"));
        assert!(line.chars().count() < 1000);
        let (line, marked) = excerpt("대화에서 누가", &search_terms("대화"));
        assert_eq!(line, "대화에서 누가");
        assert_eq!(marked.len(), 1);
        assert_eq!(marked[0], 0..6);
    }
}
