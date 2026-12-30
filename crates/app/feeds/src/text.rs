//! What an entry says as a person reads it: the marks of HTML left out, and what they stand for put back.
//! A text is gone over once, front to back, whatever a stranger wrote in it.
use quick_xml::escape::resolve_html5_entity;

/// The marks that begin a line of their own.
const LINES: [&str; 32] = [
    "address",
    "article",
    "aside",
    "blockquote",
    "center",
    "dd",
    "details",
    "div",
    "dl",
    "dt",
    "figcaption",
    "figure",
    "footer",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "header",
    "hr",
    "main",
    "nav",
    "ol",
    "p",
    "pre",
    "section",
    "summary",
    "table",
    "tr",
    "ul",
    "br",
];

/// The other marks of HTML. A text also holds such as `Vec<String>`, which is none and stays.
const MARKS: [&str; 42] = [
    "a", "abbr", "audio", "b", "body", "button", "cite", "code", "del", "em", "font", "head",
    "html", "i", "iframe", "img", "input", "ins", "kbd", "label", "link", "mark", "meta", "path",
    "picture", "q", "s", "samp", "small", "source", "span", "strike", "strong", "sub", "sup",
    "svg", "tbody", "thead", "time", "tt", "u", "video",
];

/// The marks whose words nobody reads.
const UNREAD: [&str; 3] = ["script", "style", "title"];

const LONGEST_MARK: usize = 40;
const LONGEST_ENTITY: usize = 33;

#[derive(Default)]
struct Page {
    said: String,
    /// How many `pre` stand open, within which spaces and lines are as they are written.
    as_written: usize,
}

impl Page {
    fn is_at_a_beginning(&self) -> bool {
        let said = &self.said;
        said.is_empty() || said == "- " || said.ends_with('\n') || said.ends_with("\n- ")
    }

    fn say(&mut self, words: &str) {
        if self.as_written > 0 {
            self.said.push_str(words);
            return;
        }
        for letter in words.chars() {
            match letter.is_whitespace() {
                true if self.is_at_a_beginning() || self.said.ends_with(' ') => {}
                true => self.said.push(' '),
                false => self.said.push(letter),
            }
        }
    }

    fn end_line(&mut self) {
        self.said.truncate(self.said.trim_end_matches(' ').len());
        self.said.push('\n');
    }

    fn begin_line(&mut self) {
        if !self.is_at_a_beginning() {
            self.end_line();
        }
    }

    fn pass(&mut self, name: &str, closes: bool) {
        match (name, closes) {
            ("pre", false) => self.as_written += 1,
            ("pre", true) => self.as_written = self.as_written.saturating_sub(1),
            _ => {}
        }
        match (name, closes) {
            ("br", false) => self.end_line(),
            ("br", true) => {}
            ("li", false) => {
                self.begin_line();
                if !self.said.ends_with("- ") {
                    self.said.push_str("- ");
                }
            }
            ("li", true) => self.begin_line(),
            ("td" | "th", _) => self.say(" "),
            (name, _) if LINES.contains(&name) => self.begin_line(),
            _ => {}
        }
    }
}

fn is_a_mark(name: &str) -> bool {
    let is_somebodys_own = name.contains('-');
    let is_a_cell_or_point = ["li", "td", "th"].contains(&name);
    is_somebodys_own || is_a_cell_or_point || LINES.contains(&name) || MARKS.contains(&name)
}

/// The mark a text begins with, whether it closes one, and what follows it.
fn mark(text: &str) -> Option<(String, bool, &str)> {
    let inside = text.strip_prefix('<')?;
    let closes = inside.starts_with('/');
    let inside = inside.strip_prefix('/').unwrap_or(inside);
    let is_of_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'-';
    let letters = inside.bytes().take(LONGEST_MARK + 1);
    let long = letters.take_while(|byte| is_of_a_name(byte)).count();
    if !inside.starts_with(|letter: char| letter.is_ascii_alphabetic()) || long > LONGEST_MARK {
        return None;
    }
    let (name, rest) = inside.split_at(long);
    let end = rest.find(['<', '>'])?;
    let after = rest[end..].strip_prefix('>')?;
    Some((name.to_ascii_lowercase(), closes, after))
}

/// What follows the first `ends` in a text, and nothing where it never comes.
fn past<'t>(text: &'t str, ends: &str) -> &'t str {
    text.find(ends).map_or("", |at| &text[at + ends.len()..])
}

/// What an entity a text begins with stands for, and what follows it.
fn entity(text: &str) -> Option<(String, &str)> {
    let text = text.strip_prefix('&')?;
    let mut near = text.bytes().take(LONGEST_ENTITY);
    let end = near.position(|byte| byte == b';')?;
    let (name, after) = (&text[..end], &text[end + 1..]);
    let letters = match name.strip_prefix('#') {
        None => resolve_html5_entity(name)?.to_owned(),
        Some(number) => {
            let number = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => number.parse().ok()?,
            };
            char::from_u32(number)?.to_string()
        }
    };
    Some((letters, after))
}

pub(crate) fn of_html(html: &str) -> String {
    let mut page = Page::default();
    let mut left = html;
    while let Some(at) = left.find(['<', '&']) {
        page.say(&left[..at]);
        left = &left[at..];
        if let Some(comment) = left.strip_prefix("<!--") {
            left = past(comment, "-->");
            continue;
        }
        match mark(left) {
            Some((name, false, after)) if UNREAD.contains(&name.as_str()) => {
                left = past(after, &format!("</{name}>"));
                continue;
            }
            Some((name, closes, after)) if is_a_mark(&name) => {
                page.pass(&name, closes);
                left = after;
                continue;
            }
            _ => {}
        }
        let (letters, after) = entity(left).unwrap_or_else(|| (left[..1].to_owned(), &left[1..]));
        page.say(&letters);
        left = after;
    }
    page.say(left);
    without_empty_lines(&page.said)
}

/// No more than one empty line in a row, and none at either end.
fn without_empty_lines(text: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for line in text.trim().lines() {
        let line = line.trim_end();
        let is_one_more = line.is_empty() && kept.last().is_some_and(|last| last.is_empty());
        if !is_one_more {
            kept.push(line);
        }
    }
    kept.join("\n")
}

/// A text as one line.
pub(crate) fn line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<&str>>().join(" ")
}

/// A text of so many letters at the most, `…` where it goes on.
pub(crate) fn cut(text: &str, letters: usize) -> String {
    match text.char_indices().nth(letters) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}
