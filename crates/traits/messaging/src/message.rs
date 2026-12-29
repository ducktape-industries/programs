//! Pure conversation message types and Markdown parsing. No host or consensus runtime.
use borsh::{BorshDeserialize, BorshSchema, BorshSerialize};
use serde::{Deserialize, Serialize};

use crate::Principal;
use fence::CodeLines;
use typed_link::SCHEMES;

mod fence;
mod markup;
mod typed;
pub use fence::{closes_code, code_left_open, code_opening, fence_for};
pub use markup::{Markup, MarkupKind, markup};
pub use typed::{typed_spans, typed_text};

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Mark {
    Bold,
    Italic,
    Link(String),
    Mention(Principal),
    Code,
    Citation(String),
    RoomMention(RoomMention),
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
#[serde(rename_all = "snake_case")]
pub enum RoomMention {
    Channel,
    All,
    Here,
    Agents,
}

impl RoomMention {
    pub const EVERY: [RoomMention; 4] = [
        RoomMention::Channel,
        RoomMention::All,
        RoomMention::Here,
        RoomMention::Agents,
    ];

    pub fn words(self) -> &'static [&'static str] {
        match self {
            RoomMention::Channel => &["channel"],
            RoomMention::All => &["all", "everyone"],
            RoomMention::Here => &["here"],
            RoomMention::Agents => &["agents"],
        }
    }

    pub fn named(word: &str) -> Option<RoomMention> {
        RoomMention::EVERY
            .into_iter()
            .find(|mention| mention.words().contains(&word))
    }

    pub fn calls_people(self) -> bool {
        self != RoomMention::Agents
    }

    pub fn calls_agents(self) -> bool {
        matches!(self, RoomMention::Here | RoomMention::Agents)
    }
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(deny_unknown_fields)]
pub struct Span {
    pub text: String,
    pub marks: Vec<Mark>,
}

impl Span {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            marks: Vec::new(),
        }
    }
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(deny_unknown_fields)]
pub struct CitationSource {
    pub title: String,
    pub url: String,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(deny_unknown_fields)]
pub struct Citation {
    pub reference: String,
    pub source: Option<CitationSource>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Block {
    Paragraph(Vec<Span>),
    Code {
        lang: Option<String>,
        text: String,
    },
    Quote(Vec<Span>),
    Divider,
    Attachment(Attachment),
    Notice(Notice),
    Citations(Vec<Citation>),
    Details {
        summary: Vec<Span>,
        blocks: Vec<Block>,
    },
}

impl Block {
    pub fn paragraph(text: impl Into<String>) -> Self {
        Self::Paragraph(vec![Span::plain(text)])
    }

    pub fn spans(&self) -> &[Span] {
        match self {
            Block::Paragraph(spans) | Block::Quote(spans) => spans,
            Block::Details { summary, .. } => summary,
            Block::Code { .. }
            | Block::Divider
            | Block::Attachment(_)
            | Block::Notice(_)
            | Block::Citations(_) => &[],
        }
    }

    pub fn folded(&self) -> &[Block] {
        match self {
            Block::Details { blocks, .. } => blocks,
            _ => &[],
        }
    }

    pub fn respanned(self, respan: &mut impl FnMut(Vec<Span>) -> Vec<Span>) -> Block {
        match self {
            Block::Paragraph(spans) => Block::Paragraph(respan(spans)),
            Block::Quote(spans) => Block::Quote(respan(spans)),
            Block::Details { summary, blocks } => {
                let summary = respan(summary);
                let blocks = (blocks.into_iter())
                    .map(|block| block.respanned(respan))
                    .collect();
                Block::Details { summary, blocks }
            }
            block => block,
        }
    }
}

pub struct EveryBlock<'a> {
    open: Vec<std::slice::Iter<'a, Block>>,
}

impl<'a> Iterator for EveryBlock<'a> {
    type Item = &'a Block;

    fn next(&mut self) -> Option<&'a Block> {
        loop {
            match self.open.last_mut()?.next() {
                Some(block) => {
                    self.open.push(block.folded().iter());
                    return Some(block);
                }
                None => {
                    self.open.pop();
                }
            }
        }
    }
}

pub fn bare_links<'a>(
    blocks: &'a [Block],
    says_only_its_link: &dyn Fn(&str, &str) -> bool,
) -> Vec<&'a str> {
    let mut links: Vec<&str> = Vec::new();
    for block in blocks {
        let Block::Paragraph(spans) = block else {
            continue;
        };
        for span in spans
            .iter()
            .filter(|span| !span.marks.contains(&Mark::Code))
        {
            for mark in &span.marks {
                let Mark::Link(url) = mark else { continue };
                let bare = says_only_its_link(&span.text, url);
                let first = !links.contains(&url.as_str());
                if bare && first {
                    links.push(url);
                }
            }
        }
    }
    links
}

pub fn every_block(blocks: &[Block]) -> EveryBlock<'_> {
    EveryBlock {
        open: vec![blocks.iter()],
    }
}

/// `blocks` with each attachment `words` answers for read as those words.
pub fn in_words(blocks: &[Block], words: &dyn Fn(&Attachment) -> Option<String>) -> Vec<Block> {
    let read = |block: &Block| match block {
        Block::Attachment(file) => match words(file) {
            Some(words) => Block::Paragraph(vec![Span::plain(words)]),
            None => block.clone(),
        },
        Block::Details { summary, blocks } => Block::Details {
            summary: summary.clone(),
            blocks: in_words(blocks, words),
        },
        _ => block.clone(),
    };
    blocks.iter().map(read).collect()
}

pub fn duck_links(blocks: &[Block]) -> impl Iterator<Item = &str> {
    every_block(blocks)
        .filter_map(|block| match block {
            Block::Paragraph(spans) => Some(spans),
            _ => None,
        })
        .flat_map(|spans| spans.iter().flat_map(|span| &span.marks))
        .filter_map(|mark| match mark {
            Mark::Link(url) => Some(url.as_str()),
            _ => None,
        })
        .filter(|url| ducklink::Link::parse(url).is_ok())
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    pub path: String,
    pub snapshot: [u8; 32],
    pub name: String,
    pub size: u64,
    pub content_type: String,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    PartialEq,
    Eq,
)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    pub kind: String,
    pub group: String,
    pub subject: String,
    pub link: Option<String>,
    pub status: Status,
    pub detail: String,
    pub concerns: Vec<crate::AccountNumber>,
}

#[derive(
    BorshSerialize,
    BorshDeserialize,
    BorshSchema,
    Serialize,
    Deserialize,
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Note,
    Running,
    Passed,
    Failed,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Note => "note",
            Status::Running => "running",
            Status::Passed => "passed",
            Status::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListMarker {
    Bullet,
    Ordered(u64),
}

pub fn list_item(spans: &[Span]) -> Option<(ListMarker, Vec<Span>)> {
    let first = spans.first().filter(|span| span.marks.is_empty())?;
    let (marker, rest) = list_marker(first.text.trim_start())?;
    let rest = rest.trim_start();
    let mut item: Vec<Span> = (!rest.is_empty())
        .then(|| Span::plain(rest))
        .into_iter()
        .collect();
    item.extend(spans[1..].iter().cloned());
    (!item.is_empty()).then_some((marker, item))
}

pub fn list_depths(blocks: &[Block]) -> Vec<usize> {
    let mut open_indents: Vec<usize> = Vec::new();
    blocks
        .iter()
        .map(|block| {
            let Some(indent) = list_indent(block) else {
                open_indents.clear();
                return 0;
            };
            while open_indents.last().is_some_and(|&open| open >= indent) {
                open_indents.pop();
            }
            open_indents.push(indent);
            open_indents.len() - 1
        })
        .collect()
}

fn list_indent(block: &Block) -> Option<usize> {
    let Block::Paragraph(spans) = block else {
        return None;
    };
    list_item(spans)?;
    let first = &spans[0].text;
    Some(first.len() - first.trim_start().len())
}

/// The marker a line of a list opens with, once its indent is off, and the words after it.
pub fn list_marker(text: &str) -> Option<(ListMarker, &str)> {
    let bullet = text.strip_prefix("- ").or_else(|| text.strip_prefix("* "));
    if let Some(rest) = bullet {
        return Some((ListMarker::Bullet, rest));
    }
    let digits = text.bytes().take_while(u8::is_ascii_digit).count();
    let rest = text[digits..].strip_prefix(". ")?;
    Some((ListMarker::Ordered(text[..digits].parse().ok()?), rest))
}

pub fn parse_message(input: &str) -> Vec<Block> {
    let lines: Vec<&str> = input.lines().collect();
    let mut blocks = parse_lines(&lines);
    if blocks.is_empty() {
        blocks.push(Block::paragraph(input.trim().to_string()));
    }
    crate::citations::normalize(&blocks, &[])
}

fn parse_lines(lines: &[&str]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index];
        let trimmed = line.trim();
        let code = CodeLines::at(lines, index);
        let opens_details = details_opening(trimmed).is_some();
        let is_divider = trimmed == "---" || trimmed == "***";
        let is_quote = trimmed.starts_with('>');
        let is_blank = trimmed.is_empty();
        if let Some(code) = code {
            let lang = &line[code.lang.clone()];
            blocks.push(Block::Code {
                lang: (!lang.is_empty()).then(|| lang.to_owned()),
                text: code.text(lines),
            });
            index = code.end;
        } else if opens_details {
            index = push_details_block(lines, index, &mut blocks);
        } else if is_divider {
            blocks.push(Block::Divider);
            index += 1;
        } else if is_quote {
            index = push_quote_block(lines, index, &mut blocks);
        } else if is_blank {
            index += 1;
        } else {
            index = push_paragraph_block(lines, index, &mut blocks);
        }
    }
    blocks
}

fn details_opening(trimmed: &str) -> Option<&str> {
    let rest = trimmed.strip_prefix("<details")?;
    let (attributes, after) = rest.split_once('>')?;
    let names_the_tag = attributes.is_empty() || attributes.starts_with(char::is_whitespace);
    names_the_tag.then_some(after.trim())
}

fn summary_opening(trimmed: &str) -> Option<(Vec<Span>, &str)> {
    let rest = trimmed.strip_prefix("<summary>")?;
    let (said, after) = rest.split_once("</summary>").unwrap_or((rest, ""));
    let said = said.trim();
    let summary = match said.is_empty() {
        true => Vec::new(),
        false => inline_spans(said),
    };
    Some((summary, after))
}

struct Folding<'a> {
    summary: Option<Vec<Span>>,
    lines: Vec<&'a str>,
    depth: usize,
    in_code: Option<usize>,
}

impl<'a> Folding<'a> {
    fn take(&mut self, line: &'a str) -> bool {
        let nothing_folded_yet = self.lines.iter().all(|line| line.trim().is_empty());
        let summary_may_open =
            self.summary.is_none() && nothing_folded_yet && self.in_code.is_none();
        let summary = summary_may_open
            .then(|| summary_opening(line.trim()))
            .flatten();
        let line = match summary {
            Some((summary, after)) => {
                self.summary = Some(summary);
                after
            }
            None => line,
        };
        let trimmed = line.trim();
        if let Some(ticks) = self.in_code {
            self.in_code = (!closes_code(line, ticks)).then_some(ticks);
            self.lines.push(line);
            return false;
        }
        self.in_code = code_opening(line).map(|(ticks, _)| ticks.len());
        if details_opening(trimmed).is_some() {
            self.depth += 1;
        }
        let Some(before_closing) = trimmed.strip_suffix("</details>") else {
            self.lines.push(line);
            return false;
        };
        self.depth -= 1;
        let closes = self.depth == 0;
        self.lines.push(match closes {
            true => before_closing,
            false => line,
        });
        closes
    }
}

fn push_details_block(lines: &[&str], start: usize, blocks: &mut Vec<Block>) -> usize {
    let mut folding = Folding {
        summary: None,
        lines: Vec::new(),
        depth: 1,
        in_code: None,
    };
    let opened = details_opening(lines[start].trim()).unwrap_or_default();
    let mut closed = folding.take(opened);
    let mut index = start + 1;
    while !closed {
        let Some(line) = lines.get(index) else {
            break;
        };
        closed = folding.take(line);
        index += 1;
    }
    blocks.push(Block::Details {
        summary: folding.summary.unwrap_or_default(),
        blocks: parse_lines(&folding.lines),
    });
    index
}

fn push_quote_block(lines: &[&str], start: usize, blocks: &mut Vec<Block>) -> usize {
    let mut index = start;
    while index < lines.len() && lines[index].trim().starts_with('>') {
        let stripped = lines[index].trim().trim_start_matches('>').trim_start();
        blocks.push(Block::Quote(inline_spans(stripped)));
        index += 1;
    }
    index
}

fn push_paragraph_block(lines: &[&str], start: usize, blocks: &mut Vec<Block>) -> usize {
    let mut index = start;
    while index < lines.len() {
        let trimmed = lines[index].trim();
        let breaks = trimmed.is_empty()
            || trimmed.starts_with('>')
            || CodeLines::at(lines, index).is_some()
            || details_opening(trimmed).is_some()
            || trimmed == "---"
            || trimmed == "***";
        if breaks {
            break;
        }
        let kept = match list_marker(trimmed) {
            Some(_) => lines[index].trim_end(),
            None => trimmed,
        };
        blocks.push(Block::Paragraph(inline_spans(kept)));
        index += 1;
    }
    index
}

pub fn inline_spans(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();
    let mut spans: Vec<Span> = Vec::new();
    let mut plain = String::new();
    let mut index = 0;
    while index < chars.len() {
        let url = bare_link_at(&chars, index);
        let reference = labelled_link_at(&chars, index);
        let bold = fenced(&chars, index, "**").or_else(|| fenced(&chars, index, "__"));
        let italic = fenced(&chars, index, "*").or_else(|| fenced(&chars, index, "_"));
        if let Some((inner, len)) = code_span_at(&chars, index) {
            flush_plain(&mut plain, &mut spans);
            spans.push(Span {
                text: inner,
                marks: vec![Mark::Code],
            });
            index += len;
        } else if let Some((target, len)) = mention_at(&chars, index) {
            flush_plain(&mut plain, &mut spans);
            let handle: String = chars[index..index + len].iter().collect();
            spans.push(Span {
                text: handle,
                marks: vec![Mark::Mention(target)],
            });
            index += len;
        } else if let Some((label, target, len)) = reference {
            flush_plain(&mut plain, &mut spans);
            spans.push(Span {
                text: label,
                marks: vec![Mark::Link(target)],
            });
            index += len;
        } else if let Some((target, len)) = url {
            flush_plain(&mut plain, &mut spans);
            spans.push(Span {
                text: target.clone(),
                marks: vec![Mark::Link(target)],
            });
            index += len;
        } else if let Some((typed, target)) = mail_at(&chars, index) {
            flush_plain(&mut plain, &mut spans);
            index += typed.len();
            spans.push(Span {
                text: typed,
                marks: vec![Mark::Link(target)],
            });
        } else if let Some((inner, len)) = bold {
            flush_plain(&mut plain, &mut spans);
            spans.extend(inline_spans(&inner).into_iter().map(|mut span| {
                span.marks.push(Mark::Bold);
                span
            }));
            index += len;
        } else if let Some((inner, len)) = italic {
            flush_plain(&mut plain, &mut spans);
            spans.extend(inline_spans(&inner).into_iter().map(|mut span| {
                span.marks.push(Mark::Italic);
                span
            }));
            index += len;
        } else {
            plain.push(chars[index]);
            index += 1;
        }
    }
    flush_plain(&mut plain, &mut spans);
    if spans.is_empty() {
        spans.push(Span::plain(String::new()));
    }
    spans
}

fn flush_plain(plain: &mut String, spans: &mut Vec<Span>) {
    if !plain.is_empty() {
        spans.push(Span::plain(std::mem::take(plain)));
    }
}

fn bare_link_at(chars: &[char], at: usize) -> Option<(String, usize)> {
    let starts_link = SCHEMES.iter().any(|scheme| {
        let mut rest = chars[at..].iter();
        scheme.chars().all(|c| rest.next() == Some(&c))
    });
    if !starts_link {
        return None;
    }
    let word: String = chars[at..]
        .iter()
        .take_while(|c| !c.is_whitespace())
        .collect();
    let (typed, address) = typed_link::bare(&word)?;
    Some((address, typed.chars().count()))
}

/// An email address as it was typed, and where it leads.
fn mail_at(chars: &[char], at: usize) -> Option<(String, String)> {
    let before = at.checked_sub(1).map(|before| chars[before]);
    let rest = &chars[at..];
    let len = typed_link::mail_at(before, rest.iter().copied())?;
    let typed: String = rest[..len].iter().collect();
    let target = typed_link::mail(&typed)?;
    Some((typed, target))
}

fn labelled_link_at(chars: &[char], at: usize) -> Option<(String, String, usize)> {
    if chars[at] != '[' {
        return None;
    }
    let label_end = chars[at + 1..]
        .iter()
        .position(|c| *c == ']' || *c == '[')?
        + at
        + 1;
    let labelled = chars[label_end] == ']' && chars.get(label_end + 1) == Some(&'(');
    if !labelled {
        return None;
    }
    let url_start = label_end + 2;
    let url_end = chars[url_start..]
        .iter()
        .position(|c| *c == ')' || c.is_whitespace())?
        + url_start;
    let closed = chars[url_end] == ')';
    if !closed {
        return None;
    }
    let label: String = chars[at + 1..label_end].iter().collect();
    let target: String = chars[url_start..url_end].iter().collect();
    let leads_somewhere =
        SCHEMES.iter().any(|s| target.starts_with(s)) || typed_link::mail(&target).is_some();
    let linkable = !label.is_empty() && leads_somewhere;
    linkable.then(|| (label, typed_link::address(&target), url_end + 1 - at))
}

pub fn mention_at(chars: &[char], at: usize) -> Option<(Principal, usize)> {
    let opens = chars.get(at) == Some(&'<') && chars.get(at + 1) == Some(&'@');
    if !opens {
        return None;
    }
    let end = chars[at + 2..].iter().position(|c| *c == '>')? + at + 2;
    let id: String = chars[at + 2..end].iter().collect();
    let decimal = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit());
    if !decimal {
        return None;
    }
    Some((Principal::Account(id.parse().ok()?), end + 1 - at))
}

fn code_span_at(chars: &[char], at: usize) -> Option<(String, usize)> {
    let open = chars[at..].iter().take_while(|&&c| c == '`').count();
    if open == 0 {
        return None;
    }
    let mut cursor = at + open;
    while cursor < chars.len() {
        let run = chars[cursor..].iter().take_while(|&&c| c == '`').count();
        if run == open {
            let inner: String = chars[at + open..cursor].iter().collect();
            let padded = inner.len() > 1
                && inner.starts_with(' ')
                && inner.ends_with(' ')
                && !inner.trim().is_empty();
            let inner = if padded {
                inner[1..inner.len() - 1].to_owned()
            } else {
                inner
            };
            return Some((inner, cursor + run - at));
        }
        cursor += run.max(1);
    }
    None
}

fn fenced(chars: &[char], at: usize, marker: &str) -> Option<(String, usize)> {
    let marks: Vec<char> = marker.chars().collect();
    if !chars[at..].starts_with(marks.as_slice()) {
        return None;
    }
    let word_bound = marks[0] == '_';
    let body_start = at + marks.len();
    if chars
        .get(body_start)
        .is_none_or(|next| next.is_whitespace())
    {
        return None;
    }
    let run_start = (0..at).rev().take_while(|&i| chars[i] == marks[0]).count();
    if word_bound && at > run_start && chars[at - run_start - 1].is_alphanumeric() {
        return None;
    }
    // where the other of bold and italic, written with the same sign, was opened within
    let mut other: Option<usize> = None;
    let mut cursor = body_start;
    while cursor < chars.len() {
        let run = (chars[cursor..].iter())
            .take_while(|&&next| next == marks[0])
            .count();
        if run == 0 {
            cursor += 1;
            continue;
        }
        let after = cursor + run;
        let space_before = chars[cursor - 1].is_whitespace();
        let space_after = (chars.get(after)).is_none_or(|next| next.is_whitespace());
        if run < marks.len() {
            other = match other {
                Some(_) if !space_before => None,
                None if !space_after => Some(cursor),
                other => other,
            };
            cursor = after;
            continue;
        }
        if cursor == body_start {
            let opens_bold = marks.len() == 1 && run == 2 && !space_after;
            if !opens_bold {
                return None;
            }
            other = Some(cursor);
            cursor = after;
            continue;
        }
        let is_of_bold = match other {
            Some(_) => !space_before,
            None => space_before || (run == 2 && !space_after),
        };
        if marks.len() == 1 && run > 1 && is_of_bold {
            (other, cursor) = match other {
                Some(_) => (None, cursor + 2),
                None => (Some(cursor), after),
            };
            continue;
        }
        let word_after =
            word_bound && (chars.get(after)).is_some_and(|next| next.is_alphanumeric());
        if space_before || word_after {
            cursor = after;
            continue;
        }
        // of two opened at one place the inner one closes first, so these signs are its own
        if other == Some(body_start) && run == marks.len() {
            return None;
        }
        let closes_it_first = other.is_some() && run > marks.len();
        let close = cursor + usize::from(closes_it_first);
        let inner: String = chars[body_start..close].iter().collect();
        return Some((inner, close + marks.len() - at));
    }
    None
}

pub fn mentioned(blocks: &[Block]) -> impl Iterator<Item = crate::AccountNumber> + '_ {
    every_block(blocks)
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::Mention(Principal::Account(number)) => Some(*number),
            _ => None,
        })
}

pub fn room_mentions(blocks: &[Block]) -> impl Iterator<Item = RoomMention> + '_ {
    every_block(blocks)
        .flat_map(Block::spans)
        .flat_map(|span| &span.marks)
        .filter_map(|mark| match mark {
            Mark::RoomMention(mention) => Some(*mention),
            _ => None,
        })
}
