//! A page read as text: a line for each of its blocks, and after the words of a link the address it
//! leads to. The text is never longer than the page.
use super::{BLOCKS, Reads, address, goes_through, is_one_of, signs};

const APART: &str = "p h1 h2 h3 h4 h5 h6";
const CELLS: &str = "td th";

struct Link {
    to: String,
    /// Where its words begin.
    from: usize,
}

#[derive(Default)]
struct Text {
    text: String,
    link: Option<Link>,
}

impl Text {
    fn gap(&mut self) {
        let stands_apart = self.text.is_empty() | self.text.ends_with([' ', '\n']);
        if !stands_apart {
            self.text.push(' ');
        }
    }

    fn drops_the_last_line_if_blank(&mut self) -> bool {
        let at = self.text.rfind('\n').map_or(0, |at| at + 1);
        let line = &self.text[at..];
        let is_blank = !line.is_empty() && signs::is_blank(line);
        if is_blank {
            self.text.truncate(at);
            if let Some(link) = &mut self.link {
                link.from = link.from.min(at);
            }
        }
        is_blank
    }

    /// Ends the line, with `empty` lines after it at the least.
    fn line(&mut self, empty: usize) {
        self.text.truncate(self.text.trim_end_matches(' ').len());
        let empty = empty.max(usize::from(self.drops_the_last_line_if_blank()));
        if self.text.is_empty() {
            return;
        }
        while !self.text.ends_with(&"\n\n"[..=empty]) {
            self.text.push('\n');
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

    fn breaks(&mut self, name: &str) {
        if is_one_of(BLOCKS, name) {
            self.line(0);
        } else if is_one_of(APART, name) {
            self.line(1);
        } else if is_one_of(CELLS, name) {
            self.gap();
        }
    }
}

impl Reads for Text {
    fn words(&mut self, words: &str) {
        if words.starts_with(char::is_whitespace) {
            self.gap();
        }
        for (at, word) in words.split_whitespace().enumerate() {
            if at > 0 {
                self.gap();
            }
            self.text.push_str(&signs::read(word));
        }
        if words.ends_with(char::is_whitespace) {
            self.gap();
        }
    }

    fn opens(&mut self, name: &str, tag: &str) {
        match name {
            "a" => {
                self.link_ends();
                let from = self.text.len();
                self.link = address(tag).map(|to| Link { to, from });
            }
            "br" => {
                self.drops_the_last_line_if_blank();
                let has_room = !self.text.is_empty() & !self.text.ends_with("\n\n");
                if has_room {
                    self.text.push('\n');
                }
            }
            _ => self.breaks(name),
        }
    }

    fn closes(&mut self, name: &str) {
        match name {
            "a" => self.link_ends(),
            _ => self.breaks(name),
        }
    }
}

pub(crate) fn text(html: &str) -> String {
    let mut text = Text {
        text: String::with_capacity(html.len()),
        ..Text::default()
    };
    goes_through(html, &mut text);
    text.drops_the_last_line_if_blank();
    text.text.shrink_to_fit();
    text.text
}
