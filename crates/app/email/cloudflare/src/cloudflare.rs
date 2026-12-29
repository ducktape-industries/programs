//! Cloudflare's own shapes: what its mail system writes of who sent a mail, and a letter as its
//! `send_email` binding takes it.
use std::collections::BTreeMap;

use email_contract::{Goes, Letter, Person};
use mail::reading::top_header;
use serde::Serialize;

const CHECKED_BY: &str = "mx.cloudflare.net";
/// The most bytes it takes of one header of a letter.
const HEADER: usize = 2048;

/// The domain Cloudflare found to have sent a mail that names it as its writer's (DMARC). It writes
/// what it checked above every header the mail came with, so only the topmost is its own. An address
/// it repeats there may hold any words in quotes, so a header with a quote says nothing.
pub fn confirmed(raw: &[u8]) -> Option<String> {
    let checked = top_header(raw, "Authentication-Results")?;
    let mut results = checked.split(';').map(str::split_whitespace);
    let is_cloudflares = results.next()?.next() == Some(CHECKED_BY);
    let is_plain = !checked.contains('"');
    let dmarc: Vec<Vec<&str>> = (results.map(Iterator::collect::<Vec<_>>))
        .filter(|said| said.first().is_some_and(|how| how.starts_with("dmarc=")))
        .collect();
    let [passed] = dmarc.as_slice() else {
        return None;
    };
    let has_passed = passed.first() == Some(&"dmarc=pass");
    let domain = (passed.iter()).find_map(|said| said.strip_prefix("header.from="))?;
    (is_cloudflares && is_plain && has_passed).then(|| domain.to_owned())
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
enum Party {
    Address(String),
    Named { email: String, name: String },
}

impl From<Person> for Party {
    fn from(person: Person) -> Party {
        match person.name.is_empty() {
            true => Party::Address(person.address),
            false => Party::Named {
                email: person.address,
                name: person.name,
            },
        }
    }
}

/// A file of a letter: `worker.js` puts its `size` bytes in place of the size.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Attachment {
    filename: String,
    #[serde(rename = "type")]
    content_type: String,
    disposition: &'static str,
    /// The id the page names a picture by, where it stands in it.
    #[serde(rename = "contentId", skip_serializing_if = "Option::is_none")]
    content_id: Option<String>,
    size: usize,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Message {
    from: Party,
    to: Vec<Party>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cc: Vec<Party>,
    subject: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    html: Option<String>,
    headers: BTreeMap<&'static str, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    attachments: Vec<Attachment>,
}

fn is_an_id(id: &str) -> bool {
    let breaks_it = |c: char| c.is_whitespace() || c.is_control() || c == '<' || c == '>';
    !id.is_empty() && !id.contains(breaks_it)
}

/// `References` as long as Cloudflare takes one: our thread's, then the nearest of the mails before
/// it, oldest first.
fn references(ours: &str, before: &[String]) -> String {
    let mut line = format!("<{ours}>");
    let mut nearest = Vec::new();
    let mut room = HEADER.saturating_sub(line.len());
    for id in before.iter().rev().filter(|id| is_an_id(id)) {
        let id = format!(" <{id}>");
        if id.len() > room {
            break;
        }
        room -= id.len();
        nearest.push(id);
    }
    line.extend(nearest.into_iter().rev());
    line
}

/// A letter as `send` takes it, and the bytes of its files one after another.
pub fn message(letter: Letter, ours: &str) -> (Message, Vec<u8>) {
    let mut headers = BTreeMap::from([("References", references(ours, &letter.refers))]);
    if let Some(answered) = letter.answers.as_ref().filter(|id| is_an_id(id)) {
        headers.insert("In-Reply-To", format!("<{answered}>"));
    }
    let html = letter.page().map(str::to_owned);
    let mut files = letter.files;
    files.retain(|file| file.goes() != Goes::Page);
    let attachments = files.iter().map(|file| {
        let (disposition, content_id) = match file.goes() {
            Goes::Picture(id) => ("inline", Some(id.to_owned())),
            Goes::Attached | Goes::Page => ("attachment", None),
        };
        Attachment {
            filename: file.name.clone(),
            content_type: file.kind().to_owned(),
            disposition,
            content_id,
            size: file.bytes.len(),
        }
    });
    let message = Message {
        from: letter.from.into(),
        to: letter.to.into_iter().map(Party::from).collect(),
        cc: letter.cc.into_iter().map(Party::from).collect(),
        subject: letter.subject,
        text: letter.text,
        html,
        headers,
        attachments: attachments.collect(),
    };
    let mut bytes = Vec::with_capacity(files.iter().map(|file| file.bytes.len()).sum());
    files.into_iter().for_each(|file| bytes.extend(file.bytes));
    (message, bytes)
}
