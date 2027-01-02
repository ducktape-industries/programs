//! Rows of words between commas, semicolons, tabs or bars, in whichever letters they were saved.
use std::borrow::Cow;

use crate::{Cell, Is, Row, Sheet, Wears};

const BETWEEN: [char; 4] = [',', ';', '\t', '|'];
/// How many lines say what stands between the words.
const LOOKED_AT: usize = 30;

fn letters(bytes: &[u8]) -> Cow<'_, str> {
    if let Some((encoding, mark)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding.decode_without_bom_handling(&bytes[mark..]).0;
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let (korean, _, is_wrong) = encoding_rs::EUC_KR.decode(bytes);
    match is_wrong {
        true => encoding_rs::WINDOWS_1252.decode(bytes).0,
        false => korean,
    }
}

/// The words of each line, those in quotes with what stands in them.
fn lines(text: &str, between: char) -> impl Iterator<Item = Vec<String>> + '_ {
    let mut letters = text.chars().peekable();
    std::iter::from_fn(move || {
        letters.peek()?;
        let mut line = Vec::new();
        let mut word = String::new();
        let mut is_quoted = false;
        while let Some(letter) = letters.next() {
            match letter {
                '\r' => {}
                '"' if is_quoted => match letters.next_if_eq(&'"') {
                    Some(quote) => word.push(quote),
                    None => is_quoted = false,
                },
                '"' if word.trim().is_empty() => {
                    word.clear();
                    is_quoted = true;
                }
                letter if is_quoted => word.push(letter),
                letter if letter == between => line.push(std::mem::take(&mut word)),
                '\n' => break,
                letter => word.push(letter),
            }
        }
        line.push(word);
        Some(line)
    })
}

/// What stands between the words: that by which most lines have as many as the first ones.
fn stands_between(text: &str) -> char {
    let agree = |between: &char| {
        let counts: Vec<usize> = lines(text, *between)
            .take(LOOKED_AT)
            .map(|line| line.len())
            .filter(|count| *count > 1)
            .collect();
        let alike = |count: &usize| counts.iter().filter(|other| *other == count).count();
        counts.iter().map(|count| (alike(count), *count)).max()
    };
    let most = BETWEEN.iter().filter_map(|one| Some((agree(one)?, one)));
    most.max_by_key(|(agree, _)| *agree)
        .map_or(',', |(_, one)| *one)
}

/// Whether the bytes are words. Those of a picture or another program's file hold noughts, and words do
/// only in letters of two bytes, whose first two say so.
fn are_words(bytes: &[u8]) -> bool {
    encoding_rs::Encoding::for_bom(bytes).is_some() | !bytes.contains(&0)
}

pub(crate) fn read(bytes: &[u8]) -> Option<Sheet> {
    if !are_words(bytes) {
        return None;
    }
    let text = letters(bytes);
    let said = text.strip_prefix("sep=").and_then(|rest| {
        let between = rest.chars().next()?;
        Some((between, rest.split_once('\n')?.1))
    });
    let (between, text, first) = match said {
        Some((between, rest)) => (between, rest, 2),
        None => (stands_between(&text), text.as_ref(), 1),
    };
    let rows = lines(text, between).zip(first..).map(|(line, at)| {
        let cells = line.into_iter().map(|word| Cell {
            is: match word.trim().is_empty() {
                true => Is::Nothing,
                false => Is::Text(word),
            },
            wears: Wears::Plain,
            formula: None,
        });
        Row {
            at,
            cells: cells.collect(),
        }
    });
    Some(Sheet {
        name: String::new(),
        rows: rows
            .filter(|row| row.cells.iter().any(|cell| !cell.is.is_nothing()))
            .collect(),
    })
}
