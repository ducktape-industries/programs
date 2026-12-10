//! The plain text a message's blocks and a notice say.
use crate::{Block, Notice, Span};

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

pub fn notice_text(notice: &Notice) -> String {
    let mut text = match notice.subject.is_empty() {
        true => notice.status.word().to_owned(),
        false => format!("{} {}", notice.subject, notice.status.word()),
    };
    if !notice.detail.is_empty() {
        text.push_str(" — ");
        text.push_str(&notice.detail);
    }
    if let Some(link) = &notice.link {
        text.push_str(&format!(" ({link})"));
    }
    text
}
