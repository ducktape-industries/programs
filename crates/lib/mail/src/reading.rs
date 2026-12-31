//! A mail as it arrived (RFC 5322 and MIME), read for a person: who, when, what it says as text and
//! as a page, the pictures in it and its files. Nothing in it is fetched or run.
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::ops::Range;

use email_contract::{Envelope, FIRST_WORDS, File, Letter, Person, Sender};
use mail_parser::{
    Address, HeaderValue, Message, MessageParser, MessagePart, MimeHeaders, PartType,
};

use crate::page::{self, Page, begins, signs};

pub const HTTPS: &str = "https://";
/// The marks that may end a web address in a sentence; a run of more is no address.
const MARKS_AFTER: usize = 16;
/// The kinds of picture that are shown in a mail; one of another kind is a file of it.
const SHOWN: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// A picture that stands in a page, under the id the page names it by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub id: String,
    pub file: File,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub from: Person,
    pub reply_to: Vec<Person>,
    pub to: Vec<Person>,
    pub cc: Vec<Person>,
    pub subject: String,
    /// When its sender says it was written, in milliseconds since the epoch.
    pub written: Option<u64>,
    /// Its own Message-ID, without angle brackets.
    pub id: Option<String>,
    /// The Message-IDs it refers to, oldest first.
    pub refers: Vec<String>,
    pub text: String,
    /// What it says as it is laid out; a carrier, which shows nobody a mail, reads none.
    pub page: Page,
    pub pictures: Vec<Picture>,
    pub files: Vec<File>,
    /// Pictures it would have had fetched from elsewhere.
    pub pictures_elsewhere: u32,
}

impl Read {
    /// Has it say this page, and the text of it where there is none. The pictures that stand in the
    /// page are its pictures, and any other is a file of it.
    pub fn laid_out(mut self, page: Option<Page>) -> Read {
        let page = page.unwrap_or_else(|| Page::of(&self.text));
        let carried: BTreeSet<&str> = self.pictures.iter().map(|one| one.id.as_str()).collect();
        self.page = page.carrying(&carried);
        let named: BTreeSet<&str> = self.page.pictures().collect();
        let (shown, unshown): (Vec<_>, Vec<_>) = std::mem::take(&mut self.pictures)
            .into_iter()
            .partition(|one| named.contains(one.id.as_str()));
        self.pictures = shown;
        self.files.extend(unshown.into_iter().map(|one| one.file));
        self
    }

    /// All it carries: its files, then its pictures.
    pub fn carried(&self) -> impl Iterator<Item = &File> {
        let pictures = self.pictures.iter().map(|one| &one.file);
        self.files.iter().chain(pictures)
    }
}

/// Whether a file of this type is shown where it stands in a mail.
pub fn is_a_picture(kind: &str) -> bool {
    SHOWN.contains(&kind)
}

/// A mail as a list and its thread's place need it, which is all a carrier does: its page is not laid
/// out.
pub fn glance(mail: &[u8]) -> Option<Read> {
    MessageParser::default().parse(mail).map(glanced)
}

pub fn read(mail: &[u8]) -> Option<Read> {
    let message = MessageParser::default().parse(mail)?;
    let page = page_of(&message);
    Some(glanced(message).laid_out(page))
}

fn glanced(message: Message) -> Read {
    let from = message.from().map(people).unwrap_or_default();
    let named = named_pictures(&message);
    let read = Read {
        from: from.into_iter().next().unwrap_or_default(),
        reply_to: message.reply_to().map(people).unwrap_or_default(),
        to: message.to().map(people).unwrap_or_default(),
        cc: message.cc().map(people).unwrap_or_default(),
        subject: message.subject().map(one_line).unwrap_or_default(),
        written: written(&message),
        id: message.message_id().map(str::to_owned),
        refers: refers(&message),
        text: text(&message),
        pictures_elsewhere: pictures_elsewhere(&message),
        ..Read::default()
    };
    let (pictures, files) = files(message, named);
    Read {
        pictures,
        files,
        ..read
    }
}

/// The topmost header of a name, which the last server that took the mail in wrote.
pub fn top_header(mail: &[u8], name: &str) -> Option<String> {
    let message = MessageParser::default().parse_headers(mail)?;
    let mut headers = message.headers_raw();
    let (_, value) = headers.find(|(named, _)| named.eq_ignore_ascii_case(name))?;
    Some(one_line(value))
}

/// Whether a character is drawn where it is read: no control one, and none of the marks that turn
/// the direction of the words after them, which would draw an address or a file's name as another.
pub(crate) fn stays_in_place(c: char) -> bool {
    let turns = matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    !(c.is_control() | turns)
}

/// A text as it may be drawn, its lines and tabs kept.
pub fn drawn_as_read(mut text: String) -> String {
    text.retain(|c| matches!(c, '\n' | '\t') | stays_in_place(c));
    text
}

fn one_line(text: &str) -> String {
    let in_place = |c: &char| c.is_whitespace() | stays_in_place(*c);
    let text: String = text.chars().filter(in_place).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn people(address: &Address) -> Vec<Person> {
    let person = |one: &mail_parser::Addr| Person {
        name: one.name().map(one_line).unwrap_or_default(),
        address: one.address().map(one_line).unwrap_or_default(),
    };
    address
        .iter()
        .map(person)
        .filter(|person| !person.address.is_empty())
        .collect()
}

fn written(message: &Message) -> Option<u64> {
    let seconds = message.date()?.to_timestamp();
    u64::try_from(seconds).ok().map(|seconds| seconds * 1000)
}

fn ids(value: &HeaderValue) -> Vec<String> {
    match value {
        HeaderValue::Text(id) => vec![id.to_string()],
        HeaderValue::TextList(ids) => ids.iter().map(|id| id.to_string()).collect(),
        _ => Vec::new(),
    }
}

fn refers(message: &Message) -> Vec<String> {
    let mut refers = ids(message.references());
    for answered in ids(message.in_reply_to()) {
        if !refers.contains(&answered) {
            refers.push(answered);
        }
    }
    refers
}

fn text(message: &Message) -> String {
    let parts = message.text_body.iter().filter_map(|id| {
        let part = message.parts.get(*id as usize)?;
        match &part.body {
            PartType::Text(text) => Some(text.to_string()),
            PartType::Html(html) => Some(page::text(html)),
            _ => None,
        }
    });
    let text = parts.reduce(|mut text, part| {
        text.push('\n');
        text.push_str(&part);
        text
    });
    let mut text = drawn_as_read(text.unwrap_or_default());
    text.truncate(text.trim_end().len());
    text.drain(..text.len() - text.trim_start().len());
    text
}

/// What a mail with a web page says, laid out; none for one that is text alone, or too full to be.
fn page_of(message: &Message) -> Option<Page> {
    let parts = message.html_body.iter();
    let parts = parts.filter_map(|id| message.parts.get(*id as usize));
    let is_a_page = |part: &MessagePart| matches!(part.body, PartType::Html(_));
    if !parts.clone().any(is_a_page) {
        return None;
    }
    page::read(parts.filter_map(|part| match &part.body {
        PartType::Html(html) => Some(Cow::Borrowed(html.as_ref())),
        PartType::Text(text) => Some(Cow::Owned(page::lines(text))),
        _ => None,
    }))
}

fn bytes(body: PartType) -> Vec<u8> {
    match body {
        PartType::Text(text) | PartType::Html(text) => text.into_owned().into_bytes(),
        PartType::Binary(bytes) | PartType::InlineBinary(bytes) => bytes.into_owned(),
        PartType::Message(mail) => mail.raw_message().to_vec(),
        PartType::Multipart(_) => Vec::new(),
    }
}

fn kind(part: &MessagePart) -> String {
    let kind = part.content_type().map(|kind| {
        let within = kind.subtype().unwrap_or("octet-stream");
        format!("{}/{within}", kind.ctype()).to_ascii_lowercase()
    });
    kind.unwrap_or_else(|| "application/octet-stream".to_owned())
}

/// The pictures that stand in its page, by the ids `named` there, and its files.
fn files(mut message: Message, mut named: BTreeSet<String>) -> (Vec<Picture>, Vec<File>) {
    let (mut pictures, mut files) = (Vec::new(), Vec::new());
    let attached = std::mem::take(&mut message.attachments);
    for (at, id) in attached.into_iter().enumerate() {
        let Some(part) = message.parts.get_mut(id as usize) else {
            continue;
        };
        let content_type = kind(part);
        let id = part.content_id().and_then(|id| named.take(id));
        let id = id.filter(|_| is_a_picture(&content_type));
        let name = part.attachment_name().map(file_name);
        let name = name.filter(|name| !name.is_empty());
        let file = File {
            name: name.unwrap_or_else(|| format!("file {}", at + 1)),
            content_type,
            bytes: bytes(std::mem::take(&mut part.body)),
        };
        match id {
            Some(id) => pictures.push(Picture { id, file }),
            None => files.push(file),
        }
    }
    (pictures, files)
}

/// A file's own name: no folder of the reader's computer is the sender's to name.
fn file_name(written: &str) -> String {
    let last = written.rsplit(['/', '\\']).next().unwrap_or_default();
    let shown: String = last.chars().filter(|c| stays_in_place(*c)).collect();
    match shown.trim_matches('.').is_empty() {
        true => String::new(),
        false => shown,
    }
}

fn pages<'a>(message: &'a Message) -> impl Iterator<Item = &'a str> {
    message.parts.iter().filter_map(|part| match &part.body {
        PartType::Html(html) => Some(html.as_ref()),
        _ => None,
    })
}

fn pictures_elsewhere(message: &Message) -> u32 {
    pages(message).map(fetched_pictures).sum()
}

/// The ids by which its pages name what the mail carries.
fn named_pictures(message: &Message) -> BTreeSet<String> {
    let after_each = pages(message).flat_map(|html| after(html, page::CID));
    let ends = |c: char| c.is_whitespace() | matches!(c, '"' | '\'' | '>' | ')');
    let written = after_each.filter_map(|rest| rest.split(ends).next());
    written.map(|id| page::named(&signs::read(id))).collect()
}

/// What follows each place where `with` stands in `text`, in capitals or not, up to the next one.
fn after<'a>(text: &'a str, with: &'a str) -> impl Iterator<Item = &'a str> {
    let places = text.char_indices().map(|(at, _)| at);
    let mut places = places.filter(|at| begins(&text[*at..], with)).peekable();
    std::iter::from_fn(move || {
        let from = places.next()? + with.len();
        let to = places.peek().copied().unwrap_or(text.len());
        text.get(from..to)
    })
}

fn fetched_pictures(html: &str) -> u32 {
    let fetched = after(html, "<img").filter(|rest| {
        let tag = rest.split('>').next().unwrap_or_default();
        let source = after(tag, "src").next().unwrap_or_default();
        let source = source.trim_start_matches([' ', '=', '"', '\'']);
        ["http:", "https:", "//"]
            .iter()
            .any(|with| begins(source, with))
    });
    fetched.count() as u32
}

/// What a mailbox's list shows of a mail that came.
pub fn envelope(read: &Read, sender: Sender) -> Envelope {
    Envelope {
        from: read.from.clone(),
        sender,
        to: read.to.iter().chain(&read.cc).cloned().collect(),
        subject: read.subject.clone(),
        first_words: first_words(&read.text),
        files: read.files.len() as u32,
    }
}

/// What a mailbox's list shows of a letter written here.
pub fn written_here(letter: &Letter) -> Envelope {
    Envelope {
        from: letter.from.clone(),
        sender: Sender::Us,
        to: letter.to.iter().chain(&letter.cc).cloned().collect(),
        subject: letter.subject.clone(),
        first_words: first_words(&letter.text),
        files: letter.attached().count() as u32,
    }
}

pub fn first_words(text: &str) -> String {
    let own = quoted_after(text).0;
    let words = own.split_whitespace().flat_map(|word| [" ", word]);
    words
        .flat_map(str::chars)
        .skip(1)
        .take(FIRST_WORDS)
        .collect()
}

/// What a mail says itself, and what it quotes of the mails before it at its end.
pub fn quoted_after(text: &str) -> (&str, &str) {
    let mut quoted_from = text.len();
    let mut at = text.len();
    for line in text.split_inclusive('\n').rev() {
        at -= line.len();
        let line = line.trim();
        if line.starts_with('>') {
            quoted_from = at;
        } else if !line.is_empty() {
            break;
        }
    }
    let nothing_is_quoted = quoted_from == text.len();
    if nothing_is_quoted {
        return (text, "");
    }
    let before = text[..quoted_from].trim_end();
    let introduced = before.ends_with(':');
    let own = match introduced {
        true => before[..before.rfind("\n\n").unwrap_or(0)].trim_end(),
        false => before,
    };
    (own, text[own.len()..].trim_start_matches('\n'))
}

/// Where a text names `https` addresses, which are the web addresses an app opens. In a text drawn as
/// it is read (`drawn_as_read`) what is pressed there is what is read there.
pub fn addresses(text: &str) -> Vec<Range<usize>> {
    let mut after = 0;
    let words = text.split_inclusive(char::is_whitespace).map(|word| {
        let from = after;
        after += word.len();
        (from, word.trim_end())
    });
    words
        .filter_map(|(from, word)| {
            let mut places = word.char_indices().map(|(at, _)| at);
            let at = places.find(|at| begins(&word[*at..], HTTPS))?;
            let run = word[at..].split(['<', '>', '"']).next()?;
            let bare = run.trim_end_matches(|c: char| c.is_ascii_punctuation());
            let is_address = (bare.len() > HTTPS.len()) & (run.len() - bare.len() <= MARKS_AFTER);
            let from = from + at;
            is_address.then(|| from..from + ducklink::bare_end(run))
        })
        .collect()
}

#[cfg(test)]
#[path = "tests/reading.rs"]
mod tests;
