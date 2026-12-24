//! Literal patterns matched line by line, as written or with ASCII letters folded, all of them in one
//! pass over a line, so a line costs the same for one or a hundred. One holding newlines matches the
//! lines it spans, joined by `\n` with each line's own `\r` dropped, and hits come in line order.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

use aho_corasick::AhoCorasick;
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

use ::program::{Error, invalid};

pub struct Match<At> {
    pub at: At,
    pub text: String,
    pub patterns: Vec<u32>,
}

struct Line<At> {
    at: At,
    text: String,
}

/// The patterns that span as many lines, sought together.
struct Needles {
    span: usize,
    patterns: Vec<u32>,
    automaton: AhoCorasick,
}

impl Needles {
    fn new(span: usize, needles: Vec<(u32, &str)>, fold: Fold) -> Result<Needles, Error> {
        let (patterns, needles): (Vec<u32>, Vec<&str>) = needles.into_iter().unzip();
        let automaton = AhoCorasick::builder()
            .ascii_case_insensitive(fold == Fold::Ascii)
            .build(needles)
            .map_err(|error| invalid(format!("the patterns are too many: {error}")))?;
        Ok(Needles {
            span,
            patterns,
            automaton,
        })
    }

    fn held_by(&self, text: &str) -> Vec<u32> {
        let mut held = BTreeSet::new();
        for found in self.automaton.find_overlapping_iter(text) {
            held.insert(found.pattern().as_usize());
            if held.len() == self.patterns.len() {
                break;
            }
        }
        let pattern = |at: usize| self.patterns.get(at).copied();
        held.into_iter().filter_map(pattern).collect()
    }
}

pub struct Spans<At> {
    needles: Vec<Needles>,
    window: VecDeque<Line<At>>,
}

impl<At: Clone> Spans<At> {
    pub fn new(patterns: &[String], fold: Fold) -> Result<Self, Error> {
        let mut spans: BTreeMap<usize, Vec<(u32, &str)>> = BTreeMap::new();
        for (index, pattern) in patterns.iter().enumerate() {
            let span = pattern.split('\n').count();
            let needle = (index as u32, pattern.as_str());
            spans.entry(span).or_default().push(needle);
        }
        let needles = (spans.into_iter())
            .map(|(span, needles)| Needles::new(span, needles, fold))
            .collect::<Result<_, Error>>()?;
        Ok(Spans {
            needles,
            window: VecDeque::new(),
        })
    }

    fn most(&self) -> usize {
        self.needles.last().map_or(1, |needles| needles.span)
    }

    pub fn kept(&self) -> usize {
        self.most() - 1
    }

    pub fn searches_a_line(&self) -> usize {
        self.needles.len()
    }

    pub fn lines_searched_a_line(&self) -> usize {
        self.needles.iter().map(|needles| needles.span).sum()
    }

    pub fn line(&mut self, at: At, text: &str) -> Vec<Match<At>> {
        self.window.push_back(Line {
            at,
            text: text.to_owned(),
        });
        if self.window.len() < self.most() {
            return Vec::new();
        }
        let found = self.judged();
        self.window.pop_front();
        found
    }

    pub fn gap(&mut self) -> Vec<Match<At>> {
        let mut found = Vec::new();
        while !self.window.is_empty() {
            found.extend(self.judged());
            self.window.pop_front();
        }
        found
    }

    fn judged(&self) -> Vec<Match<At>> {
        let Some(first) = self.window.front() else {
            return Vec::new();
        };
        let lines = self.window.len();
        let within = |needles: &&Needles| needles.span <= lines;
        let found = self
            .needles
            .iter()
            .take_while(within)
            .filter_map(|needles| {
                let text = self.joined(needles.span);
                let patterns = needles.held_by(&text);
                (!patterns.is_empty()).then(|| Match {
                    at: first.at.clone(),
                    text: text.into_owned(),
                    patterns,
                })
            });
        found.collect()
    }

    fn joined(&self, span: usize) -> Cow<'_, str> {
        let mut lines = self.window.iter().take(span).map(|line| line.text.as_str());
        if span == 1 {
            return Cow::Borrowed(lines.next().unwrap_or_default());
        }
        let lines: Vec<&str> = lines
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .collect();
        Cow::Owned(lines.join("\n"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub enum Fold {
    Exact,
    Ascii,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(patterns: &[&str], fold: Fold, lines: &[&str]) -> Vec<(usize, String, Vec<u32>)> {
        let patterns: Vec<String> = patterns.iter().map(|each| each.to_string()).collect();
        let mut spans = Spans::new(&patterns, fold).unwrap();
        let mut found = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            found.extend(spans.line(at, line));
        }
        found.extend(spans.gap());
        let told = |found: Match<usize>| (found.at, found.text, found.patterns);
        found.into_iter().map(told).collect()
    }

    #[test]
    fn a_line_names_each_pattern_it_holds_inside_another_or_asked_twice() {
        let patterns = ["wire::Leg", "Leg", "leg", "e::L", "Leg", "legs"];
        let line = "a wire::Leg, a wire::Leg";
        assert_eq!(
            found(&patterns, Fold::Exact, &[line]),
            [(0, line.to_owned(), vec![0, 1, 3, 4])]
        );
        assert_eq!(
            found(&patterns, Fold::Ascii, &[line]),
            [(0, line.to_owned(), vec![0, 1, 2, 3, 4])]
        );
    }

    #[test]
    fn hundreds_of_patterns_are_told_apart() {
        let named: Vec<String> = (0..700).map(|n| format!("name_{n}_")).collect();
        let patterns: Vec<&str> = named.iter().map(String::as_str).collect();
        let lines = ["name_7_ and name_699_", "name_7 alone", "name_70_"];
        assert_eq!(
            found(&patterns, Fold::Exact, &lines),
            [
                (0, lines[0].to_owned(), vec![7, 699]),
                (2, lines[2].to_owned(), vec![70]),
            ]
        );
    }

    #[test]
    fn spans_are_joined_without_their_line_ends_and_judged_to_the_last_line() {
        let lines = ["fn a() {\r", "}\r", "fn a() {"];
        assert_eq!(
            found(&["fn a() {\n}", "fn a"], Fold::Exact, &lines),
            [
                (0, lines[0].to_owned(), vec![1]),
                (0, "fn a() {\n}".to_owned(), vec![0]),
                (2, lines[2].to_owned(), vec![1]),
            ]
        );
    }
}
