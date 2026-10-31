//! Citation references and their supplied sources in chat messages.
use crate::{Block, Citation, Mark, Span};

pub fn normalize(blocks: &[Block], supplied: &[Citation]) -> Vec<Block> {
    let mut known = Vec::new();
    for block in crate::every_block(blocks) {
        if let Block::Citations(citations) = block {
            known.extend(citations.iter().cloned());
        }
    }
    known.extend_from_slice(supplied);
    let mut used = Vec::new();
    let mut result = referenced(blocks, &known, &mut used);
    if !used.is_empty() {
        result.push(Block::Citations(used));
    }
    result
}

fn referenced(blocks: &[Block], known: &[Citation], used: &mut Vec<Citation>) -> Vec<Block> {
    let mut result = Vec::new();
    for block in blocks {
        let block = match block {
            Block::Paragraph(spans) => Block::Paragraph(references(spans, known, used)),
            Block::Quote(spans) => Block::Quote(references(spans, known, used)),
            Block::Details { summary, blocks } => Block::Details {
                summary: references(summary, known, used),
                blocks: referenced(blocks, known, used),
            },
            Block::Citations(_) => continue,
            block => block.clone(),
        };
        result.push(block);
    }
    result
}

fn reference(id: &str, known: &[Citation], used: &mut Vec<Citation>, marks: &[Mark]) -> Span {
    let index = used.iter().position(|entry| entry.reference == id);
    let index = index.unwrap_or_else(|| {
        let source = known
            .iter()
            .filter(|entry| entry.reference == id)
            .filter_map(|entry| entry.source.clone())
            .find(|source| !source.url.is_empty());
        used.push(Citation {
            reference: id.to_owned(),
            source,
        });
        used.len() - 1
    });
    let mut marks = marks.to_vec();
    marks.retain(|mark| !matches!(mark, Mark::Citation(_)));
    marks.push(Mark::Citation(id.to_owned()));
    Span {
        text: format!("[{}]", index + 1),
        marks,
    }
}

fn references(spans: &[Span], known: &[Citation], used: &mut Vec<Citation>) -> Vec<Span> {
    let mut result = Vec::new();
    for span in spans {
        if span.marks.contains(&Mark::Code) {
            result.push(span.clone());
            continue;
        }
        let held: Vec<_> = span
            .marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Citation(id) => Some(id.as_str()),
                _ => None,
            })
            .collect();
        if !held.is_empty() {
            result.extend(
                held.into_iter()
                    .map(|id| reference(id, known, used, &span.marks)),
            );
            continue;
        }
        let mut text = span.text.as_str();
        while let Some((before, ids, after)) = marker(text) {
            if !before.is_empty() {
                result.push(Span {
                    text: before.to_owned(),
                    marks: span.marks.clone(),
                });
            }
            result.extend(
                ids.into_iter()
                    .map(|id| reference(id, known, used, &span.marks)),
            );
            text = after;
        }
        if !text.is_empty() {
            result.push(Span {
                text: text.to_owned(),
                marks: span.marks.clone(),
            });
        }
    }
    result
}

fn marker(text: &str) -> Option<(&str, Vec<&str>, &str)> {
    let mut from = 0;
    loop {
        let remaining = &text[from..];
        let native = remaining
            .find("\u{e200}cite\u{e202}")
            .map(|at| (at, "\u{e200}cite\u{e202}", "\u{e201}"));
        let footnote = remaining.find("[^").map(|at| (at, "[^", "]"));
        let (at, prefix, suffix) = native
            .into_iter()
            .chain(footnote)
            .min_by_key(|entry| entry.0)?;
        let at = from + at;
        from = at + prefix.len();
        let rest = &text[from..];
        let Some(end) = rest.find(suffix) else {
            continue;
        };
        let ids: Vec<_> = rest[..end]
            .split('\u{e202}')
            .filter(|id| !id.is_empty())
            .collect();
        if ids.is_empty() {
            continue;
        }
        return Some((&text[..at], ids, &rest[end + suffix.len()..]));
    }
}

#[cfg(test)]
mod tests;

pub fn sources(blocks: &[Block]) -> Vec<Citation> {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Citations(citations) => Some(citations.as_slice()),
            _ => None,
        })
        .flatten()
        .cloned()
        .collect()
}

pub fn text(citations: &[Citation]) -> String {
    citations
        .iter()
        .enumerate()
        .map(|(index, citation)| {
            let source = match &citation.source {
                Some(source) => format!("{} {}", source.title, source.url),
                None => "Source unavailable".to_owned(),
            };
            format!("[{}] {source}", index + 1)
        })
        .collect::<Vec<_>>()
        .join("\n")
}
