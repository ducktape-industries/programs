//! Where a message's markdown lies in its source: each formatted run, the markup in it and
//! what it makes, read by the rules `parse_message` reads it with.
use super::fence::CodeLines;
use super::{bare_link_at, code_span_at, fenced, labelled_link_at, mail_at, mention_at};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Markup {
    pub span: Range<usize>,
    pub markers: Vec<Range<usize>>,
    pub kind: MarkupKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkupKind {
    Bold,
    Italic,
    Code,
    Link(String),
    Quote,
    /// One line of code, closed on its own line.
    CodeLine,
    /// Lines of code: where its language and its code stand, either empty where there is none.
    CodeBlock {
        lang: Range<usize>,
        code: Range<usize>,
    },
    Divider,
}

pub fn markup(source: &str) -> Vec<Markup> {
    let mut found = Vec::new();
    let starts: Vec<usize> = (std::iter::once(0))
        .chain(source.match_indices('\n').map(|(at, _)| at + 1))
        .collect();
    let lines: Vec<&str> = source.split('\n').collect();
    let mut index = 0;
    while let Some(line) = lines.get(index).copied() {
        let start = starts[index];
        let trimmed = line.trim();
        let lead = line.len() - line.trim_start().len();
        let whole = start..start + line.len();
        if let Some(code) = CodeLines::at(&lines, index) {
            found.push(code_markup(&code, index, &lines, &starts));
            index = code.end;
            continue;
        }
        index += 1;
        if (trimmed == "---") | (trimmed == "***") {
            let rule = start + lead..start + lead + trimmed.len();
            found.push(Markup {
                span: whole,
                markers: vec![rule],
                kind: MarkupKind::Divider,
            });
        } else if trimmed.starts_with('>') {
            let body = line.trim_start().trim_start_matches('>').trim_start();
            let body_at = start + line.len() - body.len();
            let bar = start + lead..body_at;
            found.push(Markup {
                span: whole,
                markers: vec![bar],
                kind: MarkupKind::Quote,
            });
            inline(body.trim_end(), body_at, &mut found);
        } else {
            inline(trimmed, start + lead, &mut found);
        }
    }
    found
}

fn code_markup(code: &CodeLines, index: usize, lines: &[&str], starts: &[usize]) -> Markup {
    let start = starts[index];
    let line_at = |index: usize| starts[index]..starts[index] + lines[index].len();
    let opener = line_at(index);
    let span = start..line_at(code.end - 1).end;
    let beside = start + code.beside.start..start + code.beside.end;
    if code.closes_beside {
        return Markup {
            span,
            markers: vec![opener.start..beside.start, beside.end..opener.end],
            kind: MarkupKind::CodeLine,
        };
    }
    let lang = start + code.lang.start..start + code.lang.end;
    let words = match (lang.is_empty(), beside.is_empty()) {
        (true, true) => opener.end,
        (true, false) => beside.start,
        (false, _) => lang.start,
    };
    let from = match beside.is_empty() {
        true => starts[code.body.start],
        false => beside.start,
    };
    let to = match code.body.is_empty() {
        true => from.max(beside.end),
        false => line_at(code.body.end - 1).end,
    };
    let closer = (code.body.end..code.end).map(line_at);
    Markup {
        span,
        markers: std::iter::once(opener.start..words).chain(closer).collect(),
        kind: MarkupKind::CodeBlock {
            lang,
            code: from..to,
        },
    }
}

fn inline(text: &str, base: usize, found: &mut Vec<Markup>) {
    let chars: Vec<char> = text.chars().collect();
    let bytes: Vec<usize> = (text.char_indices().map(|(at, _)| at))
        .chain([text.len()])
        .collect();
    let at = |index: usize| base + bytes[index];
    let fenced_run =
        |index: usize, len: usize, marker: usize, kind: MarkupKind, found: &mut Vec<Markup>| {
            found.push(Markup {
                span: at(index)..at(index + len),
                markers: vec![
                    at(index)..at(index + marker),
                    at(index + len - marker)..at(index + len),
                ],
                kind,
            });
        };
    let mut index = 0;
    while index < chars.len() {
        if let Some((_, len)) = code_span_at(&chars, index) {
            let open = chars[index..].iter().take_while(|&&c| c == '`').count();
            fenced_run(index, len, open, MarkupKind::Code, found);
            index += len;
        } else if let Some((_, len)) = mention_at(&chars, index) {
            index += len;
        } else if let Some((label, target, len)) = labelled_link_at(&chars, index) {
            let label_end = index + 1 + label.chars().count();
            found.push(Markup {
                span: at(index)..at(index + len),
                markers: vec![at(index)..at(index + 1), at(label_end)..at(index + len)],
                kind: MarkupKind::Link(target),
            });
            index += len;
        } else if let Some((target, len)) = bare_link_at(&chars, index)
            .or_else(|| mail_at(&chars, index).map(|(typed, target)| (target, typed.len())))
        {
            found.push(Markup {
                span: at(index)..at(index + len),
                markers: Vec::new(),
                kind: MarkupKind::Link(target),
            });
            index += len;
        } else if let Some((_, len)) =
            fenced(&chars, index, "**").or_else(|| fenced(&chars, index, "__"))
        {
            fenced_run(index, len, 2, MarkupKind::Bold, found);
            inline(
                &text[bytes[index + 2]..bytes[index + len - 2]],
                at(index + 2),
                found,
            );
            index += len;
        } else if let Some((_, len)) =
            fenced(&chars, index, "*").or_else(|| fenced(&chars, index, "_"))
        {
            fenced_run(index, len, 1, MarkupKind::Italic, found);
            inline(
                &text[bytes[index + 1]..bytes[index + len - 1]],
                at(index + 1),
                found,
            );
            index += len;
        } else {
            index += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Mark, inline_spans};

    fn run(span: Range<usize>, markers: &[Range<usize>], kind: MarkupKind) -> Markup {
        Markup {
            span,
            markers: markers.to_vec(),
            kind,
        }
    }

    // Each span of `source` behind the letters of its marks.
    fn read(source: &str) -> String {
        let letter = |mark: &Mark| match mark {
            Mark::Bold => 'b',
            Mark::Italic => 'i',
            other => panic!("{other:?}"),
        };
        let spans = inline_spans(source).into_iter().map(|span| {
            let marks: String = span.marks.iter().map(letter).collect();
            format!("{marks}:{}", span.text)
        });
        spans.collect::<Vec<_>>().join("|")
    }

    #[test]
    fn bold_and_italic_stand_within_each_other_and_beside() {
        for (source, is) in [
            ("***both***", "ib:both"),
            ("***중요***은", "ib:중요|:은"),
            ("***오소리*는 간다**", "ib:오소리|b:는 간다"),
            ("**a *b***", "b:a |ib:b"),
            ("**a *b* c**", "b:a |ib:b|b: c"),
            ("**굵게***기울임*은", "b:굵게|i:기울임|:은"),
            ("*a **b** c*", "i:a |bi:b|i: c"),
            ("*a **b***", "i:a |bi:b"),
            ("*a***b**", "i:a|b:b"),
            ("*a **b*", "i:a **b"),
            ("*a**b***", "i:a|bi:b"),
            ("*중요**단어**는*", "i:중요|bi:단어|i:는"),
            ("*a**b*", "i:a**b"),
            ("*a** b", "i:a|:* b"),
            ("***a** b*", "bi:a|i: b"),
            ("***중요**은 단어*", "bi:중요|i:은 단어"),
            ("***a* b**", "ib:a|b: b"),
            ("***bold**", ":*|b:bold"),
            ("***a*", ":**|i:a"),
            ("**bold ***", ":**bold ***"),
            ("2 ** 3 ** 4 * 5", ":2 ** 3 ** 4 * 5"),
            ("__a _b_ c__", "b:a |ib:b|b: c"),
            ("snake_case and __init__", ":snake_case and |b:init"),
        ] {
            assert_eq!(read(source), is, "{source}");
        }
        assert_eq!(
            markup("***both***"),
            [
                run(0..10, &[0..2, 8..10], MarkupKind::Bold),
                run(2..8, &[2..3, 7..8], MarkupKind::Italic),
            ]
        );
    }

    fn block(lang: Range<usize>, code: Range<usize>) -> MarkupKind {
        MarkupKind::CodeBlock { lang, code }
    }

    fn marked(span: Range<usize>, marker: Range<usize>, kind: MarkupKind) -> Markup {
        Markup {
            span,
            markers: vec![marker],
            kind,
        }
    }

    #[test]
    fn inline_marks_lie_where_they_were_typed_with_their_markup() {
        assert_eq!(
            markup("é **b** `c` _d_"),
            [
                run(3..8, &[3..5, 6..8], MarkupKind::Bold),
                run(9..12, &[9..10, 11..12], MarkupKind::Code),
                run(13..16, &[13..14, 15..16], MarkupKind::Italic),
            ]
        );
        assert_eq!(
            markup("**a _b_**"),
            [
                run(0..9, &[0..2, 7..9], MarkupKind::Bold),
                run(4..7, &[4..5, 6..7], MarkupKind::Italic),
            ]
        );
    }

    #[test]
    fn a_link_hides_its_brackets_and_target_and_a_bare_one_hides_nothing() {
        assert_eq!(
            markup("see [it](https://a.b) or https://c.d."),
            [
                run(
                    4..21,
                    &[4..5, 7..21],
                    MarkupKind::Link("https://a.b".into())
                ),
                run(25..36, &[], MarkupKind::Link("https://c.d".into())),
            ]
        );
        assert_eq!(
            markup("[me](a@b.co) or c@d.co."),
            [
                run(
                    0..12,
                    &[0..1, 3..12],
                    MarkupKind::Link("mailto:a@b.co".into())
                ),
                run(16..22, &[], MarkupKind::Link("mailto:c@d.co".into())),
            ]
        );
    }

    #[test]
    fn blocks_are_read_line_by_line_as_parse_message_reads_them() {
        assert_eq!(
            markup("> q *i*\n---\n```rust\nx\n```\nafter"),
            [
                marked(0..7, 0..2, MarkupKind::Quote),
                run(4..7, &[4..5, 6..7], MarkupKind::Italic),
                marked(8..11, 8..11, MarkupKind::Divider),
                run(12..25, &[12..15, 22..25], block(15..19, 20..21)),
            ]
        );
        assert_eq!(
            markup("```\n**x**"),
            [marked(0..9, 0..3, block(3..3, 4..9))]
        );
    }

    #[test]
    fn code_names_where_its_language_and_its_code_stand_and_one_line_of_it_neither() {
        assert_eq!(
            markup("```ls -la```\n*a*"),
            [
                run(0..12, &[0..3, 9..12], MarkupKind::CodeLine),
                run(13..16, &[13..14, 15..16], MarkupKind::Italic),
            ]
        );
        assert_eq!(
            markup("```ls -la\npwd\n```"),
            [run(0..17, &[0..3, 14..17], block(3..3, 3..13))]
        );
        assert_eq!(
            markup("```\n```"),
            [run(0..7, &[0..3, 4..7], block(3..3, 4..4))]
        );
        assert_eq!(markup("```rust"), []);
    }

    #[test]
    fn what_parse_message_leaves_plain_has_no_markup() {
        assert_eq!(markup("a * b ** c `d <@7> snake_case_name"), []);
    }
}
