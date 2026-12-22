use rusty_mermaid_core::Direction;
use winnow::combinator::{alt, opt, repeat};
use winnow::error::{ContextError, ErrMode};
use winnow::prelude::*;
use winnow::token::{any, take_while};

/// Reads one statement of a diagram's body, or ends the parse at the start of the line it stands
/// on: nothing a parser cannot read is stepped over, in whole or a letter at a time.
pub fn read_or_stop<'i>(
    input: &mut &'i str,
    statement: impl FnOnce(&mut &'i str) -> ModalResult<bool>,
) -> ModalResult<()> {
    let start = *input;
    match statement(input) {
        Ok(true) if input.len() < start.len() => Ok(()),
        Err(ErrMode::Cut(inner)) => Err(ErrMode::Cut(inner)),
        _ => {
            *input = start;
            Err(ErrMode::Cut(ContextError::new()))
        }
    }
}

/// Tries one form of a statement: what it read, or `None` with the input back where it was. A line
/// inside it that nothing reads still ends the parse.
pub fn attempt<'i, T>(
    input: &mut &'i str,
    form: impl FnOnce(&mut &'i str) -> ModalResult<T>,
) -> ModalResult<Option<T>> {
    let start = *input;
    match form(input) {
        Ok(read) => Ok(Some(read)),
        Err(ErrMode::Backtrack(_)) => {
            *input = start;
            Ok(None)
        }
        Err(stop) => Err(stop),
    }
}

/// The form tried does not fit here.
pub fn unfit<T>() -> ModalResult<T> {
    Err(ErrMode::Backtrack(ContextError::new()))
}

fn is_inline_space(c: char) -> bool {
    c != '\n' && c != '\r' && c.is_whitespace()
}

/// Skip horizontal whitespace (any space but a newline).
pub fn ws<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(0.., is_inline_space).parse_next(input)
}

/// Whether nothing more of the statement is on this line.
pub fn at_end(input: &str) -> bool {
    let rest = input.trim_start_matches(is_inline_space);
    rest.is_empty() || rest.starts_with(['\n', '\r', ';', '}']) || rest.starts_with("%%")
}

/// A keyword in any case, as a whole word: `class` in `class A`, not in `classes`.
pub fn keyword<'i>(input: &mut &'i str, word: &str) -> ModalResult<&'i str> {
    match input.get(..word.len()) {
        Some(head)
            if head.eq_ignore_ascii_case(word)
                && !input[word.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_') =>
        {
            *input = &input[word.len()..];
            Ok(head)
        }
        _ => unfit(),
    }
}

/// The rest of the line without its newline, trimmed.
pub fn rest_of_line<'i>(input: &mut &'i str) -> &'i str {
    let end = input.find('\n').unwrap_or(input.len());
    let line = input[..end].trim();
    *input = &input[end..];
    line
}

/// A line mermaid reads and this drawing has no use for: it starts with one of `words`.
pub fn ignored_line(input: &mut &str, words: &[&str]) -> ModalResult<()> {
    for word in words {
        if attempt(input, |input| keyword(input, word))?.is_some() {
            rest_of_line(input);
            return Ok(());
        }
    }
    unfit()
}

/// What stands before, between and after a pair of brackets, the closing one the last after the
/// opening one.
pub fn bracketed(s: &str, open: char, close: char) -> Option<(&str, &str, &str)> {
    let (before, rest) = s.split_once(open)?;
    let (between, after) = rest.rsplit_once(close)?;
    Some((before, between, after))
}

/// Whether nothing but a comment is left of a line.
pub fn line_ends(rest: &str) -> bool {
    let rest = rest.trim_start();
    rest.is_empty() || rest.starts_with("%%")
}

/// A number as a diagram writes one; what is none is `None`, for its line to be an error.
pub fn number(s: &str) -> Option<f64> {
    s.trim()
        .parse()
        .ok()
        .filter(|number: &f64| number.is_finite())
}

/// A list's items: a comma between quotes is of its item.
pub fn comma_list(s: &str) -> Vec<&str> {
    let mut quoted = false;
    s.split(|c: char| {
        quoted ^= c == '"';
        c == ',' && !quoted
    })
    .map(str::trim)
    .collect()
}

/// How deep each line of a tree stands: one under the nearest line above that is indented less.
pub fn depths(indents: impl IntoIterator<Item = usize>) -> Vec<usize> {
    let mut above: Vec<usize> = Vec::new();
    indents
        .into_iter()
        .map(|indent| {
            while above.last().is_some_and(|held| *held >= indent) {
                above.pop();
            }
            above.push(indent);
            above.len() - 1
        })
        .collect()
}

/// Ends the parse at the line `opened` stands on: it opens a block nothing closes.
pub fn unclosed<'i, T>(input: &mut &'i str, opened: &'i str) -> ModalResult<T> {
    *input = opened;
    Err(ErrMode::Cut(ContextError::new()))
}

/// Skip whitespace including newlines.
pub fn ws_nl<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    take_while(0.., |c: char| c.is_whitespace()).parse_next(input)
}

/// Skip a `%%` line comment (consumes through end of line, not the newline itself).
pub fn line_comment<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    ("%%", take_while(0.., |c: char| c != '\n'))
        .take()
        .parse_next(input)
}

/// Skip any combination of whitespace, newlines, `;` between statements, and `%%` comments.
pub fn skip<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    repeat::<_, _, (), _, _>(
        0..,
        alt((
            take_while(1.., |c: char| c.is_whitespace() || c == ';'),
            line_comment,
        )),
    )
    .take()
    .parse_next(input)
}

/// Statement separator: semicolon or newline (with surrounding whitespace/comments).
pub fn separator(input: &mut &str) -> ModalResult<()> {
    (
        ws,
        opt(line_comment),
        alt((
            ";".void(),
            winnow::combinator::peek(winnow::token::one_of(['\n', '\r'])).void(),
            winnow::combinator::eof.void(),
        )),
    )
        .void()
        .parse_next(input)
}

/// Parse an identifier: a letter of any script or `_`, then letters, digits and `_`.
pub fn identifier<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    (
        any.verify(|c: &char| c.is_alphabetic() || *c == '_'),
        take_while(0.., |c: char| c.is_alphanumeric() || c == '_'),
    )
        .take()
        .parse_next(input)
}

/// Parse a mermaid node ID, as its `NODE_STRING` and `UNICODE_TEXT` read one: letters and digits of
/// any script, `_`, and the punctuation no other flowchart token starts with.
pub fn node_id<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    id_of(input, |c| {
        c.is_alphanumeric() || "_!#$%'*+.?\\/=".contains(c)
    })
}

/// Parse an ID of the letters `part` names. A `-` joins two of them, and is not of the ID where it
/// starts an edge (before `-`, `>` or `.`); likewise `=` before `=`, and `%` before `%`.
pub fn id_of<'i>(input: &mut &'i str, part: impl Fn(char) -> bool) -> ModalResult<&'i str> {
    let mut end = 0;
    for (at, c) in input.char_indices() {
        let next = input[at + c.len_utf8()..].chars().next();
        let joins = match c {
            '-' => at > 0 && next.is_some_and(|next| !matches!(next, '-' | '>' | '.')),
            '=' | '%' => part(c) && next.is_some_and(|next| next != c),
            _ => part(c),
        };
        if !joins {
            break;
        }
        end = at + c.len_utf8();
    }
    if end == 0 {
        return unfit();
    }
    let (id, rest) = input.split_at(end);
    *input = rest;
    Ok(id)
}

/// Parse a double-quoted string, returning the content between quotes.
pub fn quoted_string<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    ('"', take_while(0.., |c: char| c != '"'), '"')
        .map(|(_, content, _): (_, &str, _)| content)
        .parse_next(input)
}

/// Convert `\uXXXX` escape sequences to actual Unicode characters.
/// Leaves other backslash sequences (e.g. `\n`, `\\`) untouched.
pub fn unescape_unicode(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            // Peek at next char
            let mut peek = chars.clone();
            if peek.next() == Some('u') {
                let hex: String = peek.clone().take(4).collect();
                if hex.len() == 4
                    && hex.chars().all(|h| h.is_ascii_hexdigit())
                    && let Some(decoded) =
                        u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                {
                    result.push(decoded);
                    // Advance past 'u' + 4 hex digits
                    chars.next(); // 'u'
                    for _ in 0..4 {
                        chars.next();
                    }
                    continue;
                }
            }
            result.push(c);
        } else {
            result.push(c);
        }
    }
    result
}

/// Parse a direction keyword: TB, TD, BT, LR, RL.
pub fn direction(input: &mut &str) -> ModalResult<Direction> {
    alt((
        "TB".value(Direction::TB),
        "TD".value(Direction::TB),
        "BT".value(Direction::BT),
        "LR".value(Direction::LR),
        "RL".value(Direction::RL),
    ))
    .parse_next(input)
}

/// Consume text until hitting `close_delim`, handling nested quotes.
/// Returns the content (not including the delimiter).
pub fn text_until<'i>(close_delim: char, input: &mut &'i str) -> ModalResult<&'i str> {
    let mut depth = 0usize;
    let mut in_quotes = false;
    let start = *input;

    loop {
        if input.is_empty() {
            return Err(winnow::error::ErrMode::Backtrack(
                winnow::error::ContextError::new(),
            ));
        }
        let Some(c) = input.chars().next() else {
            return Err(winnow::error::ErrMode::Backtrack(
                winnow::error::ContextError::new(),
            ));
        };
        if c == '"' {
            in_quotes = !in_quotes;
            *input = &input[1..];
        } else if in_quotes {
            *input = &input[c.len_utf8()..];
        } else if c == close_delim && depth == 0 {
            let consumed = &start[..start.len() - input.len()];
            return Ok(consumed);
        } else {
            if c == '[' || c == '(' || c == '{' {
                depth += 1;
            } else if (c == ']' || c == ')' || c == '}') && depth > 0 {
                depth -= 1;
            }
            *input = &input[c.len_utf8()..];
        }
    }
}

/// Strip HTML tags from label text for text measurement.
/// `<b>Bold</b>` → `Bold`, `Line 1<br/>Line 2` → `Line 1\nLine 2`.
pub fn strip_html_tags(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find('<') {
        // Check for HTML entity at this position (before checking for tag)
        let before_tag = &rest[..start];
        // Decode entities in the text before the <
        result.push_str(&decode_html_entities(before_tag));
        if let Some(end) = rest[start..].find('>') {
            let tag = &rest[start..start + end + 1];
            // Convert line-break tags to newlines for multi-line rendering
            if tag.eq_ignore_ascii_case("<br>")
                || tag.eq_ignore_ascii_case("<br/>")
                || tag.eq_ignore_ascii_case("<br />")
            {
                result.push('\n');
            }
            rest = &rest[start + end + 1..];
        } else {
            // No closing '>' — treat rest as plain text
            result.push_str(&decode_html_entities(&rest[start..]));
            rest = "";
        }
    }
    result.push_str(&decode_html_entities(rest));
    result
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

/// Parse `:::className`, returning the class name.
pub fn style_class<'i>(input: &mut &'i str) -> ModalResult<&'i str> {
    (":::", node_id).map(|(_, name)| name).parse_next(input)
}

#[cfg(test)]
#[path = "tokens_tests.rs"]
mod tokens_tests;
