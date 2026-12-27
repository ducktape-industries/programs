//! Markdown as a document every view draws the same way: [`Block`]s of rich [`Text`] and both
//! designs' drawing ([`desktop`], [`phone`]), a pressed link handed to the caller's [`OnLink`].
//! [`parse`] (feature `parse`) reads markdown text into blocks.
pub mod desktop;
pub mod labels;
pub mod links;
#[cfg(feature = "parse")]
mod parse;
pub mod phone;
pub mod ruled;

use std::ops::Range;
use std::rc::Rc;

use view::Div;
use view::prelude::*;

#[cfg(feature = "parse")]
pub use parse::parse;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    Heading(usize, Text),
    Paragraph(Text),
    Item(Marker, Vec<Block>),
    Code(String, String),
    Quote(Vec<Block>),
    Rule,
    // the header row first
    Table(Vec<Vec<Text>>),
}

// What stands before a list item: `•`, `3.` or a footnote's `[1]`, or a task's
// box, which is drawn as the kit's tick, never typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Marker {
    Sign(String),
    Task { done: bool },
}

impl Marker {
    fn drawn(&self, theme: &Theme) -> AnyElement {
        match self {
            Marker::Sign(sign) => sign.clone().into_any_element(),
            Marker::Task { done } => view::design::tick(*done, theme)
                .role(Role::Image)
                .aria_label(if *done {
                    says!("Done", "완료")
                } else {
                    says!("Not done", "미완료")
                })
                .into_any_element(),
        }
    }
}

// One run of prose and its marked ranges.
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
    // an image's alt text or a footnote reference: drawn muted
    pub quiet: bool,
    pub link: Option<String>,
}

impl Text {
    // `text` added at the end, a run of its own unless it is unmarked.
    pub fn push(&mut self, text: &str, marks: Marks) {
        let start = self.text.len();
        self.text.push_str(text);
        if marks != Marks::default() {
            self.runs.push((start..self.text.len(), marks));
        }
    }

    // The text without its leading and trailing whitespace, each run cut to
    // what is left of it.
    pub fn trimmed(&self) -> Text {
        let start = self.text.len() - self.text.trim_start().len();
        let end = start + self.text.trim().len();
        let runs = self
            .runs
            .iter()
            .filter_map(|(range, marks)| {
                let cut =
                    range.start.clamp(start, end) - start..range.end.clamp(start, end) - start;
                (!cut.is_empty()).then(|| (cut, marks.clone()))
            })
            .collect();
        Text {
            text: self.text[start..end].to_owned(),
            runs,
        }
    }
}

pub const NESTED_LIST_STEP: view::Rems = design::space::LG;

type PressLink = Rc<dyn Fn(&String, &mut Window, &mut App)>;
type LeadsTo = Rc<dyn Fn(&str) -> Option<String>>;
type DrawnOver = Rc<dyn Fn(&str, &str) -> Option<Div>>;

/// What a document's links do, each given its raw destination: a press on one, the `duck://` address
/// of what it leads to, which is the destination itself unless the caller reads it otherwise, and what
/// the caller draws over its words, for a host that draws a text's ranges.
#[derive(Clone)]
pub struct OnLink {
    press: PressLink,
    leads: LeadsTo,
    draws: DrawnOver,
}

impl OnLink {
    pub fn new(press: impl Fn(&String, &mut Window, &mut App) + 'static) -> Self {
        Self {
            press: Rc::new(press),
            leads: Rc::new(|destination| Some(destination.to_owned())),
            draws: Rc::new(|_, _| None),
        }
    }

    pub fn leading(self, leads: impl Fn(&str) -> Option<String> + 'static) -> Self {
        Self {
            leads: Rc::new(leads),
            ..self
        }
    }

    pub fn drawing(self, draws: impl Fn(&str, &str) -> Option<Div> + 'static) -> Self {
        Self {
            draws: Rc::new(draws),
            ..self
        }
    }
}

/// The caller's own drawing of a fenced block, given its element key, its language and its text; with
/// none, the block draws as its code.
pub type DrawFence<'a> = dyn FnMut(&str, &str, &str) -> Option<AnyElement> + 'a;

pub fn as_code(_: &str, _: &str, _: &str) -> Option<AnyElement> {
    None
}

fn cell(row: &[Text], c: usize) -> &Text {
    static BLANK: Text = Text {
        text: String::new(),
        runs: Vec::new(),
    };
    row.get(c).unwrap_or(&BLANK)
}

fn code_said(lang: &str) -> String {
    match lang.trim() {
        "" => says!("Code", "코드").to_owned(),
        lang => says!(format!("Code, {lang}"), format!("코드, {lang}")),
    }
}

// An element id from its name, so a test or the host finds it by what it says.
fn id(text: impl Into<String>) -> ElementId {
    ElementId::Name(text.into().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trimming_cuts_each_run_to_what_is_left() {
        let mut text = Text::default();
        let bold = Marks {
            bold: true,
            ..Marks::default()
        };
        text.push(" ", Marks::default());
        text.push(" total", bold.clone());
        text.push(" (all) ", Marks::default());
        text.push("  ", bold.clone());
        let trimmed = text.trimmed();
        assert_eq!(trimmed.text, "total (all)");
        assert_eq!(trimmed.runs, vec![(0..5, bold)]);
    }
}
