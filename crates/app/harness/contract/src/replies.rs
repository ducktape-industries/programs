use crate::{PageResponse, Partial, Said};
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};

pub fn text(said: &Said) -> &str {
    match said {
        Said::Text(text)
        | Said::Thinking { text, .. }
        | Said::RedactedThinking(text)
        | Said::ServerToolResult(text)
        | Said::Cited { text, .. }
        | Said::ToolUse { input: text, .. }
        | Said::ServerToolUse { input: text, .. } => text,
    }
}

pub fn text_mut(said: &mut Said) -> &mut String {
    match said {
        Said::Text(text)
        | Said::Thinking { text, .. }
        | Said::RedactedThinking(text)
        | Said::ServerToolResult(text)
        | Said::Cited { text, .. }
        | Said::ToolUse { input: text, .. }
        | Said::ServerToolUse { input: text, .. } => text,
    }
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PieceAt {
    pub reply: u64,
    pub seq: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct Piece {
    pub block: u64,
    pub seq: u64,
    pub text: String,
    pub starts: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct PartialDelta {
    pub reply: u64,
    pub head: Partial,
    pub pieces: PageResponse<Piece>,
}

pub fn grown_partial(held: Option<&Partial>, head: &Partial, pieces: &[Piece]) -> Partial {
    let mut partial = head.clone();
    if let Some(held) = held {
        for (at, said) in partial.said.iter_mut().enumerate() {
            let kept = held.said.get(at).filter(|before| same_block(before, said));
            if let Some(before) = kept
                && text(said).is_empty()
            {
                text_mut(said).push_str(text(before));
            }
        }
    }
    for piece in pieces {
        let at = usize::try_from(piece.block).ok();
        let Some(said) = at.and_then(|at| partial.said.get_mut(at)) else {
            continue;
        };
        let kept = text_mut(said);
        if piece.starts {
            kept.clear();
        }
        kept.push_str(&piece.text);
    }
    partial
}

fn same_block(one: &Said, two: &Said) -> bool {
    let (mut one, mut two) = (one.clone(), two.clone());
    text_mut(&mut one).clear();
    text_mut(&mut two).clear();
    one == two
}
