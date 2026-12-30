//! A mail written as a web page, gone through once from its first tag to its last: read as text alone
//! (`text`) or as a document with the pictures it carries (`said`), drawn so that every link says where
//! it leads (`places`), and written from a document (`written`).
mod names;
mod places;
mod said;
pub(crate) mod signs;
mod text;
mod written;

pub(crate) use said::named;
pub use said::{Page, Piece, read};
pub(crate) use text::text;
pub(crate) use written::lines;
pub use written::{plain, written};

/// What a page never shows, up to the tag that ends it.
const UNSHOWN: &str = "title style script template";
/// What a page may leave undrawn whole.
const HOLDS: &str = "div span table tr td";
const BLOCKS: &str = "div tr table li ul ol dl dd dt blockquote pre section article header footer \
                      form center hr";
/// What a page's address names something its mail carries by.
pub(crate) const CID: &str = "cid:";
const BULLET: &str = "•";
/// A task's box, not ticked and ticked, as a letter writes it.
const BOXES: [(char, bool); 2] = [('\u{2610}', false), ('\u{2611}', true)];
/// The most bytes of an address a link leads to.
const ADDRESS: usize = 4096;

pub(crate) fn begins(text: &str, with: &str) -> bool {
    let begins = text.get(..with.len());
    begins.is_some_and(|begins| begins.eq_ignore_ascii_case(with))
}

/// What a page is read into: its words as they are written between two tags, and its tags by their
/// names in small letters.
trait Reads {
    fn words(&mut self, words: &str);
    fn opens(&mut self, name: &str, tag: &str);
    fn closes(&mut self, name: &str);
}

/// What hides the words after it, and how many of its kind are open.
struct Hides {
    name: String,
    open: usize,
    /// What stands in it is no page: only its own end counts.
    is_raw: bool,
}

impl Hides {
    fn by(name: &str, tag: &str) -> Option<Hides> {
        let is_raw = is_one_of(UNSHOWN, name);
        let is_undrawn = is_one_of(HOLDS, name) && is_undrawn(tag);
        (is_raw | is_undrawn).then(|| Hides {
            name: name.to_owned(),
            open: 1,
            is_raw,
        })
    }

    /// What hides the words after a tag that stands in it.
    fn after(mut self, name: &str, closes: bool) -> Option<Hides> {
        let is_its_own = name == self.name;
        match (is_its_own, closes) {
            (true, true) => self.open -= 1,
            (true, false) if !self.is_raw => self.open += 1,
            _ => {}
        }
        (self.open > 0).then_some(self)
    }
}

fn is_one_of(names: &str, name: &str) -> bool {
    names.split(' ').any(|one| one == name)
}

fn is_undrawn(tag: &str) -> bool {
    let style = attribute(tag, "style").unwrap_or_default();
    let mut said = style.split(';').filter_map(|one| one.split_once(':'));
    said.any(|(what, how)| {
        what.trim().eq_ignore_ascii_case("display") & begins(how.trim_start(), "none")
    })
}

/// Whether what follows a `<` is a tag, as a page's reader tells one from a sign in its words.
fn is_tag(piece: &str) -> bool {
    piece.starts_with(|c: char| c.is_ascii_alphabetic() | matches!(c, '/' | '!' | '?'))
}

/// What a tag says under a name, its entities read.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let places = tag.char_indices().map(|(at, _)| at);
    let mut values = places.filter_map(|at| {
        let stands_alone = tag[..at].ends_with([' ', '\t', '\r', '\n', '"', '\'']);
        let is_named = stands_alone & begins(&tag[at..], name);
        let after = is_named.then(|| tag[at + name.len()..].trim_start())?;
        after.strip_prefix('=').map(str::trim_start)
    });
    let value = values.next()?;
    let written = match value.chars().next()? {
        quote @ ('"' | '\'') => value[1..].split(quote).next()?,
        _ => value.split(char::is_whitespace).next()?,
    };
    let words: Vec<_> = written.split_whitespace().map(signs::read).collect();
    Some(words.join(" "))
}

/// The web address a link's tag leads to, where it leads to one.
fn address(tag: &str) -> Option<String> {
    let to = attribute(tag, "href")?;
    let is_web = begins(&to, "http://") | begins(&to, "https://");
    let is_whole = !to.contains(|c: char| c.is_whitespace() | matches!(c, '<' | '>' | '"'));
    (is_web & is_whole & (to.len() <= ADDRESS)).then_some(to)
}

fn goes_through(html: &str, into: &mut impl Reads) {
    let mut pieces = html.split('<');
    into.words(pieces.next().unwrap_or_default());
    let mut in_comment = false;
    let mut hides: Option<Hides> = None;
    for piece in pieces {
        let is_raw = hides.as_ref().is_some_and(|hides| hides.is_raw);
        in_comment |= !is_raw & piece.starts_with("!--");
        let words = if in_comment {
            let after = piece.split_once("-->").map(|(_, after)| after);
            in_comment = after.is_none();
            after.unwrap_or_default()
        } else if is_tag(piece) {
            let (tag, words) = piece.split_once('>').unwrap_or((piece, ""));
            let bare = tag.strip_prefix('/');
            let mut named = bare
                .unwrap_or(tag)
                .split(|c: char| c.is_whitespace() | (c == '/'));
            let name = named.next().unwrap_or_default().to_ascii_lowercase();
            hides = match (hides, bare.is_some()) {
                (Some(hides), closes) => hides.after(&name, closes),
                (None, true) => {
                    into.closes(&name);
                    None
                }
                (None, false) => {
                    let hides = Hides::by(&name, tag);
                    if hides.is_none() {
                        into.opens(&name, tag);
                    }
                    hides
                }
            };
            words
        } else {
            if hides.is_none() {
                into.words("&lt;");
            }
            piece
        };
        if hides.is_none() {
            into.words(words);
        }
    }
}

#[cfg(test)]
#[path = "tests/page.rs"]
mod tests;
