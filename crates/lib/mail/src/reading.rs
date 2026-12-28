//! A mail as it arrived (RFC 5322 and MIME), read for a person: who, when and what it says as text
//! alone, its files, and how many pictures of it stand elsewhere. Nothing in it is fetched or run.
use std::borrow::Cow;

use email_contract::{Envelope, FIRST_WORDS, File, Person, Sender};
use mail_parser::{Address, HeaderValue, Message, MessageParser, MimeHeaders, PartType};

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
    pub files: Vec<File>,
    /// Pictures it would have had fetched from elsewhere.
    pub pictures_elsewhere: u32,
}

pub fn read(mail: &[u8]) -> Option<Read> {
    let message = MessageParser::default().parse(mail)?;
    let from = message.from().map(people).unwrap_or_default();
    Some(Read {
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
        files: files(message),
    })
}

/// The topmost header of a name, which the last server that took the mail in wrote.
pub fn top_header(mail: &[u8], name: &str) -> Option<String> {
    let message = MessageParser::default().parse_headers(mail)?;
    let mut headers = message.headers_raw();
    let (_, value) = headers.find(|(named, _)| named.eq_ignore_ascii_case(name))?;
    Some(one_line(value))
}

fn one_line(text: &str) -> String {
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
    let parts = (0..message.text_body_count()).filter_map(|part| message.body_text(part));
    let text = parts.map(Cow::into_owned).reduce(|mut text, part| {
        text.push('\n');
        text.push_str(&part);
        text
    });
    let mut text = text.unwrap_or_default();
    text.retain(|c| c == '\n' || c == '\t' || !c.is_control());
    text.truncate(text.trim_end().len());
    text.drain(..text.len() - text.trim_start().len());
    text
}

fn bytes(body: PartType) -> Vec<u8> {
    match body {
        PartType::Text(text) | PartType::Html(text) => text.into_owned().into_bytes(),
        PartType::Binary(bytes) | PartType::InlineBinary(bytes) => bytes.into_owned(),
        PartType::Message(mail) => mail.raw_message().to_vec(),
        PartType::Multipart(_) => Vec::new(),
    }
}

fn files(mut message: Message) -> Vec<File> {
    let named = |part: &mut mail_parser::MessagePart, at: usize| File {
        name: (part.attachment_name())
            .map(file_name)
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| format!("file {}", at + 1)),
        content_type: part.content_type().map_or_else(
            || "application/octet-stream".to_owned(),
            |kind| {
                format!(
                    "{}/{}",
                    kind.ctype(),
                    kind.subtype().unwrap_or("octet-stream")
                )
            },
        ),
        bytes: bytes(std::mem::take(&mut part.body)),
    };
    let attached = message.attachments.iter().enumerate();
    attached
        .filter_map(|(at, id)| Some(named(message.parts.get_mut(*id as usize)?, at)))
        .collect()
}

/// A file's own name: no folder of the reader's computer is the sender's to name.
fn file_name(written: &str) -> String {
    let last = written.rsplit(['/', '\\']).next().unwrap_or_default();
    let shown: String = last.chars().filter(|c| !c.is_control()).collect();
    match shown.trim_matches('.').is_empty() {
        true => String::new(),
        false => shown,
    }
}

fn pictures_elsewhere(message: &Message) -> u32 {
    let pages = message.parts.iter().filter_map(|part| match &part.body {
        PartType::Html(html) => Some(html.as_ref()),
        _ => None,
    });
    pages.map(fetched_pictures).sum()
}

fn begins(text: &str, with: &str) -> bool {
    let begins = text.get(..with.len());
    begins.is_some_and(|begins| begins.eq_ignore_ascii_case(with))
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

#[cfg(test)]
#[path = "tests/reading.rs"]
mod tests;
