//! What the field draws of its markdown: a mark over each formatted run, and its
//! markup hidden while the caret is outside the run.
use conversations_contract::message::{Markup, MarkupKind, markup};
use std::ops::Range;
use view::wire::{Mark, TextConceal, TextHidden, TextMark, TextToken};

use crate::{Format, signs};

const QUOTE_BAR: &str = "┃ ";
const DIVIDER: &str = "────────────";

/// The marks and the hidden markup of a field's text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) marks: Vec<TextMark>,
    pub(crate) conceal: Vec<TextConceal>,
}

/// `boxes`: whether the host draws code with lines of its own as one box.
pub(crate) fn look(text: &str, tokens: &[TextToken], boxes: bool) -> Look {
    let mut look = Look::default();
    for run in markup(text) {
        look.marks.extend(mark_of(text, &run, boxes));
        let over_a_token = run.markers.iter().any(|marker| {
            (tokens.iter()).any(|token| {
                (marker.start < token.range.end as usize)
                    & (marker.end > token.range.start as usize)
            })
        });
        if run.markers.is_empty() | over_a_token {
            continue;
        }
        look.conceal.extend(conceals(text, run));
    }
    look
}

fn conceals(text: &str, run: Markup) -> Vec<TextConceal> {
    let shown = match run.kind {
        MarkupKind::CodeBlock { lang, .. } => return conceals_each_edge(text, &run.markers, lang),
        MarkupKind::Quote => QUOTE_BAR,
        MarkupKind::Divider => DIVIDER,
        _ => "",
    };
    let hidden = run.markers.into_iter().map(|marker| TextHidden {
        range: marker.into(),
        shown: shown.into(),
    });
    vec![TextConceal {
        span: run.span.into(),
        hidden: hidden.collect(),
    }]
}

// The caret shows the ticks of the line it stands on alone, so code reads as code while it is written; the opening
// line without them is its language.
fn conceals_each_edge(
    text: &str,
    markers: &[Range<usize>],
    lang: Range<usize>,
) -> Vec<TextConceal> {
    let conceals = |line: Range<usize>, hidden: Range<usize>, shown: &str| TextConceal {
        span: line.into(),
        hidden: vec![TextHidden {
            range: hidden.into(),
            shown: shown.into(),
        }],
    };
    let line_from = |at: usize| at..text[at..].find('\n').map_or(text.len(), |len| at + len);
    let mut each = Vec::new();
    if let Some(ticks) = markers.first() {
        let hidden = ticks.start..ticks.end.max(lang.end);
        each.push(conceals(line_from(ticks.start), hidden, &text[lang]));
    }
    if let Some(closer) = markers.get(1) {
        each.push(conceals(closer.clone(), closer.clone(), ""));
    }
    each
}

fn mark_of(text: &str, run: &Markup, boxes: bool) -> Option<TextMark> {
    let (range, mark) = match &run.kind {
        MarkupKind::Bold => (run.span.clone(), Mark::Strong),
        MarkupKind::Italic => (run.span.clone(), Mark::Emphasis),
        MarkupKind::Code => (run.span.clone(), Mark::Code),
        MarkupKind::Link(target) => (run.span.clone(), Mark::Link(target.clone())),
        MarkupKind::CodeLine => {
            let [opens, closes] = run.markers.as_slice() else {
                return None;
            };
            let language = String::new();
            let mark = if boxes {
                Mark::CodeBlock { language }
            } else {
                Mark::Code
            };
            (opens.end..closes.start, mark)
        }
        // from the end of the opening line, so that an empty block is a box too
        MarkupKind::CodeBlock { lang, code } if boxes => {
            let is_under_its_ticks = text[run.span.start..code.start].ends_with('\n');
            let start = code.start - usize::from(is_under_its_ticks);
            let end = run
                .markers
                .get(1)
                .map_or(run.span.end, |closer| closer.start);
            let language = text[lang.clone()].to_owned();
            (start..end, Mark::CodeBlock { language })
        }
        MarkupKind::CodeBlock { code, .. } => (code.clone(), Mark::Code),
        MarkupKind::Quote | MarkupKind::Divider => return None,
    };
    (range.start < range.end).then(|| TextMark {
        range: range.into(),
        mark,
    })
}

pub(crate) fn parts_at(text: &str, selection: Range<usize>) -> Range<usize> {
    let runs = markup(text);
    let is_within = |run: &Markup, at: usize| (run.span.start < at) & (at < run.span.end);
    let cut = runs
        .iter()
        .filter(|run| is_within(run, selection.start) | is_within(run, selection.end));
    let behind = cut.map(|run| run.span.end).max();
    behind.map_or(selection, |end| end..end)
}

pub(crate) fn formats_at(text: &str, selection: Range<usize>) -> Vec<Format> {
    let mut runs: Vec<Markup> = runs_at(text, selection.clone()).collect();
    if selection.is_empty() {
        runs.retain(|run| signs::of(run).is_none());
        runs.extend(signs::around(text, selection.start));
    }
    (runs.iter())
        .filter_map(|run| format_of(&run.kind))
        .collect()
}

pub(crate) fn pressed_run(text: &str, selection: Range<usize>, format: Format) -> Option<Markup> {
    let format = match format {
        Format::CodeBlock => Format::Code,
        format => format,
    };
    runs_at(text, selection).find(|run| format_of(&run.kind) == Some(format))
}

fn runs_at(text: &str, selection: Range<usize>) -> impl Iterator<Item = Markup> {
    markup(text).into_iter().filter(move |run| {
        let holds = |at: usize| (run.span.start..=run.span.end).contains(&at);
        holds(selection.start) | holds(selection.end)
    })
}

pub(crate) fn format_of(kind: &MarkupKind) -> Option<Format> {
    match kind {
        MarkupKind::Bold => Some(Format::Bold),
        MarkupKind::Italic => Some(Format::Italic),
        MarkupKind::Code | MarkupKind::CodeLine | MarkupKind::CodeBlock { .. } => {
            Some(Format::Code)
        }
        MarkupKind::Link(_) => Some(Format::Link),
        MarkupKind::Quote => Some(Format::Quote),
        MarkupKind::Divider => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use view::wire::TextRange;

    fn range(start: u32, end: u32) -> TextRange {
        TextRange { start, end }
    }

    fn hidden(start: u32, end: u32, shown: &str) -> TextHidden {
        TextHidden {
            range: range(start, end),
            shown: shown.into(),
        }
    }

    #[test]
    fn a_bold_run_is_marked_whole_and_hides_its_stars() {
        let look = look("a **b** c", &[], false);
        assert_eq!(
            look.marks,
            [TextMark {
                range: range(2, 7),
                mark: Mark::Strong,
            }]
        );
        assert_eq!(
            look.conceal,
            [TextConceal {
                span: range(2, 7),
                hidden: vec![hidden(2, 4, ""), hidden(5, 7, "")],
            }]
        );
    }

    #[test]
    fn a_quote_shows_a_bar_a_divider_a_rule_and_a_code_block_marks_its_body() {
        let look = look("> q\n---\n```\nx\n```", &[], false);
        assert_eq!(
            look.marks,
            [TextMark {
                range: range(12, 13),
                mark: Mark::Code,
            }]
        );
        assert_eq!(
            look.conceal,
            [
                TextConceal {
                    span: range(0, 3),
                    hidden: vec![hidden(0, 2, QUOTE_BAR)],
                },
                TextConceal {
                    span: range(4, 7),
                    hidden: vec![hidden(4, 7, DIVIDER)],
                },
                TextConceal {
                    span: range(8, 11),
                    hidden: vec![hidden(8, 11, "")],
                },
                TextConceal {
                    span: range(14, 17),
                    hidden: vec![hidden(14, 17, "")],
                },
            ]
        );
    }

    #[test]
    fn code_hides_its_ticks_a_line_at_a_time_and_its_opening_line_reads_its_language() {
        let block = look("```rust\nx\n```", &[], false);
        assert_eq!(
            block.conceal,
            [
                TextConceal {
                    span: range(0, 7),
                    hidden: vec![hidden(0, 7, "rust")],
                },
                TextConceal {
                    span: range(10, 13),
                    hidden: vec![hidden(10, 13, "")],
                },
            ]
        );
        let line = look("```ls```", &[], false);
        assert_eq!(
            line.conceal,
            [TextConceal {
                span: range(0, 8),
                hidden: vec![hidden(0, 3, ""), hidden(5, 8, "")],
            }]
        );
        assert_eq!(line.marks[0].range, range(3, 5));
        assert_eq!(
            look("```rust", &[], false),
            Look::default(),
            "ticks alone are words"
        );
    }

    #[test]
    fn code_with_lines_of_its_own_is_one_box_where_the_host_draws_them_an_empty_one_too() {
        let boxes = |text: &str| -> Vec<(Range<usize>, Mark)> {
            (look(text, &[], true).marks.into_iter())
                .map(|mark| (mark.range.range(), mark.mark))
                .collect()
        };
        let boxed = |language: &str| Mark::CodeBlock {
            language: language.into(),
        };
        assert_eq!(boxes("```rust\nx\n```\ny"), [(7..10, boxed("rust"))]);
        assert_eq!(boxes("```\n\n```"), [(3..5, boxed(""))]);
        assert_eq!(boxes("```\n```"), [(3..4, boxed(""))]);
        assert_eq!(boxes("```ls -la\npwd"), [(3..13, boxed(""))]);
        assert_eq!(
            boxes("a\n```ls```\nb `c`"),
            [(5..7, boxed("")), (13..16, Mark::Code)]
        );
    }

    #[test]
    fn markup_over_a_mention_stays_shown() {
        let token = TextToken {
            range: range(0, 4),
            id: "<@7>".into(),
        };
        assert_eq!(look("`@a`", &[token], false).conceal, []);
        let beside = TextToken {
            range: range(1, 6),
            id: "<@7>".into(),
        };
        assert_eq!(look("_@eddy_", &[beside], false).conceal.len(), 1);
    }

    #[test]
    fn the_pressed_formats_are_the_runs_the_caret_is_in() {
        assert_eq!(
            formats_at("a **b _c_** d", 7..7),
            [Format::Bold, Format::Italic]
        );
        assert_eq!(formats_at("a **b** d", 8..8), Vec::new());
        let bold = pressed_run("a **b _c_** d", 4..5, Format::Bold).map(|run| run.markers);
        assert_eq!(bold, Some(vec![2..4, 9..11]));
        assert_eq!(pressed_run("a **b** d", 4..5, Format::Italic), None);
    }
}
