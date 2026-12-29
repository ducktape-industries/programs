//! What a letter's writer typed, in the markup of a message, as a mail carries it: a page with the
//! pictures that stand in it, the same words as text, and the files that hang under them.
use std::collections::BTreeSet;

use conversations_contract::document::{Mentions, read};
use conversations_contract::message::{closes_code, code_opening};
use conversations_contract::parse_message;
use conversations_contract::view::Names;
use email_contract::File;
use mail::page::{Piece, plain, written};
use mail::reading::is_a_picture;
use prose::{Block, Marks, Text};

/// The `text` and the `files` of a letter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Says {
    pub text: String,
    pub files: Vec<File>,
}

/// One part of a letter as it is typed, from its first word to its last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    /// Words in the markup of a message, which ends where they do.
    Words(&'a str),
    /// The picture at this place among the letter's files, and what it shows in words.
    Picture(usize, &'a str),
}

/// Each line, where it begins, and whether the code of a line before it is still open.
fn lines(words: &str) -> impl Iterator<Item = (usize, &str, bool)> {
    let mut open: Option<usize> = None;
    let mut at = 0;
    words.split_inclusive('\n').map(move |whole| {
        let (start, line) = (at, whole.trim_end_matches(['\r', '\n']));
        at += whole.len();
        let is_code = open.is_some();
        open = match open {
            Some(ticks) => (!closes_code(line, ticks)).then_some(ticks),
            None => code_opening(line).map(|(ticks, _)| ticks.len()),
        };
        (start, line, is_code)
    })
}

/// What a line that puts a picture says of it, and the name it calls it by.
fn picture(line: &str) -> Option<(&str, &str)> {
    let within = line.trim().strip_prefix("![")?.strip_suffix(')')?;
    within.split_once("](")
}

/// A letter typed as one text, cut at each line that puts a picture: `![The chart](chart.png)` is the
/// file of that name.
pub fn parts<'a>(typed: &'a str, files: &[File]) -> Vec<Part<'a>> {
    let stands = |line: &'a str| {
        let (words, name) = picture(line)?;
        let is_it = |file: &File| (file.name == name) & is_a_picture(file.kind());
        Some(Part::Picture(files.iter().position(is_it)?, words))
    };
    let mut parts = Vec::new();
    let mut from = 0;
    for (start, line, is_code) in lines(typed) {
        let picture = (!is_code).then(|| stands(line)).flatten();
        if let Some(picture) = picture {
            parts.extend([Part::Words(&typed[from..start]), picture]);
            from = start + line.len();
        }
    }
    parts.push(Part::Words(&typed[from..]));
    parts
}

/// The lines that stand together, cut at each empty one outside code.
fn passages(words: &str) -> Vec<String> {
    let mut passages = vec![Vec::new()];
    for (_, line, is_code) in lines(words) {
        let ends = !is_code & line.trim().is_empty();
        match passages.last_mut().filter(|_| !ends) {
            Some(passage) => passage.push(line),
            None => passages.push(Vec::new()),
        }
    }
    passages.retain(|passage| !passage.is_empty());
    passages.iter().map(|passage| passage.join("\n")).collect()
}

/// Whether two lines are of one paragraph: an empty line in a quote ends one.
fn goes_on(before: &Text, line: &Text) -> bool {
    !before.text.is_empty() & !line.text.is_empty()
}

/// The lines of a paragraph as one: a message keeps each as a paragraph of its own.
fn joined(blocks: Vec<Block>) -> Vec<Block> {
    let mut whole: Vec<Block> = Vec::with_capacity(blocks.len());
    for block in blocks {
        match block {
            Block::Paragraph(line) => match whole.last_mut() {
                Some(Block::Paragraph(before)) if goes_on(before, &line) => {
                    before.push("\n", Marks::default());
                    before.append(line);
                }
                _ => whole.push(Block::Paragraph(line)),
            },
            Block::Quote(lines) => whole.push(Block::Quote(joined(lines))),
            block => whole.push(block),
        }
    }
    let is_blank = |block: &Block| matches!(block, Block::Paragraph(text) if text.text.is_empty());
    whole.retain(|block| !is_blank(block));
    whole
}

fn id(file: usize) -> String {
    format!("picture-{}", file + 1)
}

/// What a letter of these parts says and carries. A file that no part puts hangs under the words.
pub fn formatted(parts: &[Part], files: Vec<File>) -> Says {
    let mut said = Vec::new();
    let mut standing = BTreeSet::new();
    for part in parts {
        match *part {
            Part::Words(words) => {
                let blocks = passages(words).into_iter().flat_map(|passage| {
                    let blocks = parse_message(&passage);
                    joined(read(&blocks, &Names::empty(), Mentions::NameOnly))
                });
                said.extend(blocks.map(Piece::Said));
            }
            Part::Picture(file, words) => {
                standing.insert(file);
                let (id, words) = (id(file), words.to_owned());
                said.push(Piece::Picture { id, words });
            }
        }
    }
    let page = (!said.is_empty()).then(|| File::page(written(&said)));
    let files = files.into_iter().enumerate();
    let files = files.map(|(at, file)| match standing.contains(&at) {
        true => file.standing(&id(at)),
        false => file,
    });
    Says {
        text: plain(&said),
        files: page.into_iter().chain(files).collect(),
    }
}

#[cfg(test)]
#[path = "tests/formatted.rs"]
mod tests;
