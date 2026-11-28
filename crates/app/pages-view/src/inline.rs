//! A block's inline markdown: the words as its field shows them, the marks drawn over them and
//! the mentions held whole, read from markdown and written back as markdown.
use std::collections::BTreeMap;

use view::wire::{Mark, TextMark, TextRange, TextToken};

pub(crate) type Names = BTreeMap<u64, String>;

const SCHEMES: [&str; 2] = ["duck://", "https://"];
const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ')', ']', '}', '"', '\'', '>'];

pub(crate) fn bare_links(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some((start, scheme)) = next_scheme(&text[from..]).map(|(at, s)| (from + at, s)) {
        let rest = &text[start..];
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let link = rest[..word].trim_end_matches(TRAILING);
        if link.len() > scheme.len() {
            found.push(start..start + link.len());
        }
        from = start + word;
    }
    found
}

fn next_scheme(text: &str) -> Option<(usize, &'static str)> {
    (SCHEMES.iter())
        .filter_map(|scheme| text.find(scheme).map(|at| (at, *scheme)))
        .min_by_key(|(at, _)| *at)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Inline {
    pub(crate) text: String,
    pub(crate) marks: Vec<TextMark>,
    pub(crate) tokens: Vec<TextToken>,
}

impl Inline {
    pub(crate) fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub(crate) fn is_markdown(mark: &Mark) -> bool {
        !matches!(mark, Mark::Comment { .. })
    }

    pub(crate) fn typing_in(&self, at: usize) -> bool {
        (bare_links(&self.text).into_iter()).any(|link| {
            let linked = (self.marks.iter()).any(|mark| {
                matches!(mark.mark, Mark::Link(_))
                    & ((mark.range.start as usize) < link.end)
                    & (link.start < (mark.range.end as usize))
            });
            (link.start < at) & (at <= link.end) & !linked
        })
    }

    pub(crate) fn link_bare(
        &mut self,
        inserted: std::ops::Range<usize>,
        typing: Option<usize>,
        caret: Option<usize>,
    ) -> bool {
        let marked = |link: &std::ops::Range<usize>| {
            (self.marks.iter()).any(|mark| {
                let is_link = matches!(mark.mark, Mark::Link(_));
                let meets = ((mark.range.start as usize) < link.end)
                    & (link.start < (mark.range.end as usize));
                is_link & meets
            })
        };
        let settled = |link: &std::ops::Range<usize>| {
            let was_in = typing.is_some_and(|at| (link.start < at) & (at <= link.end));
            let caret_away = caret.is_none_or(|caret| (caret < link.start) | (caret > link.end));
            let came_whole = (inserted.start <= link.start) & (link.end <= inserted.end);
            (was_in & caret_away) | came_whole
        };
        let linked: Vec<TextMark> = bare_links(&self.text)
            .into_iter()
            .filter(|link| !marked(link) & settled(link))
            .map(|link| TextMark {
                mark: Mark::Link(self.text[link.clone()].to_owned()),
                range: TextRange::from(link),
            })
            .collect();
        let any = !linked.is_empty();
        self.marks.extend(linked);
        any
    }

    pub(crate) fn tidy(mut self) -> Self {
        self.marks.retain(|mark| Self::is_markdown(&mark.mark));
        self.marks.retain(|mark| mark.range.start < mark.range.end);
        self.marks
            .sort_by_key(|mark| (mark.range.start, mark.range.end, rank(&mark.mark)));
        self.marks.dedup();
        self
    }

    pub(crate) fn slice(&self, range: std::ops::Range<usize>) -> Inline {
        let (from, to) = (range.start as u32, range.end as u32);
        let inside = |start: u32, end: u32| {
            let start = start.max(from);
            let end = end.min(to);
            (start < end).then(|| TextRange {
                start: start - from,
                end: end - from,
            })
        };
        Inline {
            text: self.text[range].to_owned(),
            marks: self
                .marks
                .iter()
                .filter_map(|mark| {
                    inside(mark.range.start, mark.range.end).map(|range| TextMark {
                        range,
                        mark: mark.mark.clone(),
                    })
                })
                .collect(),
            tokens: self
                .tokens
                .iter()
                .filter(|token| (token.range.start >= from) & (token.range.end <= to))
                .map(|token| TextToken {
                    range: TextRange {
                        start: token.range.start - from,
                        end: token.range.end - from,
                    },
                    id: token.id.clone(),
                })
                .collect(),
        }
    }

    pub(crate) fn append(&mut self, other: &Inline) {
        let shift = self.text.len() as u32;
        let moved = |range: TextRange| TextRange {
            start: range.start + shift,
            end: range.end + shift,
        };
        self.text.push_str(&other.text);
        self.marks.extend(other.marks.iter().map(|mark| TextMark {
            range: moved(mark.range),
            mark: mark.mark.clone(),
        }));
        self.tokens
            .extend(other.tokens.iter().map(|token| TextToken {
                range: moved(token.range),
                id: token.id.clone(),
            }));
        let joined = std::mem::take(self).tidy();
        *self = joined;
        self.join_touching();
    }

    fn join_touching(&mut self) {
        let mut joined: Vec<TextMark> = Vec::new();
        for mark in std::mem::take(&mut self.marks) {
            let touching = joined
                .iter_mut()
                .find(|kept| (kept.mark == mark.mark) & (kept.range.end >= mark.range.start));
            match touching {
                Some(kept) => kept.range.end = kept.range.end.max(mark.range.end),
                None => joined.push(mark),
            }
        }
        self.marks = joined;
    }

    pub(crate) fn has(&self, mark: &Mark, range: std::ops::Range<usize>) -> bool {
        let covered = |at: usize| {
            self.marks.iter().any(|kept| {
                let over = (kept.range.start as usize <= at) & (at < kept.range.end as usize);
                over & same_kind(&kept.mark, mark)
            })
        };
        match range.is_empty() {
            true => false,
            false => range.clone().all(covered),
        }
    }

    pub(crate) fn toggle(&mut self, mark: Mark, range: std::ops::Range<usize>) {
        if range.is_empty() {
            return;
        }
        let on = !self.has(&mark, range.clone());
        let cut = TextRange::from(range.clone());
        let mut kept = Vec::new();
        for each in std::mem::take(&mut self.marks) {
            if !same_kind(&each.mark, &mark) {
                kept.push(each);
                continue;
            }
            if each.range.start < cut.start {
                kept.push(TextMark {
                    range: TextRange {
                        start: each.range.start,
                        end: each.range.end.min(cut.start),
                    },
                    mark: each.mark.clone(),
                });
            }
            if each.range.end > cut.end {
                kept.push(TextMark {
                    range: TextRange {
                        start: each.range.start.max(cut.end),
                        end: each.range.end,
                    },
                    mark: each.mark.clone(),
                });
            }
        }
        if on {
            kept.push(TextMark { range: cut, mark });
        }
        self.marks = kept;
        let tidied = std::mem::take(self).tidy();
        *self = tidied;
        self.join_touching();
    }
}

fn same_kind(a: &Mark, b: &Mark) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

fn rank(mark: &Mark) -> u8 {
    match mark {
        Mark::Link(_) => 0,
        Mark::Strong => 1,
        Mark::Emphasis => 2,
        Mark::Strikethrough => 3,
        Mark::Code => 4,
        Mark::Comment { .. } => 5,
    }
}

pub(crate) fn parse(source: &str, names: &Names) -> Inline {
    let mut inline = Inline::default();
    read(source, source, 0, names, &mut inline);
    inline.tidy()
}

fn mark(inline: &mut Inline, start: usize, mark: Mark) {
    let end = inline.text.len();
    if start < end {
        inline.marks.push(TextMark {
            range: TextRange::from(start..end),
            mark,
        });
    }
}

fn read(whole: &str, source: &str, offset: usize, names: &Names, inline: &mut Inline) {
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
            inline.text.push(next);
            at += 1 + next.len_utf8();
            continue;
        }
        if byte == b'`' {
            let run = run_of(rest, b'`');
            if let Some(close) = closing_code(&rest[run..], run) {
                let content = trim_code_padding(&rest[run..run + close]);
                let start = inline.text.len();
                inline.text.push_str(content);
                mark(inline, start, Mark::Code);
                at += run + close + run;
                continue;
            }
            inline.text.push_str(&rest[..run]);
            at += run;
            continue;
        }
        if let Some((len, account)) = mention(rest) {
            let start = inline.text.len();
            inline.text.push('@');
            match names.get(&account) {
                Some(name) => inline.text.push_str(name),
                None => inline.text.push_str(&account.to_string()),
            }
            inline.tokens.push(TextToken {
                range: TextRange::from(start..inline.text.len()),
                id: rest[..len].to_owned(),
            });
            at += len;
            continue;
        }
        if let Some((inner, url, len)) = (byte == b'[').then(|| link(rest)).flatten() {
            let start = inline.text.len();
            read(whole, inner, offset + at + 1, names, inline);
            mark(inline, start, Mark::Link(url.to_owned()));
            at += len;
            continue;
        }
        let emphasised = matches!(byte, b'*' | b'_' | b'~')
            .then(|| emphasis(whole, offset + at))
            .flatten();
        if let Some((marks, inner, opener, len)) = emphasised {
            let start = inline.text.len();
            read(whole, inner, offset + at + opener, names, inline);
            for each in marks {
                mark(inline, start, each);
            }
            at += len;
            continue;
        }
        let next = rest.chars().next().expect("a char at a char boundary");
        inline.text.push(next);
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

fn mention(text: &str) -> Option<(usize, u64)> {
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

type Opened<'a> = (Vec<Mark>, &'a str, usize, usize);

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
        let marks = match (byte, opener) {
            (b'~', _) => vec![Mark::Strikethrough],
            (_, 1) => vec![Mark::Emphasis],
            (_, 2) => vec![Mark::Strong],
            _ => vec![Mark::Strong, Mark::Emphasis],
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
        return Some((marks, &body[..close], opener, opener + close + opener));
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

pub(crate) fn write(inline: &Inline) -> String {
    let text = inline.text.as_str();
    let marks = trimmed(inline);
    let mut cuts = vec![0, text.len()];
    for mark in &marks {
        cuts.extend([mark.range.start as usize, mark.range.end as usize]);
    }
    for token in &inline.tokens {
        cuts.extend([token.range.start as usize, token.range.end as usize]);
    }
    cuts.retain(|cut| text.is_char_boundary(*cut));
    cuts.sort_unstable();
    cuts.dedup();
    let mut out = String::new();
    let mut open: Vec<Mark> = Vec::new();
    for pair in cuts.windows(2) {
        let (start, end) = (pair[0], pair[1]);
        let covering = |mark: &&TextMark| {
            (mark.range.start as usize <= start) & (end <= mark.range.end as usize)
        };
        let mut wanted: Vec<Mark> = marks
            .iter()
            .filter(covering)
            .map(|mark| mark.mark.clone())
            .filter(|mark| *mark != Mark::Code)
            .collect();
        wanted.sort_by_key(rank);
        wanted.dedup_by(|a, b| same_kind(a, b));
        let code = marks
            .iter()
            .filter(covering)
            .any(|mark| mark.mark == Mark::Code);
        let kept = open.iter().zip(&wanted).take_while(|(a, b)| a == b).count();
        while open.len() > kept {
            let closing = open.pop().expect("an open mark");
            out.push_str(&closer_of(&closing));
        }
        for mark in &wanted[kept..] {
            out.push_str(opener_of(mark));
            open.push(mark.clone());
        }
        let inside_a_token = inline.tokens.iter().any(|token| {
            ((token.range.start as usize) < start) & (start < token.range.end as usize)
        });
        if inside_a_token {
            continue;
        }
        let token = inline
            .tokens
            .iter()
            .find(|token| token.range.start as usize == start);
        match (token, code) {
            (Some(token), _) => out.push_str(&token.id),
            (None, true) => code_span(&mut out, &text[start..end]),
            (None, false) => escape(&mut out, text, start..end),
        }
    }
    while let Some(closing) = open.pop() {
        out.push_str(&closer_of(&closing));
    }
    out
}

fn trimmed(inline: &Inline) -> Vec<TextMark> {
    let text = inline.text.as_str();
    inline
        .marks
        .iter()
        .filter(|mark| Inline::is_markdown(&mark.mark))
        .filter_map(|mark| {
            let (mut start, mut end) = (mark.range.start as usize, mark.range.end as usize);
            let keeps_its_edges = matches!(mark.mark, Mark::Code | Mark::Link(_));
            if !keeps_its_edges {
                let words = &text[start..end];
                start += words.len() - words.trim_start().len();
                end -= words.len() - words.trim_end().len();
            }
            (start < end).then(|| TextMark {
                range: TextRange::from(start..end),
                mark: mark.mark.clone(),
            })
        })
        .collect()
}

fn opener_of(mark: &Mark) -> &'static str {
    match mark {
        Mark::Link(_) => "[",
        Mark::Strong => "**",
        Mark::Emphasis => "*",
        Mark::Strikethrough => "~~",
        Mark::Code | Mark::Comment { .. } => "",
    }
}

fn closer_of(mark: &Mark) -> String {
    match mark {
        Mark::Link(url) => format!("]({url})"),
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

fn escape(out: &mut String, text: &str, range: std::ops::Range<usize>) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_link_ends_at_a_space_and_leaves_its_closing_punctuation() {
        let text = "see https://x.y/a, and (duck://p/1). https:// alone";
        let found: Vec<&str> = (bare_links(text).into_iter())
            .map(|link| &text[link])
            .collect();
        assert_eq!(found, ["https://x.y/a", "duck://p/1"]);
    }

    #[test]
    fn a_bare_link_is_marked_once_it_came_whole_or_the_caret_left_it() {
        let mut typing = Inline::plain("see https://x.y/a");
        assert!(!typing.link_bare(16..17, Some(16), Some(17)));
        assert!(typing.marks.is_empty());
        let mut pasted = Inline::plain("see https://x.y/a");
        assert!(pasted.link_bare(4..17, Some(4), Some(17)));
        let link = Mark::Link("https://x.y/a".into());
        assert_eq!(
            pasted.marks,
            [TextMark {
                range: (4..17).into(),
                mark: link.clone()
            }]
        );
        let mut passed = Inline::plain("see https://x.y/a ");
        assert!(passed.link_bare(17..18, Some(17), Some(18)));
        assert!(!passed.link_bare(17..18, Some(17), Some(18)));
        assert_eq!(passed.marks.len(), 1);
        let mut left = Inline::plain("see https://x.y/a");
        assert!(left.link_bare(0..0, Some(17), None));
        let mut elsewhere = Inline::plain("see https://exa and more");
        assert!(!elsewhere.link_bare(0..0, Some(23), Some(0)));
        assert!(!elsewhere.link_bare(0..0, None, None));
    }

    fn names() -> Names {
        Names::from([(18, "eddy".to_owned())])
    }

    fn marked(text: &str, marks: &[(usize, usize, Mark)]) -> Inline {
        Inline {
            text: text.into(),
            marks: marks
                .iter()
                .map(|(start, end, mark)| TextMark {
                    range: TextRange::from(*start..*end),
                    mark: mark.clone(),
                })
                .collect(),
            tokens: Vec::new(),
        }
        .tidy()
    }

    #[test]
    fn markdown_marks_are_read_as_marks_over_the_words_they_wrap() {
        let read = parse(
            "a **bold** and *it* `co*de` ~~gone~~ [link](duck://x/y)",
            &names(),
        );
        assert_eq!(read.text, "a bold and it co*de gone link");
        assert_eq!(
            read,
            marked(
                "a bold and it co*de gone link",
                &[
                    (2, 6, Mark::Strong),
                    (11, 13, Mark::Emphasis),
                    (14, 19, Mark::Code),
                    (20, 24, Mark::Strikethrough),
                    (25, 29, Mark::Link("duck://x/y".into())),
                ]
            )
        );
    }

    #[test]
    fn nested_and_adjacent_emphasis_read_as_commonmark_does() {
        let read = parse("*a **b** c*", &names());
        assert_eq!(
            read,
            marked("a b c", &[(0, 5, Mark::Emphasis), (2, 3, Mark::Strong)])
        );
        let read = parse("**a*b***", &names());
        assert_eq!(
            read,
            marked("ab", &[(0, 2, Mark::Strong), (1, 2, Mark::Emphasis)])
        );
        let read = parse("***a* b**", &names());
        assert_eq!(
            read,
            marked("a b", &[(0, 3, Mark::Strong), (0, 1, Mark::Emphasis)])
        );
        assert_eq!(parse("snake_case_name", &names()).text, "snake_case_name");
        assert_eq!(parse("2 * 3 * 4", &names()).text, "2 * 3 * 4");
    }

    #[test]
    fn a_mention_is_one_token_named_for_its_account() {
        let read = parse("hi <@18> and <@7>", &names());
        assert_eq!(read.text, "hi @eddy and @7");
        assert_eq!(
            read.tokens,
            vec![
                TextToken {
                    range: TextRange::from(3..8),
                    id: "<@18>".into()
                },
                TextToken {
                    range: TextRange::from(13..15),
                    id: "<@7>".into()
                },
            ]
        );
        assert_eq!(write(&read), "hi <@18> and <@7>");
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let cases = [
            marked("ab", &[(0, 2, Mark::Strong), (1, 2, Mark::Emphasis)]),
            marked("a b", &[(0, 3, Mark::Strong), (0, 1, Mark::Emphasis)]),
            marked("xy", &[(0, 1, Mark::Strong), (1, 2, Mark::Emphasis)]),
            marked("xy", &[(0, 1, Mark::Emphasis), (1, 2, Mark::Strong)]),
            marked("a `tick` b", &[(2, 8, Mark::Code)]),
            marked(
                "see this page",
                &[(4, 13, Mark::Link("duck://p".into())), (4, 8, Mark::Strong)],
            ),
            marked("2*3 [x] _y_ a~~b \\ <@1>", &[]),
            marked("snake_case", &[(0, 10, Mark::Emphasis)]),
            marked("bold ", &[(0, 5, Mark::Strong)]),
            marked(
                "all of it",
                &[(0, 9, Mark::Strikethrough), (4, 6, Mark::Code)],
            ),
        ];
        for case in cases {
            let written = write(&case);
            let read = parse(&written, &names());
            let expected = Inline {
                marks: trimmed(&case),
                ..case.clone()
            }
            .tidy();
            assert_eq!(read, expected, "{written:?}");
        }
    }

    #[test]
    fn toggling_a_mark_adds_it_or_cuts_it_out_where_it_was() {
        let mut words = Inline::plain("one two three");
        words.toggle(Mark::Strong, 4..7);
        assert_eq!(words, marked("one two three", &[(4, 7, Mark::Strong)]));
        words.toggle(Mark::Strong, 0..13);
        assert_eq!(words, marked("one two three", &[(0, 13, Mark::Strong)]));
        words.toggle(Mark::Strong, 4..7);
        assert_eq!(
            words,
            marked(
                "one two three",
                &[(0, 4, Mark::Strong), (7, 13, Mark::Strong)]
            )
        );
    }

    #[test]
    fn a_slice_and_an_append_keep_the_marks_on_their_words() {
        let words = marked("one two", &[(2, 5, Mark::Strong)]);
        let (head, tail) = (words.slice(0..4), words.slice(4..7));
        assert_eq!(head, marked("one ", &[(2, 4, Mark::Strong)]));
        assert_eq!(tail, marked("two", &[(0, 1, Mark::Strong)]));
        let mut joined = head;
        joined.append(&tail);
        assert_eq!(joined, words);
    }
}
