//! What the field draws of the draft's markdown: a mark over each formatted run, and its
//! markup hidden while the caret is outside the run.
use conversations_contract::message::{Markup, MarkupKind, markup};
use std::ops::Range;
use view::wire::{Mark, TextConceal, TextHidden, TextMark, TextToken};

const QUOTE_BAR: &str = "┃ ";
const DIVIDER: &str = "────────────";

/// The marks and the hidden markup of a draft's text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) marks: Vec<TextMark>,
    pub(crate) conceal: Vec<TextConceal>,
}

pub(crate) fn look(text: &str, tokens: &[TextToken]) -> Look {
    let mut look = Look::default();
    for run in markup(text) {
        look.marks.extend(mark_of(&run));
        let over_a_token = run.markers.iter().any(|marker| {
            (tokens.iter()).any(|token| {
                (marker.start < token.range.end as usize)
                    & (marker.end > token.range.start as usize)
            })
        });
        if run.markers.is_empty() | over_a_token {
            continue;
        }
        let shown = match run.kind {
            MarkupKind::Quote => QUOTE_BAR,
            MarkupKind::Divider => DIVIDER,
            _ => "",
        };
        look.conceal.push(TextConceal {
            span: run.span.clone().into(),
            hidden: (run.markers.iter())
                .map(|marker| TextHidden {
                    range: marker.clone().into(),
                    shown: shown.into(),
                })
                .collect(),
        });
    }
    look
}

fn mark_of(run: &Markup) -> Option<TextMark> {
    let (range, mark) = match &run.kind {
        MarkupKind::Bold => (run.span.clone(), Mark::Strong),
        MarkupKind::Italic => (run.span.clone(), Mark::Emphasis),
        MarkupKind::Code => (run.span.clone(), Mark::Code),
        MarkupKind::Link(target) => (run.span.clone(), Mark::Link(target.clone())),
        MarkupKind::CodeBlock => {
            let body_start = run.markers.first()?.end + 1;
            let body_end =
                (run.markers.get(1)).map_or(run.span.end, |closer| closer.start.saturating_sub(1));
            (body_start..body_end, Mark::Code)
        }
        MarkupKind::Quote | MarkupKind::Divider => return None,
    };
    (range.start < range.end).then(|| TextMark {
        range: range.into(),
        mark,
    })
}

pub(crate) fn formats_at(text: &str, selection: Range<usize>) -> Vec<&'static str> {
    (runs_at(text, selection))
        .filter_map(|run| format_of(&run.kind))
        .collect()
}

pub(crate) fn pressed_run(text: &str, selection: Range<usize>, tag: &str) -> Option<Markup> {
    let format = match tag {
        "code-block" => "code",
        tag => tag,
    };
    runs_at(text, selection).find(|run| format_of(&run.kind) == Some(format))
}

fn runs_at(text: &str, selection: Range<usize>) -> impl Iterator<Item = Markup> {
    markup(text).into_iter().filter(move |run| {
        let holds = |at: usize| (run.span.start..=run.span.end).contains(&at);
        holds(selection.start) | holds(selection.end)
    })
}

fn format_of(kind: &MarkupKind) -> Option<&'static str> {
    match kind {
        MarkupKind::Bold => Some("bold"),
        MarkupKind::Italic => Some("italic"),
        MarkupKind::Code | MarkupKind::CodeBlock => Some("code"),
        MarkupKind::Link(_) => Some("link"),
        MarkupKind::Quote => Some("quote"),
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
        let look = look("a **b** c", &[]);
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
        let look = look("> q\n---\n```\nx\n```", &[]);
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
                    span: range(8, 17),
                    hidden: vec![hidden(8, 11, ""), hidden(14, 17, "")],
                },
            ]
        );
    }

    #[test]
    fn markup_over_a_mention_stays_shown() {
        let token = TextToken {
            range: range(0, 4),
            id: "<@7>".into(),
        };
        assert_eq!(look("`@a`", &[token]).conceal, []);
        let beside = TextToken {
            range: range(1, 6),
            id: "<@7>".into(),
        };
        assert_eq!(look("_@eddy_", &[beside]).conceal.len(), 1);
    }

    #[test]
    fn the_pressed_formats_are_the_runs_the_caret_is_in() {
        assert_eq!(formats_at("a **b _c_** d", 7..7), ["bold", "italic"]);
        assert_eq!(formats_at("a **b** d", 8..8), Vec::<&str>::new());
        let bold = pressed_run("a **b _c_** d", 4..5, "bold").map(|run| run.markers);
        assert_eq!(bold, Some(vec![2..4, 9..11]));
        assert_eq!(pressed_run("a **b** d", 4..5, "italic"), None);
    }
}
