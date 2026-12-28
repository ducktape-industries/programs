//! A mail written as a web page, read as text: a line for each of its blocks, and after the words of
//! a link the address it leads to. The text is never longer than the page.
use mail_parser::decoders::html::html_to_text;

const HIDDEN: [&str; 4] = ["title", "style", "script", "template"];
const BLOCKS: &str = "div tr table li ul ol dl dd dt blockquote pre section article header footer \
                      form center hr";
const APART: &str = "p h1 h2 h3 h4 h5 h6";
const CELLS: &str = "td th";

pub(crate) fn begins(text: &str, with: &str) -> bool {
    let begins = text.get(..with.len());
    begins.is_some_and(|begins| begins.eq_ignore_ascii_case(with))
}

struct Link {
    to: String,
    /// Where its words begin.
    from: usize,
}

struct Page {
    text: String,
    link: Option<Link>,
}

impl Page {
    fn gap(&mut self) {
        let stands_apart = self.text.is_empty() | self.text.ends_with([' ', '\n']);
        if !stands_apart {
            self.text.push(' ');
        }
    }

    /// Ends the line, with `empty` lines after it at the least.
    fn line(&mut self, empty: usize) {
        self.text.truncate(self.text.trim_end_matches(' ').len());
        if self.text.is_empty() {
            return;
        }
        while !self.text.ends_with(&"\n\n"[..=empty]) {
            self.text.push('\n');
        }
    }

    fn say(&mut self, words: &str) {
        if words.starts_with(char::is_whitespace) {
            self.gap();
        }
        for (at, word) in words.split_whitespace().enumerate() {
            if at > 0 {
                self.gap();
            }
            match word.contains('&') {
                true => self.text.push_str(&html_to_text(word)),
                false => self.text.push_str(word),
            }
        }
        if words.ends_with(char::is_whitespace) {
            self.gap();
        }
    }

    fn link_ends(&mut self) {
        let Some(Link { to, from }) = self.link.take() else {
            return;
        };
        let said = self.text.get(from..).unwrap_or_default();
        if said.contains(to.trim_end_matches('/')) {
            return;
        }
        self.gap();
        self.text.extend(["<", &to, ">"]);
    }

    fn tag(&mut self, name: &str, tag: &str) {
        let (closes, bare) = match name.strip_prefix('/') {
            Some(bare) => (true, bare),
            None => (false, name),
        };
        let is_one_of = |names: &str| {
            let mut names = names.split(' ');
            names.any(|one| bare.eq_ignore_ascii_case(one))
        };
        if is_one_of("a") {
            self.link_ends();
            let from = self.text.len();
            let to = address(tag).filter(|_| !closes);
            self.link = to.map(|to| Link { to, from });
        } else if is_one_of("br") {
            let has_room = !self.text.is_empty() & !self.text.ends_with("\n\n");
            if has_room {
                self.text.push('\n');
            }
        } else if is_one_of(BLOCKS) {
            self.line(0);
        } else if is_one_of(APART) {
            self.line(1);
        } else if is_one_of(CELLS) {
            self.gap();
        }
    }
}

/// The web address a link's tag leads to, where it leads to one.
fn address(tag: &str) -> Option<String> {
    let mut places = tag.char_indices().map(|(at, _)| at);
    let at = places.find(|at| {
        begins(&tag[*at..], "href") & tag[..*at].ends_with([' ', '\t', '\r', '\n', '"', '\''])
    })?;
    let value = tag[at + "href".len()..].trim_start().strip_prefix('=')?;
    let value = value.trim_start();
    let written = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split(char::is_whitespace).next()?,
    };
    let to = html_to_text(written.trim());
    let is_web = begins(&to, "http://") | begins(&to, "https://");
    let is_whole = !to.contains(|c: char| c.is_whitespace() | matches!(c, '<' | '>' | '"'));
    (is_web & is_whole).then_some(to)
}

/// Whether what follows a `<` is a tag, as a page's reader tells one from a sign in its words.
fn is_tag(piece: &str) -> bool {
    piece.starts_with(|c: char| c.is_ascii_alphabetic() | matches!(c, '/' | '!' | '?'))
}

pub(crate) fn text(html: &str) -> String {
    let mut page = Page {
        text: String::with_capacity(html.len()),
        link: None,
    };
    let mut pieces = html.split('<');
    page.say(pieces.next().unwrap_or_default());
    let mut hidden_to: Option<&str> = None;
    for piece in pieces {
        let is_comment = hidden_to == Some("-->");
        let begins_comment = hidden_to.is_none() & piece.starts_with("!--");
        if is_comment | begins_comment {
            let shown = piece.split_once("-->").map(|(_, shown)| shown);
            hidden_to = shown.is_none().then_some("-->");
            page.say(shown.unwrap_or_default());
            continue;
        }
        if !is_tag(piece) {
            if hidden_to.is_none() {
                page.text.push('<');
                page.say(piece);
            }
            continue;
        }
        let (tag, words) = piece.split_once('>').unwrap_or((piece, ""));
        let name = tag.split(char::is_whitespace).next().unwrap_or_default();
        if let Some(ends) = hidden_to {
            let is_over = name
                .strip_prefix('/')
                .is_some_and(|name| name.eq_ignore_ascii_case(ends));
            if is_over {
                hidden_to = None;
                page.say(words);
            }
            continue;
        }
        hidden_to = (HIDDEN.into_iter()).find(|hidden| name.eq_ignore_ascii_case(hidden));
        if hidden_to.is_none() {
            page.tag(name.trim_end_matches('/'), tag);
            page.say(words);
        }
    }
    page.text.shrink_to_fit();
    page.text
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
