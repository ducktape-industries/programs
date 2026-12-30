//! The plain text a message's blocks and a notice say.
use crate::{Block, Notice, Span, Status};
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;
pub(crate) use words::fold;
pub use words::search_terms;

#[cfg(test)]
mod tests;

pub fn plain_text(blocks: &[Block]) -> String {
    plain_text_quoting(blocks, &mut |_| None)
}

pub fn plain_text_quoting(
    blocks: &[Block],
    quoted: &mut dyn FnMut(&[Span]) -> Option<String>,
) -> String {
    let joined = |spans: &[Span]| spans.iter().map(|s| s.text.as_str()).collect::<String>();
    let mut out = String::new();
    for block in blocks {
        let piece = match block {
            Block::Paragraph(spans) => joined(spans),
            Block::Quote(spans) => quoted(spans).unwrap_or_else(|| joined(spans)),
            Block::Code { text, .. } => text.clone(),
            Block::Attachment(file) => file.name.clone(),
            Block::Notice(notice) => notice_text(notice),
            Block::Citations(citations) => crate::citations::text(citations),
            Block::Details { summary, blocks } => {
                let folded = plain_text_quoting(blocks, quoted);
                let pieces = [joined(summary), folded];
                let said: Vec<String> = (pieces.into_iter())
                    .filter(|piece| !piece.is_empty())
                    .collect();
                said.join(" ")
            }
            Block::Divider => continue,
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&piece);
    }
    out
}

pub fn text_without_its_code(blocks: &[Block]) -> String {
    let words = plain_text(&without_code(blocks));
    match words.is_empty() {
        true => plain_text(blocks),
        false => words,
    }
}

fn without_code(blocks: &[Block]) -> Vec<Block> {
    (blocks.iter())
        .filter_map(|block| match block {
            Block::Code { .. } => None,
            Block::Details { summary, blocks } => Some(Block::Details {
                summary: summary.clone(),
                blocks: without_code(blocks),
            }),
            block => Some(block.clone()),
        })
        .collect()
}

/// A notice on one line, its link written out.
pub fn notice_text(notice: &Notice) -> String {
    let said = notice_beside(None, notice, &after_the_subject(notice));
    match (said, &notice.link) {
        (Some(said), Some(link)) => format!("{said} ({link})"),
        (said, link) => said.or(link.clone()).unwrap_or_default(),
    }
}

/// How what a notice tells of stands, and its detail. A note tells of something that is over as it is
/// told: its status is for programs to read, and nobody is given the word for it.
pub(crate) fn after_the_subject(notice: &Notice) -> String {
    let mut after = String::new();
    if notice.status != Status::Note {
        after = format!(" {}", notice.status.word());
    }
    if !notice.detail.is_empty() {
        after = format!("{after} — {}", notice.detail);
    }
    after
}

/// What a notice says beside `title`, which may be its subject already; `after` is what its reader puts after the
/// subject.
pub fn notice_beside(title: Option<&str>, notice: &Notice, after: &str) -> Option<String> {
    let said = match title == Some(notice.subject.as_str()) {
        true => after.to_owned(),
        false => notice.subject.clone() + after,
    };
    let said = said.trim_start_matches([' ', '—', '·']);
    (!said.is_empty()).then(|| said.to_owned())
}

pub fn sentences_holding(text: &str, terms: &[String]) -> Vec<String> {
    sentences(text)
        .into_iter()
        .filter(|sentence| {
            let folded = fold(sentence);
            terms.iter().any(|term| folded.contains(term.as_str()))
        })
        .map(str::to_owned)
        .collect()
}

pub fn around_matches(text: &str, terms: &[String], bytes: usize) -> Vec<String> {
    let text: String = text.nfc().collect();
    let mut folded_by_char = String::new();
    let mut origin: Vec<Range<usize>> = Vec::new();
    for (at, c) in text.char_indices() {
        let piece: String = c.to_lowercase().collect();
        origin.resize(origin.len() + piece.len(), at..at + c.len_utf8());
        folded_by_char.push_str(&piece);
    }
    let folded_whole = text.to_lowercase();
    let lengths_agree = folded_whole.len() == folded_by_char.len();
    let folded = if lengths_agree {
        folded_whole
    } else {
        folded_by_char
    };
    let mut windows: Vec<Range<usize>> = terms
        .iter()
        .flat_map(|term| folded.match_indices(term.as_str()))
        .map(|(from, found)| origin[from].start..origin[from + found.len() - 1].end)
        .map(|found| widened(&text, found, bytes))
        .collect();
    windows.sort_unstable_by_key(|window| window.start);
    let mut merged: Vec<Range<usize>> = Vec::new();
    for window in windows {
        match merged.last_mut() {
            Some(last) if window.start <= last.end => last.end = last.end.max(window.end),
            _ => merged.push(window),
        }
    }
    merged
        .into_iter()
        .map(|window| text[window].to_owned())
        .collect()
}

fn widened(text: &str, found: Range<usize>, bytes: usize) -> Range<usize> {
    let mut start = found.start.saturating_sub(bytes);
    while !text.is_char_boundary(start) {
        start -= 1;
    }
    let mut end = found.end.saturating_add(bytes).min(text.len());
    while !text.is_char_boundary(end) {
        end += 1;
    }
    start..end
}

fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let closes_a_sentence = matches!(c, '.' | '?' | '!');
        let space_follows = chars.peek().is_some_and(|(_, next)| next.is_whitespace());
        let ends_here = closes_a_sentence && space_follows;
        if ends_here {
            let end = at + c.len_utf8();
            push_trimmed(&mut out, &text[start..end]);
            start = end;
        }
    }
    push_trimmed(&mut out, &text[start..]);
    out
}

fn push_trimmed<'a>(out: &mut Vec<&'a str>, piece: &'a str) {
    let piece = piece.trim();
    if !piece.is_empty() {
        out.push(piece);
    }
}

pub fn tag_ranges(text: &str) -> Vec<(Range<usize>, &str)> {
    let mut out = Vec::new();
    let mut prev: Option<char> = None;
    let mut from = 0;
    while let Some(found) = text[from..].find('#') {
        let at = from + found;
        let before = text[from..at].chars().next_back().or(prev);
        let opens = before.is_none_or(|p| !p.is_alphanumeric() && !matches!(p, '#' | '/' | '&'));
        let len: usize = text[at + 1..]
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .map(char::len_utf8)
            .sum();
        let body = &text[at + 1..at + 1 + len];
        if opens && !body.is_empty() {
            out.push((at..at + 1 + len, body));
        }
        prev = Some(body.chars().next_back().unwrap_or('#'));
        from = at + 1 + len;
    }
    out
}
