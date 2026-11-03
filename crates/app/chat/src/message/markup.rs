//! Where a message's markdown lies in its source: each formatted run, the markup in it and
//! what it makes, read by the rules `parse_message` reads it with.
use super::{bare_link_char_count, code_span_at, fenced, labelled_link_at, mention_at};
use std::ops::Range;

/// A formatted run of a message's source: the bytes it covers, the markup among them, and
/// what it makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Markup {
    pub span: Range<usize>,
    pub markers: Vec<Range<usize>>,
    pub kind: MarkupKind,
}

/// What a [`Markup`] makes of its run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkupKind {
    /// Bold.
    Bold,
    /// Italic.
    Italic,
    /// Inline code.
    Code,
    /// A link to its target.
    Link(String),
    /// A quoted line.
    Quote,
    /// A fenced code block, its fences the markers.
    CodeBlock,
    /// A divider line.
    Divider,
}

pub fn markup(source: &str) -> Vec<Markup> {
    let mut found = Vec::new();
    let mut lines = lines_of(source);
    while let Some((start, line)) = lines.next() {
        let trimmed = line.trim();
        let lead = line.len() - line.trim_start().len();
        let whole = start..start + line.len();
        if trimmed.starts_with("```") {
            let mut markers = vec![whole.clone()];
            let mut end = whole.end;
            for (at, next) in lines.by_ref() {
                end = at + next.len();
                if next.trim() == "```" {
                    markers.push(at..end);
                    break;
                }
            }
            found.push(Markup {
                span: whole.start..end,
                markers,
                kind: MarkupKind::CodeBlock,
            });
        } else if (trimmed == "---") | (trimmed == "***") {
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

fn lines_of(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut at = 0;
    source.split('\n').map(move |line| {
        let start = at;
        at += line.len() + 1;
        (start, line)
    })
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
        } else if let Some(len) = bare_link_char_count(&chars, index) {
            found.push(Markup {
                span: at(index)..at(index + len),
                markers: Vec::new(),
                kind: MarkupKind::Link(chars[index..index + len].iter().collect()),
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

    fn run(span: Range<usize>, markers: &[Range<usize>], kind: MarkupKind) -> Markup {
        Markup {
            span,
            markers: markers.to_vec(),
            kind,
        }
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
    }

    #[test]
    fn blocks_are_read_line_by_line_as_parse_message_reads_them() {
        assert_eq!(
            markup("> q *i*\n---\n```rust\nx\n```\nafter"),
            [
                marked(0..7, 0..2, MarkupKind::Quote),
                run(4..7, &[4..5, 6..7], MarkupKind::Italic),
                marked(8..11, 8..11, MarkupKind::Divider),
                run(12..25, &[12..19, 22..25], MarkupKind::CodeBlock),
            ]
        );
        assert_eq!(
            markup("```\n**x**"),
            [marked(0..9, 0..3, MarkupKind::CodeBlock)]
        );
    }

    #[test]
    fn what_parse_message_leaves_plain_has_no_markup() {
        assert_eq!(markup("a * b ** c `d <@7> snake_case_name"), []);
    }
}
