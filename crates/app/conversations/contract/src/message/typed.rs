//! A message's blocks as the markdown a person types them in, which `parse_message` reads back.
//! What is not typed, its files and its citations' sources, is left out.
use super::{Block, Mark, Span, fence_for};
use crate::Principal;

pub fn typed_text(blocks: &[Block]) -> String {
    blocks
        .iter()
        .filter(|block| !matches!(block, Block::Attachment(_) | Block::Citations(_)))
        .map(|block| match block {
            Block::Paragraph(spans) => typed_spans(spans),
            Block::Quote(spans) => format!("> {}", typed_spans(spans)),
            Block::Code { lang, text } => {
                let fence = fence_for(text);
                format!(
                    "{fence}{}\n{text}\n{fence}",
                    lang.as_deref().unwrap_or_default()
                )
            }
            Block::Divider => "---".to_owned(),
            Block::Details { summary, blocks } => format!(
                "<details>\n<summary>{}</summary>\n{}\n</details>",
                typed_spans(summary),
                typed_text(blocks)
            ),
            Block::Attachment(_) | Block::Notice(_) | Block::Citations(_) => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(crate) fn typed_spans(spans: &[Span]) -> String {
    spans
        .iter()
        .map(|span| {
            let mention = span.marks.iter().find_map(|mark| match mark {
                Mark::Mention(Principal::Account(account)) => Some(format!("<@{account}>")),
                Mark::Mention(Principal::Root) => Some(String::new()),
                _ => None,
            });
            let citation = span.marks.iter().find_map(|mark| match mark {
                Mark::Citation(reference) => Some(format!("[^{reference}]")),
                _ => None,
            });
            let mut text = citation.or(mention).unwrap_or_else(|| span.text.clone());
            let bold = span.marks.contains(&Mark::Bold);
            let mut marks: Vec<&Mark> = span.marks.iter().collect();
            marks.sort_by_key(|mark| matches!(mark, Mark::Bold));
            for mark in marks {
                text = match mark {
                    Mark::Bold => format!("**{text}**"),
                    Mark::Italic => italic(&text, bold),
                    Mark::Link(url) => format!("[{text}]({url})"),
                    Mark::Mention(_) | Mark::Citation(_) | Mark::RoomMention(_) => text,
                    Mark::Code => code(&text),
                };
            }
            text
        })
        .collect()
}

fn italic(text: &str, bold: bool) -> String {
    let underscore = bold || text.contains('*');
    match underscore {
        true => format!("_{text}_"),
        false => format!("*{text}*"),
    }
}

fn code(text: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in text.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat(longest + 1);
    let spaced = text.starts_with(' ') && text.ends_with(' ') && !text.trim().is_empty();
    let ticked = text.starts_with('`') || text.ends_with('`');
    match spaced || ticked {
        true => format!("{fence} {text} {fence}"),
        false => format!("{fence}{text}{fence}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_message;

    #[test]
    fn a_mention_is_typed_as_the_account_it_names_whatever_it_reads_as() {
        let foreign = crate::FOREIGN | 1;
        let blocks = [Block::Paragraph(vec![
            Span::plain("hi "),
            Span {
                text: "@18@there".into(),
                marks: vec![Mark::Mention(Principal::Account(foreign))],
            },
        ])];
        assert_eq!(typed_text(&blocks), format!("hi <@{foreign}>"));
    }

    #[test]
    fn marks_and_folded_blocks_are_typed_as_the_markdown_that_parses_to_them() {
        for typed in [
            "say **hi** and `code` to <@7> at [x](https://x.example)",
            "<details>\n<summary>Why **now**</summary>\nIt is due\n> on Friday\n</details>\n---\ndone",
        ] {
            let blocks = parse_message(typed);
            assert_ne!(blocks[0], Block::paragraph(typed));
            assert_eq!(typed_text(&blocks), typed);
            assert_eq!(parse_message(&typed_text(&blocks)), blocks);
        }
    }
}
