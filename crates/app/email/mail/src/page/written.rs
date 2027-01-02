//! What a letter says, written as a page that any mail program draws, and as text for one that draws
//! none.
use prose::{Block, Marker, Marks, Text};

use super::{BULLET, Piece, begins};

const BEGINS: &str = "<!doctype html>\n<html><head><meta charset=\"utf-8\"></head><body>\
    <div style=\"font-family:Arial,Helvetica,sans-serif;font-size:14px;line-height:1.5\">\n";
const ENDS: &str = "</div></body></html>\n";
const TASK: &str = "<li style=\"list-style-type:none\">";
const QUOTE: &str = "<blockquote style=\"margin:0 0 0 .8ex;border-left:2px solid #ccc;\
    padding-left:1ex\">\n";
const CODE: &str = "<pre style=\"margin:1em 0;padding:8px;background:#f5f5f5;white-space:pre-wrap\">\
    <code";
const TABLE: &str = "<table style=\"border-collapse:collapse;margin:1em 0\">\n";
const CELL: &str = " style=\"border:1px solid #ccc;padding:4px 8px;text-align:left\">";
/// What a link in a letter may open for whoever gets it, who need not be on any network.
const OUTSIDE: [&str; 3] = ["https://", "http://", "mailto:"];

pub(crate) fn escaped(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            c => escaped.push(c),
        }
    }
    escaped
}

/// Words as a page keeps them, its lines ended where theirs are.
pub(crate) fn lines(text: &str) -> String {
    escaped(text).replace('\n', "<br>\n")
}

/// The number an item stands under, or none under a bullet.
type Number = Option<u64>;

/// What list an item belongs to; none for a footnote, or what goes on after a picture in an item.
fn listed(block: &Block) -> Option<Number> {
    let Block::Item(marker, _) = block else {
        return None;
    };
    match marker {
        Marker::Task { .. } => Some(None),
        Marker::Sign(sign) if sign == BULLET => Some(None),
        Marker::Sign(sign) => sign.strip_suffix('.')?.parse().ok().map(Some),
    }
}

fn goes_on(one: &Block, next: &Block) -> bool {
    match (listed(one), listed(next)) {
        (Some(None), Some(None)) => true,
        (Some(Some(one)), Some(Some(next))) => one.checked_add(1) == Some(next),
        _ => false,
    }
}

/// The words before an item's own: a task's box, or a sign no list draws.
fn sign(marker: &Marker) -> &str {
    match marker {
        Marker::Task { done: true } => "\u{2611} ",
        Marker::Task { done: false } => "\u{2610} ",
        Marker::Sign(sign) => sign,
    }
}

fn leads_out(link: &str) -> bool {
    OUTSIDE.iter().any(|scheme| begins(link, scheme))
}

struct Page(String);

impl Page {
    fn put(&mut self, pieces: &[&str]) {
        pieces.iter().for_each(|piece| self.0.push_str(piece));
    }

    fn words(&mut self, text: &Text) {
        for (words, marks) in text.pieces() {
            let link = marks.link.as_deref().filter(|link| leads_out(link));
            if let Some(link) = link {
                self.put(&["<a href=\"", &escaped(link), "\">"]);
            }
            let tags = [
                (marks.bold, "strong"),
                (marks.italic, "em"),
                (marks.strike, "s"),
                (marks.code, "code"),
            ];
            let tags = tags.iter().filter(|(is_so, _)| *is_so).map(|(_, tag)| *tag);
            let tags: Vec<&str> = tags.collect();
            tags.iter().for_each(|tag| self.put(&["<", tag, ">"]));
            self.put(&[&lines(words)]);
            let ends = tags.iter().rev();
            ends.for_each(|tag| self.put(&["</", tag, ">"]));
            if link.is_some() {
                self.put(&["</a>"]);
            }
        }
    }

    fn item(&mut self, marker: &Marker, body: &[Block]) {
        match marker {
            Marker::Task { .. } => self.put(&[TASK, sign(marker)]),
            Marker::Sign(_) => self.put(&["<li>"]),
        }
        let under = match body {
            [Block::Paragraph(text), under @ ..] => {
                self.words(text);
                under
            }
            under => under,
        };
        self.blocks(under.iter());
        self.put(&["</li>\n"]);
    }

    fn row(&mut self, row: &[Text], cell: &str) {
        self.put(&["<tr>"]);
        for text in row {
            self.put(&["<", cell, CELL]);
            self.words(text);
            self.put(&["</", cell, ">"]);
        }
        self.put(&["</tr>\n"]);
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Heading(level, text) => {
                let tag = format!("h{}>", level.clamp(&1, &6));
                self.put(&["<", &tag]);
                self.words(text);
                self.put(&["</", &tag, "\n"]);
            }
            Block::Paragraph(text) => {
                self.put(&["<p>"]);
                self.words(text);
                self.put(&["</p>\n"]);
            }
            Block::Item(marker, body) => {
                if !sign(marker).is_empty() {
                    self.put(&["<p>", &escaped(sign(marker)), "</p>\n"]);
                }
                self.blocks(body.iter());
            }
            Block::Code(lang, code) => {
                self.put(&[CODE]);
                if !lang.is_empty() {
                    self.put(&[" class=\"language-", &escaped(lang), "\""]);
                }
                self.put(&[">", &escaped(code), "</code></pre>\n"]);
            }
            Block::Quote(body) => {
                self.put(&[QUOTE]);
                self.blocks(body.iter());
                self.put(&["</blockquote>\n"]);
            }
            Block::Rule => self.put(&["<hr>\n"]),
            Block::Table(rows) => {
                self.put(&[TABLE]);
                for (at, row) in rows.iter().enumerate() {
                    self.row(row, if at == 0 { "th" } else { "td" });
                }
                self.put(&["</table>\n"]);
            }
        }
    }

    fn blocks<'a>(&mut self, said: impl Iterator<Item = &'a Block>) {
        let said: Vec<&Block> = said.collect();
        for group in said.chunk_by(|one, next| goes_on(one, next)) {
            let ends = match listed(group[0]) {
                None => {
                    group.iter().for_each(|block| self.block(block));
                    continue;
                }
                Some(None) => {
                    self.put(&["<ul>\n"]);
                    "</ul>\n"
                }
                Some(Some(first)) => {
                    self.put(&["<ol start=\"", &first.to_string(), "\">\n"]);
                    "</ol>\n"
                }
            };
            for block in group {
                if let Block::Item(marker, body) = block {
                    self.item(marker, body);
                }
            }
            self.put(&[ends]);
        }
    }
}

fn said_block(piece: &Piece) -> Option<&Block> {
    match piece {
        Piece::Said(block) => Some(block),
        Piece::Picture { .. } => None,
    }
}

/// Every piece as a page, its pictures named by the ids they go with the letter under.
pub fn written(said: &[Piece]) -> String {
    let mut page = Page(BEGINS.to_owned());
    for group in said.chunk_by(|one, next| said_block(one).is_some() & said_block(next).is_some()) {
        match &group[0] {
            Piece::Said(_) => page.blocks(group.iter().filter_map(said_block)),
            Piece::Picture { id, words } => {
                let (id, words) = (escaped(&id.replace('%', "%25")), escaped(words));
                page.put(&["<p><img src=\"cid:", &id, "\" alt=\"", &words]);
                page.put(&["\" style=\"max-width:100%\"></p>\n"]);
            }
        }
    }
    page.0.push_str(ENDS);
    page.0
}

fn plain_words(text: &Text) -> String {
    let mut plain = String::with_capacity(text.text.len());
    let pieces = text.pieces();
    for of_one_link in pieces.chunk_by(|(_, one), (_, next)| one.link == next.link) {
        let words: String = of_one_link.iter().map(|(words, _)| *words).collect();
        plain.push_str(&words);
        let Marks { link, .. } = &of_one_link[0].1;
        let unsaid = link.as_deref().filter(|link| leads_out(link));
        let unsaid = unsaid.map(|link| link.strip_prefix("mailto:").unwrap_or(link));
        let unsaid = unsaid.filter(|link| !words.contains(link.trim_end_matches('/')));
        if let Some(link) = unsaid {
            plain.extend([" <", link, ">"]);
        }
    }
    plain
}

/// The lines after the first, or before each, begun with `with`.
fn begun(lines: Vec<String>, first: &str, with: &str) -> Vec<String> {
    let begun = lines.into_iter().enumerate().map(|(at, line)| {
        let begins = if at == 0 { first } else { with };
        format!("{begins}{line}").trim_end().to_owned()
    });
    begun.collect()
}

fn plain_lines(block: &Block) -> Vec<String> {
    let lines_of = |text: &str| text.lines().map(str::to_owned).collect();
    match block {
        Block::Heading(_, text) | Block::Paragraph(text) => lines_of(&plain_words(text)),
        Block::Item(marker, body) => {
            let sign = sign(marker).trim_end();
            let first = if sign.is_empty() {
                String::new()
            } else {
                format!("{sign} ")
            };
            let under = " ".repeat(first.chars().count());
            begun(plain_blocks(body.iter(), true), &first, &under)
        }
        Block::Code(_, code) => lines_of(code),
        Block::Quote(body) => begun(plain_blocks(body.iter(), false), "> ", "> "),
        Block::Rule => vec!["---".to_owned()],
        Block::Table(rows) => {
            let row = |row: &Vec<Text>| row.iter().map(plain_words).collect::<Vec<_>>().join(" | ");
            rows.iter().map(row).collect()
        }
    }
}

/// The lines of each block, an empty one between two that are not items of one list. A list under an
/// item stands right under its words.
fn plain_blocks<'a>(said: impl Iterator<Item = &'a Block>, is_in_an_item: bool) -> Vec<String> {
    let mut lines = Vec::new();
    let mut before: Option<&Block> = None;
    for block in said {
        let is_led_to = match before {
            Some(Block::Item(..)) => true,
            Some(Block::Paragraph(_)) => is_in_an_item,
            _ => false,
        };
        let is_tight = is_led_to & matches!(block, Block::Item(..));
        let is_apart = before.is_some() & !is_tight;
        if is_apart {
            lines.push(String::new());
        }
        lines.extend(plain_lines(block));
        before = Some(block);
    }
    lines
}

/// Every piece as text alone, each picture by its words.
pub fn plain(said: &[Piece]) -> String {
    let groups = said.chunk_by(|one, next| said_block(one).is_some() & said_block(next).is_some());
    let groups = groups.map(|group| match &group[0] {
        Piece::Said(_) => plain_blocks(group.iter().filter_map(said_block), false).join("\n"),
        Piece::Picture { words, .. } if words.is_empty() => String::new(),
        Piece::Picture { words, .. } => format!("[{words}]"),
    });
    let groups: Vec<String> = groups.filter(|group| !group.is_empty()).collect();
    groups.join("\n\n")
}

#[cfg(test)]
#[path = "../tests/written.rs"]
mod tests;
