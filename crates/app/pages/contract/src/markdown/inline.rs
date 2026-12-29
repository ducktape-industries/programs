//! A block's inline markdown as its text and pages marks: links, emphasis, code, strikethrough and
//! mentions read from markdown and written back, and the bare links a text holds.
use super::Names;
use crate::{AccountNumber, Marked, Style};
use std::collections::BTreeSet;
use std::ops::Range;

const DUCK: &str = "duck://";
const SCHEMES: [&str; 2] = [DUCK, "https://"];
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ']', '}', '"', '\'', '>'];

pub fn bare_links(text: &str) -> Vec<Range<usize>> {
    let mails = |within: Range<usize>| {
        let found = typed_link::mails(&text[within.clone()]).into_iter();
        found.map(move |mail| within.start + mail.start..within.start + mail.end)
    };
    let mut found = Vec::new();
    let mut from = 0;
    while let Some((start, scheme)) = next_scheme(&text[from..]).map(|(at, s)| (from + at, s)) {
        found.extend(mails(from..start));
        let rest = &text[start..];
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let link = match scheme {
            DUCK => typed_link::bare(&rest[..word]).map_or("", |(typed, _)| typed),
            _ => link_end(&rest[..word]),
        };
        if link.len() > scheme.len() {
            found.push(start..start + link.len());
        }
        from = start + word;
    }
    found.extend(mails(from..text.len()));
    found
}

fn link_end(word: &str) -> &str {
    let link = word.trim_end_matches(TRAILING);
    let opens = link.matches('(').count();
    let unbalanced = link.ends_with(')') & (link.matches(')').count() > opens);
    match unbalanced {
        true => link_end(&link[..link.len() - 1]),
        false => link,
    }
}

fn next_scheme(text: &str) -> Option<(usize, &'static str)> {
    (SCHEMES.iter())
        .filter_map(|scheme| text.find(scheme).map(|at| (at, *scheme)))
        .min_by_key(|(at, _)| *at)
}

pub fn mentioned(source: &str) -> BTreeSet<AccountNumber> {
    let mut accounts = BTreeSet::new();
    let mut from = 0;
    while let Some(at) = source[from..].find("<@") {
        let start = from + at;
        if let Some((_, account)) = mention(&source[start..]) {
            accounts.insert(account);
        }
        from = start + 2;
    }
    accounts
}

pub fn read_inline(source: &str, names: &Names) -> (String, Vec<Marked>) {
    let mut read = Read::default();
    walk(source, source, 0, names, &mut read);
    link_bare(&mut read);
    (read.text, tidy(read.marks))
}

#[derive(Default)]
struct Read {
    text: String,
    marks: Vec<Marked>,
}

fn tidy(mut marks: Vec<Marked>) -> Vec<Marked> {
    marks.retain(|mark| mark.start < mark.end);
    marks.sort_by_key(|mark| (mark.start, mark.end, rank(&mark.style)));
    marks.dedup();
    marks
}

fn same_kind(a: &Style, b: &Style) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

fn rank(style: &Style) -> u8 {
    match style {
        Style::Link(_) => 0,
        Style::Strong => 1,
        Style::Emphasis => 2,
        Style::Strikethrough => 3,
        Style::Code => 4,
        Style::Mention(_) => 5,
    }
}

fn mark(read: &mut Read, start: usize, style: Style) {
    let end = read.text.len();
    if start < end {
        read.marks.push(Marked {
            start: start as u32,
            end: end as u32,
            style,
        });
    }
}

fn link_bare(read: &mut Read) {
    let covered = |range: &Range<usize>| {
        read.marks.iter().any(|mark| {
            let holds_its_own_words =
                matches!(mark.style, Style::Link(_) | Style::Code | Style::Mention(_));
            let overlaps = ((mark.start as usize) < range.end) & (range.start < mark.end as usize);
            holds_its_own_words & overlaps
        })
    };
    let linked: Vec<Marked> = bare_links(&read.text)
        .into_iter()
        .filter(|range| !covered(range))
        .map(|range| Marked {
            start: range.start as u32,
            end: range.end as u32,
            style: Style::Link(typed_link::address(&read.text[range])),
        })
        .collect();
    read.marks.extend(linked);
}

fn walk(whole: &str, source: &str, offset: usize, names: &Names, read: &mut Read) {
    let bytes = source.as_bytes();
    let mut at = 0;
    while at < source.len() {
        let rest = &source[at..];
        let byte = bytes[at];
        let escaped = (byte == b'\\')
            .then(|| rest[1..].chars().next())
            .flatten()
            .filter(char::is_ascii_punctuation);
        if let Some(next) = escaped {
            read.text.push(next);
            at += 1 + next.len_utf8();
            continue;
        }
        if byte == b'`' {
            let run = run_of(rest, b'`');
            if let Some(close) = closing_code(&rest[run..], run) {
                let content = trim_code_padding(&rest[run..run + close]);
                let start = read.text.len();
                read.text.push_str(content);
                mark(read, start, Style::Code);
                at += run + close + run;
                continue;
            }
            read.text.push_str(&rest[..run]);
            at += run;
            continue;
        }
        if let Some((len, account)) = mention(rest) {
            let start = read.text.len();
            read.text.push('@');
            match names.get(&account) {
                Some(name) => read.text.push_str(name),
                None => read.text.push_str(&account.to_string()),
            }
            mark(read, start, Style::Mention(rest[..len].to_owned()));
            at += len;
            continue;
        }
        if let Some((inner, url, len)) = (byte == b'[').then(|| link(rest)).flatten() {
            let start = read.text.len();
            walk(whole, inner, offset + at + 1, names, read);
            mark(read, start, Style::Link(typed_link::address(url)));
            at += len;
            continue;
        }
        let emphasised = matches!(byte, b'*' | b'_' | b'~')
            .then(|| emphasis(whole, offset + at))
            .flatten();
        if let Some((styles, inner, opener, len)) = emphasised {
            let start = read.text.len();
            walk(whole, inner, offset + at + opener, names, read);
            for style in styles {
                mark(read, start, style);
            }
            at += len;
            continue;
        }
        let next = rest.chars().next().expect("a char at a char boundary");
        read.text.push(next);
        at += next.len_utf8();
    }
}

fn run_of(text: &str, byte: u8) -> usize {
    text.bytes().take_while(|each| *each == byte).count()
}

fn closing_code(text: &str, run: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'`' {
            at += 1;
            continue;
        }
        let found = run_of(&text[at..], b'`');
        if found == run {
            return Some(at);
        }
        at += found;
    }
    None
}

fn trim_code_padding(content: &str) -> &str {
    let padded = content.len() >= 2;
    let padded = padded & content.starts_with(' ') & content.ends_with(' ');
    let only_spaces = content.bytes().all(|byte| byte == b' ');
    match padded & !only_spaces {
        true => &content[1..content.len() - 1],
        false => content,
    }
}

fn mention(text: &str) -> Option<(usize, AccountNumber)> {
    let digits = text.strip_prefix("<@")?;
    let count = digits.bytes().take_while(u8::is_ascii_digit).count();
    let closed = digits[count..].starts_with('>');
    if (count == 0) | !closed {
        return None;
    }
    let account = digits[..count].parse().ok()?;
    Some((2 + count + 1, account))
}

fn link(text: &str) -> Option<(&str, &str, usize)> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut at = 0;
    let mut close = None;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            b'`' => {
                let run = run_of(&text[at..], b'`');
                at += run;
                if let Some(end) = closing_code(&text[at..], run) {
                    at += end + run;
                }
            }
            b'[' => {
                depth += 1;
                at += 1;
            }
            b']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(at);
                    break;
                }
                at += 1;
            }
            _ => at += 1,
        }
    }
    let close = close?;
    let target = text[close + 1..].strip_prefix('(')?;
    let mut depth = 1usize;
    let mut end = None;
    for (index, byte) in target.bytes().enumerate() {
        match byte {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(index);
                    break;
                }
            }
            b'\n' => return None,
            _ => {}
        }
    }
    let end = end?;
    Some((&text[1..close], &target[..end], close + 2 + end + 1))
}

type Opened<'a> = (Vec<Style>, &'a str, usize, usize);

fn emphasis(whole: &str, at: usize) -> Option<Opened<'_>> {
    let rest = &whole[at..];
    let byte = rest.as_bytes()[0];
    let run = run_of(rest, byte);
    let tries: &[usize] = match (byte, run) {
        (b'~', 2) => &[2],
        (b'~', _) => &[],
        (_, 1) => &[1],
        (_, 2) => &[2],
        _ => &[3, 2, 1],
    };
    for &opener in tries {
        let styles = match (byte, opener) {
            (b'~', _) => vec![Style::Strikethrough],
            (_, 1) => vec![Style::Emphasis],
            (_, 2) => vec![Style::Strong],
            _ => vec![Style::Strong, Style::Emphasis],
        };
        let after = rest[opener..].chars().next();
        let opens = after.is_some_and(|next| !next.is_whitespace());
        let before = whole[..at].chars().next_back();
        let inside_a_word = (byte == b'_') & before.is_some_and(char::is_alphanumeric);
        if !opens | inside_a_word {
            continue;
        }
        let body = &rest[opener..];
        let Some(close) = closer(body, byte, opener) else {
            continue;
        };
        let following = body[close + opener..].chars().next();
        let closes_inside_a_word = (byte == b'_') & following.is_some_and(char::is_alphanumeric);
        if closes_inside_a_word {
            continue;
        }
        return Some((styles, &body[..close], opener, opener + close + opener));
    }
    None
}

fn closer(body: &str, byte: u8, run: usize) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut openers: Vec<usize> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let here = bytes[at];
        if here == b'\\' {
            at += 2;
            continue;
        }
        if here == b'`' {
            let found = run_of(&body[at..], b'`');
            at += found;
            if let Some(end) = closing_code(&body[at..], found) {
                at += end + found;
            }
            continue;
        }
        if here != byte {
            at += 1;
            continue;
        }
        let found = run_of(&body[at..], byte);
        let before = body[..at].chars().next_back();
        let after = body[at + found..].chars().next();
        let can_close = before.is_some_and(|c| !c.is_whitespace());
        let can_open = after.is_some_and(|c| !c.is_whitespace());
        let mut left = found;
        if can_close {
            while left > 0 {
                let Some(top) = openers.last_mut() else {
                    break;
                };
                let used = (*top).min(left);
                *top -= used;
                left -= used;
                if *top == 0 {
                    openers.pop();
                }
            }
            let ours = openers.is_empty() & (left >= run);
            if ours {
                return Some(at + found - left);
            }
        }
        if can_open & (left > 0) {
            openers.push(left);
        }
        at += found;
    }
    None
}

pub fn write_inline(text: &str, marks: &[Marked]) -> String {
    let styled = trimmed(text, marks);
    let mentions: Vec<&Marked> = (marks.iter())
        .filter(|mark| matches!(mark.style, Style::Mention(_)))
        .collect();
    let mut cuts = vec![0, text.len()];
    for mark in styled.iter().chain(mentions.iter().copied()) {
        cuts.extend([mark.start as usize, mark.end as usize]);
    }
    cuts.retain(|cut| text.is_char_boundary(*cut));
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = String::new();
    let mut open: Vec<Style> = Vec::new();
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let covering = |mark: &&Marked| (mark.start as usize <= start) & (end <= mark.end as usize);
        let mut wanted: Vec<Style> = (styled.iter())
            .filter(covering)
            .map(|mark| mark.style.clone())
            .filter(|style| *style != Style::Code)
            .collect();
        wanted.sort_by_key(rank);
        wanted.dedup_by(|a, b| same_kind(a, b));
        let code = (styled.iter())
            .filter(covering)
            .any(|mark| mark.style == Style::Code);
        let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
        while open.len() > kept {
            let closing = open.pop().expect("an open mark");
            out.push_str(&closer_of(&closing));
        }
        for style in &wanted[kept..] {
            out.push_str(opener_of(style));
            open.push(style.clone());
        }
        let inside_a_mention = mentions
            .iter()
            .any(|mention| ((mention.start as usize) < start) & (start < mention.end as usize));
        if inside_a_mention {
            continue;
        }
        let mention = mentions
            .iter()
            .find(|mention| mention.start as usize == start);
        match (mention.map(|mention| &mention.style), code) {
            (Some(Style::Mention(id)), _) => out.push_str(id),
            (_, true) => code_span(&mut out, &text[start..end]),
            _ => escape(&mut out, text, start..end),
        }
    }
    while let Some(closing) = open.pop() {
        out.push_str(&closer_of(&closing));
    }
    out
}

fn trimmed(text: &str, marks: &[Marked]) -> Vec<Marked> {
    marks
        .iter()
        .filter(|mark| !matches!(mark.style, Style::Mention(_)))
        .filter_map(|mark| {
            let (mut start, mut end) = (mark.start as usize, mark.end as usize);
            let within = (start <= end) & (end <= text.len());
            if !within {
                return None;
            }
            let keeps_its_edges = matches!(mark.style, Style::Code | Style::Link(_));
            if !keeps_its_edges {
                let words = text.get(start..end)?;
                start += words.len() - words.trim_start().len();
                end -= words.len() - words.trim_end().len();
            }
            (start < end).then(|| Marked {
                start: start as u32,
                end: end as u32,
                style: mark.style.clone(),
            })
        })
        .collect()
}

fn opener_of(style: &Style) -> &'static str {
    match style {
        Style::Link(_) => "[",
        Style::Strong => "**",
        Style::Emphasis => "*",
        Style::Strikethrough => "~~",
        Style::Code | Style::Mention(_) => "",
    }
}

fn closer_of(style: &Style) -> String {
    match style {
        Style::Link(url) => format!("]({url})"),
        other => opener_of(other).to_owned(),
    }
}

fn code_span(out: &mut String, content: &str) {
    let mut longest = 0;
    let mut current = 0;
    for byte in content.bytes() {
        current = if byte == b'`' { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    let fence = "`".repeat(longest + 1);
    let ticks_at_an_edge = content.starts_with('`') | content.ends_with('`');
    let spaced = content.starts_with(' ') & content.ends_with(' ');
    let spaced = spaced & !content.bytes().all(|byte| byte == b' ');
    let pad = if ticks_at_an_edge | spaced { " " } else { "" };
    out.push_str(&fence);
    out.push_str(pad);
    out.push_str(content);
    out.push_str(pad);
    out.push_str(&fence);
}

fn escape(out: &mut String, text: &str, range: Range<usize>) {
    let before = |at: usize| text[..at].chars().next_back();
    let after = |at: usize| text[at..].chars().nth(1);
    for (offset, each) in text[range.clone()].char_indices() {
        let at = range.start + offset;
        let needs = match each {
            '\\' | '`' | '*' | '[' => true,
            '~' => (after(at) == Some('~')) | (before(at) == Some('~')),
            '<' => after(at) == Some('@'),
            '_' => {
                let word_before = before(at).is_some_and(char::is_alphanumeric);
                let word_after = after(at).is_some_and(char::is_alphanumeric);
                !(word_before & word_after)
            }
            _ => false,
        };
        if needs {
            out.push('\\');
        }
        out.push(each);
    }
}
