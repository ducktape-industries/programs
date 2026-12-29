//! Where each link of a mail leads, said beside its words as it is drawn: a mail is a stranger's, so
//! what is pressed says what opens, and words that name one place never open another.
use std::collections::BTreeSet;
use std::ops::Range;

use prose::{Block, Marks, Text};

use super::{ADDRESS, Page, Piece, begins};
use crate::reading::{HTTPS, addresses, quoted_after, stays_in_place};

const HTTP: &str = "http://";
/// The most letters a host has.
const HOST: usize = 253;

/// The host of a web address, or none for one that hides it behind a name or a sign.
pub(super) fn host(address: &str) -> Option<&str> {
    let after = [HTTPS, HTTP]
        .iter()
        .find(|scheme| begins(address, scheme))?;
    let host = address[after.len()..].split(['/', '?', '#']).next()?;
    let is_shown = |c: char| stays_in_place(c) & !matches!(c, '@' | '\\');
    let is_plain = !host.is_empty() & host.chars().all(is_shown);
    is_plain.then_some(host)
}

fn bare(host: &str) -> String {
    let host = host.split(':').next().unwrap_or_default().to_lowercase();
    host.strip_prefix("www.")
        .map_or(host.clone(), str::to_owned)
}

/// The place a word reads as, if it reads as one: `example.com` in `(example.com/a).`.
fn place(word: &str) -> Option<String> {
    let word = word.trim_matches(|c: char| !c.is_alphanumeric());
    let scheme = word.find("://").map_or(0, |at| at + "://".len());
    let host = word[scheme..].split(['/', '?', '#']).next()?;
    let host = bare(host.rsplit('@').next()?);
    let mut labels = host.split('.');
    let is_label = |label: &str| {
        let mut chars = label.chars();
        !label.is_empty() && chars.all(|c| c.is_alphanumeric() | matches!(c, '-' | '_'))
    };
    let last = host.rsplit('.').next().unwrap_or_default();
    let ends_as_one = (last.chars().count() > 1) & last.chars().all(char::is_alphabetic);
    let is_a_place = host.contains('.') & ends_as_one & labels.all(is_label);
    is_a_place.then_some(host)
}

/// What stands right against the words at this place, up to a space on each side.
fn beside<'a>(written: &'a str, at: &Range<usize>) -> [&'a str; 2] {
    let (before, words, after) = (
        &written[..at.start],
        &written[at.clone()],
        &written[at.end..],
    );
    let length = |chars: &mut dyn Iterator<Item = char>| -> usize {
        let chars = chars.take(HOST).take_while(|c| !c.is_whitespace());
        chars.map(char::len_utf8).sum()
    };
    let from = match words.starts_with(char::is_whitespace) {
        true => 0,
        false => length(&mut before.chars().rev()),
    };
    let to = match words.ends_with(char::is_whitespace) {
        true => 0,
        false => length(&mut after.chars()),
    };
    [&before[before.len() - from..], &after[..to]]
}

/// Adds a link's words to a text with where it leads: they are pressed unless they name another place,
/// read with what stands `beside` them, and then its host is.
fn put(text: &mut Text, words: &[(&str, Marks)], to: &str, beside: [&str; 2]) {
    let host = host(to);
    let opens = host.is_some() & begins(to, HTTPS);
    let whole: String = words.iter().map(|(words, _)| *words).collect();
    let [before, after] = beside;
    let read = format!("{before}{whole}{after}");
    let named: Vec<String> = read.split_whitespace().filter_map(place).collect();
    let leads = host.map(bare);
    let names_another = named.iter().any(|named| Some(named) != leads.as_ref());
    let goes_on = after.contains(char::is_alphanumeric);
    let is_itself = (whole == to) & !goes_on & !before.contains(char::is_alphanumeric);
    let to = opens.then(|| format!("{HTTPS}{}", &to[HTTPS.len()..]));
    let pressed = to.clone().filter(|_| !names_another);
    for (words, marks) in words {
        let link = pressed.clone();
        text.push(
            words,
            Marks {
                link,
                ..marks.clone()
            },
        );
    }
    let says_it = is_itself | (!named.is_empty() & !names_another);
    let Some(host) = host.filter(|_| !says_it) else {
        return;
    };
    let is_apart = text.text.is_empty() | text.text.ends_with(char::is_whitespace);
    if !is_apart {
        text.push(" ", Marks::default());
    }
    let marks = Marks {
        quiet: !names_another,
        link: to.filter(|_| names_another),
        ..Marks::default()
    };
    text.push(host, marks);
    if goes_on {
        text.push(" ", Marks::default());
    }
}

/// Where a bare address leads, or none for one that hides its place.
fn leads(address: &str) -> Option<String> {
    host(address)?;
    Some(format!("{HTTPS}{}", &address[HTTPS.len()..]))
}

/// Adds the words from here on, which have no link of their own. An address is pressed whole, however
/// its words are marked, and code is not.
fn put_plain(
    text: &mut Text,
    words: &[(&str, Marks)],
    (written, mut at): (&str, usize),
    addresses: &[Range<usize>],
) {
    let mut addresses = addresses.iter().peekable();
    for (words, marks) in words {
        let mut rest = *words;
        while !rest.is_empty() {
            while addresses.next_if(|address| address.end <= at).is_some() {}
            let (to, link) = match addresses.peek() {
                Some(address) if address.start <= at => {
                    (address.end, leads(&written[(*address).clone()]))
                }
                Some(address) => (address.start, None),
                None => (at + rest.len(), None),
            };
            let (now, after) = rest.split_at(rest.len().min(to - at));
            let link = link.filter(|_| !marks.code);
            text.push(
                now,
                Marks {
                    link,
                    ..marks.clone()
                },
            );
            at += now.len();
            rest = after;
        }
    }
}

/// The addresses that stand whole within this place, among all in their order.
fn within<'a>(addresses: &'a [Range<usize>], at: &Range<usize>) -> &'a [Range<usize>] {
    let from = addresses.partition_point(|address| address.start < at.start);
    let to = addresses.partition_point(|address| address.end <= at.end);
    &addresses[from..to.max(from)]
}

/// A text with its places, each found in its words as they are read: how they are marked parts none.
fn words(text: &Text) -> Text {
    let written = text.text.as_str();
    let mut addresses = addresses(written);
    addresses.retain(|address| address.len() <= ADDRESS);
    let mut drawn = Text::default();
    let mut from = 0;
    let pieces = text.pieces();
    for of_one_link in pieces.chunk_by(|(_, one), (_, next)| one.link == next.link) {
        let len: usize = of_one_link.iter().map(|(words, _)| words.len()).sum();
        let at = from..from + len;
        from = at.end;
        match of_one_link {
            [(_, Marks { link: Some(to), .. }), ..] => {
                put(&mut drawn, of_one_link, to, beside(written, &at));
            }
            plain => {
                let addresses = within(&addresses, &at);
                put_plain(&mut drawn, plain, (written, at.start), addresses);
            }
        }
    }
    drawn
}

fn block(said: &Block) -> Block {
    match said {
        Block::Heading(level, text) => Block::Heading(*level, words(text)),
        Block::Paragraph(text) => Block::Paragraph(words(text)),
        Block::Item(marker, body) => Block::Item(marker.clone(), body.iter().map(block).collect()),
        Block::Quote(body) => Block::Quote(body.iter().map(block).collect()),
        Block::Table(rows) => {
            let row = |row: &Vec<Text>| row.iter().map(words).collect();
            Block::Table(rows.iter().map(row).collect())
        }
        Block::Code(..) | Block::Rule => said.clone(),
    }
}

fn paragraph(words: &str) -> Block {
    let mut text = Text::default();
    text.push(words, Marks::default());
    Block::Paragraph(text)
}

fn unseen(words: &str) -> Block {
    let mut text = Text::default();
    let quiet = Marks {
        quiet: true,
        ..Marks::default()
    };
    text.push(words, quiet);
    Block::Paragraph(text)
}

impl Page {
    pub(crate) fn of(text: &str) -> Page {
        let (own, quoted) = quoted_after(text);
        let own = (!own.is_empty()).then(|| Piece::Said(paragraph(own)));
        let quoted = (!quoted.is_empty()).then(|| Piece::Said(paragraph(quoted)));
        Page {
            own: own.into_iter().collect(),
            quoted: quoted.into_iter().collect(),
        }
    }

    /// The page with the pictures the mail carries, and any other by what it shows in words.
    pub(crate) fn carrying(self, carried: &BTreeSet<&str>) -> Page {
        let piece = |piece: Piece| match piece {
            Piece::Picture { id, words } if !carried.contains(id.as_str()) => {
                (!words.is_empty()).then(|| Piece::Said(unseen(&words)))
            }
            piece => Some(piece),
        };
        Page {
            own: self.own.into_iter().filter_map(piece).collect(),
            quoted: self.quoted.into_iter().filter_map(piece).collect(),
        }
    }

    pub fn pictures(&self) -> impl Iterator<Item = &str> {
        let pieces = self.own.iter().chain(&self.quoted);
        pieces.filter_map(|piece| match piece {
            Piece::Picture { id, .. } => Some(id.as_str()),
            Piece::Said(_) => None,
        })
    }

    /// The page as a screen draws it: each link says where it leads, and only one that opens is
    /// pressed.
    pub fn drawn(&self) -> Page {
        let piece = |piece: &Piece| match piece {
            Piece::Said(said) => Piece::Said(block(said)),
            Piece::Picture { .. } => piece.clone(),
        };
        Page {
            own: self.own.iter().map(piece).collect(),
            quoted: self.quoted.iter().map(piece).collect(),
        }
    }
}

#[cfg(test)]
#[path = "../tests/places.rs"]
mod tests;
