//! A document as every view draws it and every mail is written: [`Block`]s of rich [`Text`], with no
//! drawing and no parser of its own.
use std::ops::Range;

pub mod labels;

/// One block of a document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A heading of this level, 1 the highest.
    Heading(usize, Text),
    Paragraph(Text),
    /// An item of a list, with the lists under it among its blocks.
    Item(Marker, Vec<Block>),
    /// Code in this language, which may be blank.
    Code(String, String),
    Quote(Vec<Block>),
    Rule,
    /// Rows of cells, the header row first; a row may lack its last cells.
    Table(Vec<Vec<Text>>),
}

/// What stands before an item of a list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    /// `•`, `3.` or a footnote's `[1]`.
    Sign(String),
    /// A task's box, which is drawn as a tick and never typed.
    Task { done: bool },
}

/// One run of prose and its marked ranges, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub runs: Vec<(Range<usize>, Marks)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub bold: bool,
    pub italic: bool,
    pub strike: bool,
    pub code: bool,
    /// A picture's words or a footnote's number, drawn muted.
    pub quiet: bool,
    pub link: Option<String>,
}

impl Text {
    /// Adds words at the end, a run of their own unless they are unmarked.
    pub fn push(&mut self, words: &str, marks: Marks) {
        let start = self.text.len();
        self.text.push_str(words);
        if marks != Marks::default() {
            self.runs.push((start..self.text.len(), marks));
        }
    }

    pub fn append(&mut self, more: Text) {
        let from = self.text.len();
        self.text.push_str(&more.text);
        let runs = more.runs.into_iter();
        self.runs
            .extend(runs.map(|(range, marks)| (from + range.start..from + range.end, marks)));
    }

    /// The text without its leading and trailing whitespace, each run cut to what is left of it.
    pub fn trimmed(&self) -> Text {
        let start = self.text.len() - self.text.trim_start().len();
        let end = start + self.text.trim().len();
        let runs = self.runs.iter().filter_map(|(range, marks)| {
            let cut = range.start.clamp(start, end) - start..range.end.clamp(start, end) - start;
            (!cut.is_empty()).then(|| (cut, marks.clone()))
        });
        Text {
            text: self.text[start..end].to_owned(),
            runs: runs.collect(),
        }
    }

    pub fn truncate(&mut self, at: usize) {
        self.text.truncate(at);
        while self.runs.pop_if(|(range, _)| range.start >= at).is_some() {}
        if let Some((range, _)) = self.runs.last_mut() {
            range.end = range.end.min(at);
        }
    }

    pub fn after(&self, at: usize) -> Text {
        let runs = self.runs.iter().filter(|(range, _)| range.end > at);
        let runs =
            runs.map(|(range, marks)| (range.start.max(at) - at..range.end - at, marks.clone()));
        Text {
            text: self.text[at..].to_owned(),
            runs: runs.collect(),
        }
    }

    /// Its words from first to last, each piece with its marks.
    pub fn pieces(&self) -> Vec<(&str, Marks)> {
        let mut pieces = Vec::with_capacity(self.runs.len() * 2 + 1);
        let mut at = 0;
        for (range, marks) in &self.runs {
            pieces.push((&self.text[at..range.start], Marks::default()));
            pieces.push((&self.text[range.clone()], marks.clone()));
            at = range.end;
        }
        pieces.push((&self.text[at..], Marks::default()));
        pieces.retain(|(words, _)| !words.is_empty());
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Marks {
        Marks {
            bold: true,
            ..Marks::default()
        }
    }

    #[test]
    fn trimming_cuts_each_run_to_what_is_left() {
        let mut text = Text::default();
        text.push(" ", Marks::default());
        text.push(" total", bold());
        text.push(" (all) ", Marks::default());
        text.push("  ", bold());
        let trimmed = text.trimmed();
        assert_eq!(trimmed.text, "total (all)");
        assert_eq!(trimmed.runs, vec![(0..5, bold())]);
    }

    #[test]
    fn what_is_appended_keeps_its_marks_and_reads_in_pieces() {
        let mut text = Text::default();
        text.push("See ", Marks::default());
        let mut more = Text::default();
        more.push("the ", Marks::default());
        more.push("log", bold());
        text.append(more);
        let plain = Marks::default();
        assert_eq!(text.pieces(), [("See the ", plain), ("log", bold())]);
        assert_eq!(text.after(9).pieces(), [("og", bold())]);
        text.truncate(9);
        assert_eq!(
            text.pieces(),
            [("See the ", Marks::default()), ("l", bold())]
        );
        text.truncate(8);
        assert!(text.runs.is_empty());
    }
}
