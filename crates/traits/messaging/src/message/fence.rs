//! Where code stands in a message's lines: the one reading of a code block's edges, shared by the parse, the markup and
//! whoever writes in the text. Three backticks or more open a block of lines, which as many alone on a line close, so
//! code holds a shorter run as its own. A line that closes what it opens is one line of code, and leaves the lines
//! under it alone.
use std::ops::Range;

const LEAST: usize = 3;

/// The code that opens at a line, each range but `body` and `end` in that line's bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CodeLines {
    /// Its language: the one word after the ticks.
    pub(super) lang: Range<usize>,
    /// The code the opening line holds itself: a whole line of code, or the first of several, where more than one word
    /// follows the ticks.
    pub(super) beside: Range<usize>,
    /// The lines of code under the opening one.
    pub(super) body: Range<usize>,
    /// One past the last line, the closing one included.
    pub(super) end: usize,
    /// Whether the opening line closes it too.
    pub(super) closes_beside: bool,
}

impl CodeLines {
    /// The code opening at `lines[at]`, if any does: ticks nothing closes and nothing follows are words.
    pub(super) fn at(lines: &[&str], at: usize) -> Option<CodeLines> {
        let line = lines[at];
        if let Some(beside) = one_line(line) {
            return Some(CodeLines {
                lang: beside.start..beside.start,
                beside,
                body: at + 1..at + 1,
                end: at + 1,
                closes_beside: true,
            });
        }
        let (ticks, words) = code_opening(line)?;
        let closer = (at + 1..lines.len()).find(|&next| closes_code(lines[next], ticks.len()));
        let names_a_language = !line[words.clone()].contains(char::is_whitespace);
        let (lang, beside) = match names_a_language {
            true => (words.clone(), words.end..words.end),
            false => (words.start..words.start, words),
        };
        let body = at + 1..closer.unwrap_or(lines.len());
        let says_something = !beside.is_empty()
            || lines[body.clone()]
                .iter()
                .any(|line| !line.trim().is_empty());
        (closer.is_some() || says_something).then_some(CodeLines {
            lang,
            beside,
            end: closer.map_or(lines.len(), |closer| closer + 1),
            body,
            closes_beside: false,
        })
    }

    pub(super) fn text(&self, lines: &[&str]) -> String {
        let beside = &lines[self.body.start - 1][self.beside.clone()];
        let beside = (!beside.is_empty()).then_some(beside);
        let code: Vec<&str> = (beside.into_iter())
            .chain(lines[self.body.clone()].iter().copied())
            .collect();
        code.join("\n")
    }
}

/// The ticks a line opens a block of lines with, and what follows them, trimmed.
pub fn code_opening(line: &str) -> Option<(Range<usize>, Range<usize>)> {
    let ticks = ticks_leading(line)?;
    let rest = &line[ticks.end..];
    if rest.contains('`') {
        return None;
    }
    let from = ticks.end + rest.len() - rest.trim_start().len();
    Some((ticks, from..from + rest.trim().len()))
}

/// Whether a line closes the block `ticks` backticks opened.
pub fn closes_code(line: &str, ticks: usize) -> bool {
    let line = line.trim();
    line.len() >= ticks && line.bytes().all(|byte| byte == b'`')
}

/// Where the block the text ends inside of opens, if none closed it.
pub fn code_left_open(text: &str) -> Option<usize> {
    let mut open: Option<(usize, usize)> = None;
    let mut at = 0;
    for line in text.split('\n') {
        open = match open {
            Some((_, ticks)) if closes_code(line, ticks) => None,
            Some(open) => Some(open),
            None => code_opening(line).map(|(ticks, _)| (at, ticks.len())),
        };
        at += line.len() + 1;
    }
    open.map(|(at, _)| at)
}

/// The backticks that fence `code` in lines of its own, more than any line of it is made of.
pub fn fence_for(code: &str) -> String {
    let within = (code.lines())
        .filter(|line| closes_code(line, LEAST))
        .map(|line| line.trim().len() + 1);
    "`".repeat(within.max().unwrap_or(LEAST))
}

fn ticks_leading(line: &str) -> Option<Range<usize>> {
    let from = line.len() - line.trim_start().len();
    let ticks = line[from..]
        .bytes()
        .take_while(|&byte| byte == b'`')
        .count();
    (ticks >= LEAST).then_some(from..from + ticks)
}

fn one_line(line: &str) -> Option<Range<usize>> {
    let ticks = ticks_leading(line)?;
    let whole = line.trim_end();
    let code = whole.get(ticks.end..whole.len().checked_sub(ticks.len())?)?;
    let closes_it = whole[ticks.end + code.len()..]
        .bytes()
        .all(|byte| byte == b'`');
    let held = code
        .split(|c: char| c != '`')
        .any(|run| run.len() == ticks.len());
    let is_code = closes_it & !held & !code.trim().is_empty() & !code.ends_with('`');
    let from = ticks.end + code.len() - code.trim_start().len();
    is_code.then(|| from..from + code.trim().len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::message::{Block, Mark, parse_message, typed_text};

    fn code(lang: Option<&str>, text: &str) -> Block {
        Block::Code {
            lang: lang.map(str::to_owned),
            text: text.to_owned(),
        }
    }

    #[test]
    fn a_line_that_closes_its_own_ticks_is_one_line_of_code_and_the_next_stays_words() {
        let said = parse_message("```ls -la```\nand then this");
        assert_eq!(
            said,
            [code(None, "ls -la"), Block::paragraph("and then this")]
        );
        assert_eq!(parse_message("  ``` ls ```  "), [code(None, "ls")]);
        assert_eq!(parse_message("````a ``` b````"), [code(None, "a ``` b")]);
        assert_eq!(parse_message("```안녕```"), [code(None, "안녕")]);
    }

    #[test]
    fn ticks_closed_in_a_sentence_are_code_in_that_sentence() {
        let said = parse_message("```ls``` lists them\nnext");
        let [Block::Paragraph(spans), Block::Paragraph(_)] = said.as_slice() else {
            panic!("{said:?}");
        };
        assert_eq!(spans[0].text, "ls");
        assert_eq!(spans[0].marks, [Mark::Code]);
        assert_eq!(spans[1].text, " lists them");
    }

    #[test]
    fn a_block_of_lines_names_one_word_as_its_language_and_keeps_more_words_as_code() {
        assert_eq!(
            parse_message("```rust\nlet a;\n```"),
            [code(Some("rust"), "let a;")]
        );
        assert_eq!(
            parse_message("```ls -la\npwd\n```"),
            [code(None, "ls -la\npwd")]
        );
        assert_eq!(
            parse_message("```\n\na\n\n```\nb"),
            [code(None, "\na\n"), Block::paragraph("b")]
        );
    }

    #[test]
    fn ticks_nothing_follows_and_nothing_closes_are_words() {
        for lone in ["```", "```rust", "``````", "```\n\n"] {
            assert_eq!(
                parse_message(lone),
                [Block::paragraph(lone.trim())],
                "{lone:?}"
            );
        }
        assert_eq!(parse_message("```\n```"), [code(None, "")]);
        assert_eq!(parse_message("```\nls"), [code(None, "ls")]);
    }

    #[test]
    fn longer_ticks_hold_shorter_ones_and_are_typed_back_so() {
        let guide = "Run:\n```\nls\n```\n/// ```";
        let typed = format!("````md\n{guide}\n````");
        assert_eq!(parse_message(&typed), [code(Some("md"), guide)]);
        assert_eq!(typed_text(&parse_message(&typed)), typed);
        assert_eq!(fence_for("ls"), "```");
        assert_eq!(fence_for("`````"), "``````");
        assert_eq!(fence_for("a ``` b"), "```");
    }

    #[test]
    fn a_block_no_line_closed_is_open_where_it_opened() {
        assert_eq!(code_left_open("a\n```rust\nlet"), Some(2));
        assert_eq!(code_left_open("````\n```"), Some(0));
        assert_eq!(code_left_open("```ls```\nwords"), None);
        assert_eq!(code_left_open("```\nls\n```\nwords"), None);
    }
}
