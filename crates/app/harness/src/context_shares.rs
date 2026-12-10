//! What fills a conversation's context now, in tokens: each frame since its last summary takes its
//! share of the growth of the next measured call's prompt over the one before, split by size among
//! the frames between them; a turn's own share is its output; harness's own measure closes it.
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use program::{Error, QueryCtx, Range};

use crate::state::{FRAMES, THREADS};
use crate::{Body, Context, Frame, Said};

#[cfg(test)]
mod tests;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
)]
pub enum ContextKind {
    Summary,
    Post,
    Light,
    Reply,
    Thinking,
    Call,
    Result,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextShare {
    pub kind: ContextKind,
    pub tokens: u64,
    pub frames: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ToolShare {
    pub tool: String,
    pub tokens: u64,
    pub frames: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct FrameShare {
    pub seq: u64,
    pub kind: ContextKind,
    pub tool: Option<String>,
    pub tokens: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, BorshSerialize, BorshDeserialize, BorshSchema)]
pub struct ContextReport {
    pub from: u64,
    pub through: u64,
    pub calls: u64,
    pub measured: u64,
    pub start: u64,
    pub unsent: u64,
    pub other: u64,
    pub kinds: Vec<ContextShare>,
    pub tools: Vec<ToolShare>,
    pub largest: Vec<FrameShare>,
}

struct Piece {
    seq: u64,
    kind: ContextKind,
    tool: Option<String>,
    bytes: u64,
    tokens: u64,
}

#[derive(Default)]
struct TokensPerByte {
    tokens: u128,
    bytes: u128,
}

impl TokensPerByte {
    fn learn(&mut self, tokens: u64, pieces: &[Piece]) {
        let bytes = bytes_of(pieces);
        if tokens > 0 && bytes > 0 {
            self.tokens += u128::from(tokens);
            self.bytes += u128::from(bytes);
        }
    }

    fn estimate(&self, pieces: &mut [Piece]) {
        for piece in pieces {
            piece.tokens = match self.bytes {
                0 => 0,
                bytes => (u128::from(piece.bytes) * self.tokens / bytes) as u64,
            };
        }
    }
}

#[derive(Default)]
struct Walk {
    placed: Vec<Piece>,
    before: Vec<Piece>,
    start_prompt: u64,
    said: Vec<Piece>,
    carried: Vec<Piece>,
    last: Option<(u64, u64)>,
    rate: TokensPerByte,
}

impl Walk {
    fn measure(&mut self, prompt: u64) {
        match self.last {
            Some((before, output)) if prompt >= before => {
                let grown = prompt - before;
                let spoken = output.min(grown);
                share(&mut self.said, spoken);
                self.rate.learn(spoken, &self.said);
                share(&mut self.carried, grown - spoken);
                self.rate.learn(grown - spoken, &self.carried);
                self.placed.append(&mut self.said);
                self.placed.append(&mut self.carried);
            }
            _ => {
                self.before.append(&mut self.placed);
                self.before.append(&mut self.said);
                self.before.append(&mut self.carried);
                self.start_prompt = prompt;
            }
        }
    }

    fn start(&mut self) -> u64 {
        self.rate.estimate(&mut self.before);
        let estimated = tokens_of(&self.before);
        match estimated <= self.start_prompt {
            true => self.start_prompt - estimated,
            false => {
                share(&mut self.before, self.start_prompt);
                0
            }
        }
    }
}

fn took_passes(said: &[Said]) -> bool {
    said.iter()
        .any(|said| matches!(said, Said::ServerToolUse { .. } | Said::ServerToolResult(_)))
}

pub(crate) fn read(
    ctx: &QueryCtx,
    thread: u64,
    largest: u32,
) -> Result<Option<ContextReport>, Error> {
    let Some(row) = THREADS.get(ctx, &thread)? else {
        return Ok(None);
    };
    let whole = FRAMES.prefix_of(&thread);
    let range = Range::new(FRAMES.key(&(thread, row.base)), whole.end);
    let frames = FRAMES
        .scan(ctx, range)?
        .into_iter()
        .map(|(_, frame)| crate::turns::shown(ctx, thread, frame));
    let measured = match row.context {
        Context::Measured(tokens) if tokens > 0 => Some(tokens),
        Context::Measured(_) | Context::Overflowed => None,
    };
    Ok(Some(attribute(
        row.base,
        frames,
        measured,
        largest as usize,
    )))
}

fn bytes_of(pieces: &[Piece]) -> u64 {
    pieces.iter().map(|piece| piece.bytes).sum()
}

fn tokens_of(pieces: &[Piece]) -> u64 {
    pieces.iter().map(|piece| piece.tokens).sum()
}

fn share(pieces: &mut [Piece], tokens: u64) {
    let bytes = bytes_of(pieces);
    if bytes == 0 {
        return;
    }
    for piece in pieces.iter_mut() {
        piece.tokens = (u128::from(tokens) * u128::from(piece.bytes) / u128::from(bytes)) as u64;
    }
    let left = tokens - tokens_of(pieces);
    if let Some(largest) = pieces.iter_mut().max_by_key(|piece| piece.bytes) {
        largest.tokens += left;
    }
}

fn piece(seq: u64, kind: ContextKind, tool: Option<&str>, bytes: usize) -> Piece {
    Piece {
        seq,
        kind,
        tool: tool.map(str::to_owned),
        bytes: bytes as u64,
        tokens: 0,
    }
}

fn pieces(frame: &Frame) -> Vec<Piece> {
    let seq = frame.seq;
    match &frame.body {
        Body::Turn { said, .. } => {
            let mut server_tool: Option<&str> = None;
            said.iter()
                .map(|said| match said {
                    Said::Text(text) | Said::Cited { text, .. } => {
                        piece(seq, ContextKind::Reply, None, text.len())
                    }
                    Said::Thinking { text, .. } | Said::RedactedThinking(text) => {
                        piece(seq, ContextKind::Thinking, None, text.len())
                    }
                    Said::ToolUse { name, input, .. } => piece(
                        seq,
                        ContextKind::Call,
                        Some(name.as_str()),
                        name.len() + input.len(),
                    ),
                    Said::ServerToolUse { name, input, .. } => {
                        server_tool = Some(name.as_str());
                        piece(
                            seq,
                            ContextKind::Call,
                            Some(name.as_str()),
                            name.len() + input.len(),
                        )
                    }
                    Said::ServerToolResult(block) => {
                        piece(seq, ContextKind::Result, server_tool, block.len())
                    }
                })
                .collect()
        }
        Body::Post { text, .. } => vec![piece(seq, ContextKind::Post, None, text.len())],
        Body::Heard { .. } | Body::Harness { .. } => vec![piece(
            seq,
            ContextKind::Post,
            None,
            frame.body.size() as usize,
        )],
        #[allow(deprecated)]
        Body::Light { text, .. } => vec![piece(seq, ContextKind::Light, None, text.len())],
        Body::Result { tool, .. }
        | Body::Arrived { tool, .. }
        | Body::Refused { tool, .. }
        | Body::Receipt { tool, .. }
        | Body::Read { tool, .. } => vec![piece(
            seq,
            ContextKind::Result,
            Some(tool.as_str()),
            frame.body.size() as usize,
        )],
        Body::Compaction { .. } => vec![piece(
            seq,
            ContextKind::Summary,
            None,
            frame.body.size() as usize,
        )],
        Body::Notice { .. } => Vec::new(),
    }
}

pub(crate) fn attribute(
    from: u64,
    frames: impl IntoIterator<Item = Frame>,
    measured: Option<u64>,
    largest: usize,
) -> ContextReport {
    let mut walk = Walk::default();
    let mut after_last_turn: Vec<Piece> = Vec::new();
    let mut last_turn_summed = None;
    let mut through = from.saturating_sub(1);
    let mut calls = 0;
    for frame in frames {
        through = frame.seq;
        let (usage, said) = match &frame.body {
            Body::Turn { usage, said, .. } => (usage, said),
            Body::Compaction { .. } => {
                walk.carried.extend(pieces(&frame));
                continue;
            }
            _ => {
                after_last_turn.extend(pieces(&frame));
                continue;
            }
        };
        calls += 1;
        walk.carried.append(&mut after_last_turn);
        let prompt = usage.input + usage.cache_read + usage.cache_write;
        last_turn_summed = Some(prompt + usage.output);
        match took_passes(said) {
            true => walk.carried.extend(pieces(&frame)),
            false => {
                walk.measure(prompt);
                walk.said = pieces(&frame);
                walk.last = Some((prompt, usage.output));
            }
        }
    }
    let measured = measured.or(last_turn_summed).unwrap_or(0);
    walk.measure(measured);
    let start = match calls {
        0 => {
            share(&mut walk.before, measured);
            0
        }
        _ => walk.start(),
    };
    walk.rate.estimate(&mut after_last_turn);
    let unsent = tokens_of(&after_last_turn);
    let mut placed = walk.placed;
    placed.append(&mut walk.before);
    placed.append(&mut after_last_turn);
    let other = (measured + unsent).saturating_sub(start + tokens_of(&placed));
    let (kinds, tools, largest) = shares(&placed, largest);
    ContextReport {
        from,
        through,
        calls,
        measured,
        start,
        unsent,
        other,
        kinds,
        tools,
        largest,
    }
}

fn shares(
    placed: &[Piece],
    largest: usize,
) -> (Vec<ContextShare>, Vec<ToolShare>, Vec<FrameShare>) {
    let mut kinds: BTreeMap<ContextKind, (u64, BTreeSet<u64>)> = BTreeMap::new();
    let mut tools: BTreeMap<&str, (u64, BTreeSet<u64>)> = BTreeMap::new();
    let mut frames: BTreeMap<u64, (u64, &Piece)> = BTreeMap::new();
    for piece in placed {
        let kind = kinds.entry(piece.kind).or_default();
        kind.0 += piece.tokens;
        kind.1.insert(piece.seq);
        if let Some(tool) = &piece.tool {
            let tool = tools.entry(tool.as_str()).or_default();
            tool.0 += piece.tokens;
            tool.1.insert(piece.seq);
        }
        let frame = frames.entry(piece.seq).or_insert((0, piece));
        frame.0 += piece.tokens;
        if piece.tokens > frame.1.tokens {
            frame.1 = piece;
        }
    }
    let kinds = kinds
        .into_iter()
        .map(|(kind, (tokens, frames))| ContextShare {
            kind,
            tokens,
            frames: frames.len() as u64,
        })
        .collect();
    let mut tools: Vec<ToolShare> = tools
        .into_iter()
        .map(|(tool, (tokens, frames))| ToolShare {
            tool: tool.to_owned(),
            tokens,
            frames: frames.len() as u64,
        })
        .collect();
    tools.sort_by_key(|tool| Reverse(tool.tokens));
    let mut frames: Vec<(u64, u64, &Piece)> = frames
        .into_iter()
        .map(|(seq, (tokens, most))| (seq, tokens, most))
        .collect();
    frames.sort_by_key(|(seq, tokens, _)| (Reverse(*tokens), *seq));
    let largest = frames
        .into_iter()
        .take(largest)
        .map(|(seq, tokens, most)| FrameShare {
            seq,
            kind: most.kind,
            tool: most.tool.clone(),
            tokens,
        })
        .collect();
    (kinds, tools, largest)
}
