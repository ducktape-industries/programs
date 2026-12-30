//! The little of XML that an Excel file is written in: elements by their names with no prefix, their
//! attributes and the words between.

pub(crate) enum Part<'a> {
    Opens(Element<'a>),
    /// An element ended, by its name. One written as `<c/>` ends right after it opened.
    Ends(&'a str),
    Words(&'a str),
}

#[derive(Clone, Copy)]
pub(crate) struct Element<'a> {
    pub(crate) name: &'a str,
    attributes: &'a str,
}

fn bare(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, name)| name)
}

impl<'a> Element<'a> {
    /// An attribute, whatever stands before its name and a colon.
    pub(crate) fn said(&self, wanted: &str) -> Option<String> {
        let mut rest = self.attributes;
        while let Some((name, after)) = rest.split_once('=') {
            let after = after.trim_start();
            let quote = after.chars().next()?;
            let (value, further) = after.get(1..)?.split_once(quote)?;
            if bare(name.trim()) == wanted {
                return Some(words(value));
            }
            rest = further;
        }
        None
    }

    pub(crate) fn number<T: std::str::FromStr>(&self, wanted: &str) -> Option<T> {
        self.said(wanted)?.trim().parse().ok()
    }

    pub(crate) fn is_on(&self, wanted: &str) -> bool {
        let said = self.said(wanted);
        matches!(said.as_deref(), Some("1" | "true" | "on"))
    }
}

/// The parts of a file, one after the other.
pub(crate) struct Parts<'a> {
    rest: &'a str,
    ends: Option<&'a str>,
}

pub(crate) fn parts(text: &str) -> Parts<'_> {
    Parts {
        rest: text,
        ends: None,
    }
}

const WORDS_AS_THEY_ARE: &str = "<![CDATA[";

impl<'a> Iterator for Parts<'a> {
    type Item = Part<'a>;

    fn next(&mut self) -> Option<Part<'a>> {
        if let Some(name) = self.ends.take() {
            return Some(Part::Ends(name));
        }
        loop {
            if !self.rest.starts_with('<') {
                let end = self.rest.find('<')?;
                let (words, rest) = self.rest.split_at(end);
                self.rest = rest;
                return Some(Part::Words(words));
            }
            let is_left_out = |start: &str, end: &str| {
                let rest = self.rest.strip_prefix(start)?;
                Some(rest.split_once(end)?.1)
            };
            if let Some(rest) = is_left_out("<!--", "-->").or_else(|| is_left_out("<?", "?>")) {
                self.rest = rest;
                continue;
            }
            if let Some(rest) = self.rest.strip_prefix(WORDS_AS_THEY_ARE) {
                let (words, rest) = rest.split_once("]]>")?;
                self.rest = rest;
                return Some(Part::Words(words));
            }
            if let Some(rest) = is_left_out("<!", ">") {
                self.rest = rest;
                continue;
            }
            let (tag, rest) = tag(self.rest.get(1..)?)?;
            self.rest = rest;
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Part::Ends(bare(name.trim())));
            }
            let (tag, is_whole) = match tag.strip_suffix('/') {
                Some(tag) => (tag, true),
                None => (tag, false),
            };
            let named = tag.split_once(|letter: char| letter.is_ascii_whitespace());
            let (name, attributes) = named.unwrap_or((tag, ""));
            let name = bare(name);
            self.ends = is_whole.then_some(name);
            return Some(Part::Opens(Element { name, attributes }));
        }
    }
}

/// A tag up to the `>` that ends it, which one in an attribute's quotes does not.
fn tag(text: &str) -> Option<(&str, &str)> {
    let mut within = None;
    for (at, byte) in text.bytes().enumerate() {
        match (within, byte) {
            (None, b'>') => return Some((&text[..at], &text[at + 1..])),
            (None, b'"' | b'\'') => within = Some(byte),
            (Some(quote), byte) if byte == quote => within = None,
            _ => {}
        }
    }
    None
}

/// Words with what stands for `&`, `<` and any letter by its number as those letters, and with
/// `_x000D_`, by which Excel writes a letter XML has no place for, as that letter.
pub(crate) fn words(written: &str) -> String {
    let mut out = String::with_capacity(written.len());
    let mut rest = written;
    while let Some(at) = rest.find(['&', '_']) {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let read = match rest.starts_with('&') {
            true => entity(rest),
            false => escaped(rest),
        };
        match read {
            Some((letter, len)) => {
                out.push(letter);
                rest = &rest[len..];
            }
            None => {
                out.push_str(&rest[..1]);
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("\r\n", "\n").replace('\r', "\n")
}

fn entity(text: &str) -> Option<(char, usize)> {
    let end = text.find(';')?;
    let named = &text[1..end];
    let letter = match named {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        _ => {
            let number = named.strip_prefix('#')?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?)?
        }
    };
    Some((letter, end + 1))
}

fn escaped(text: &str) -> Option<(char, usize)> {
    let hex = text.strip_prefix("_x")?.get(..4)?;
    let is_ended = text.as_bytes().get(6) == Some(&b'_');
    let number = u32::from_str_radix(hex, 16).ok().filter(|_| is_ended)?;
    Some((char::from_u32(number)?, 7))
}

/// Words as they stand between two tags or in an attribute's quotes.
pub(crate) fn kept(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for letter in words.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\t' | '\n' => out.push(letter),
            letter if letter < ' ' => {}
            letter => out.push(letter),
        }
    }
    out
}
