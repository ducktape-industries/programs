//! A thread as a text that stands by itself, for an agent it is shown to: its newest mail first, each
//! under who wrote it, to whom and when, in the words its page draws. What only a page shows (a picture, a
//! file) is said by its name. What a mail says stands indented, so that no stranger's words read as the
//! head of another mail.
use std::rc::Rc;

use email_contract::{Envelope, Mail, Person, Sender, ThreadId};
use email_sealed::Opens;
use mail::page::plain;
use mail::reading::Read;
use view::prelude::*;

use crate::opens::{self, Opened};
use crate::words;

/// An agent is shown no more of a file than this: the end of a longer thread, its oldest mails, is left
/// out.
const MOST: usize = 128 * 1024;
/// The most letters of a subject that name the text.
const NAMED: usize = 60;
const INDENT: &str = "  ";

/// A mail as this device has it so far.
pub(crate) struct Told {
    pub(crate) mail: Mail,
    pub(crate) envelope: Option<Envelope>,
    /// What whoever wrote it here is called.
    pub(crate) by: Option<String>,
    pub(crate) opened: Option<Rc<Opened>>,
}

/// A whole thread, its newest mail first.
pub(crate) struct Whole {
    pub(crate) thread: ThreadId,
    /// The address it came to.
    pub(crate) address: String,
    pub(crate) opens: Option<Opens>,
    pub(crate) mails: Vec<Told>,
}

impl Whole {
    fn subject(&self) -> String {
        let first = self.mails.last().and_then(|told| told.envelope.as_ref());
        let subject = first.map(|envelope| one_line(&envelope.subject));
        let subject = subject.filter(|subject| !subject.is_empty());
        subject.unwrap_or_else(|| say!(no_subject).to_owned())
    }

    /// What it is called as a file.
    pub(crate) fn name(&self) -> String {
        let parts = |c: char| c.is_whitespace() | c.is_control() | "/\\:*?\"<>|".contains(c);
        let subject = self.subject();
        let words = subject.split(parts).filter(|word| !word.is_empty());
        let name = words.collect::<Vec<_>>().join(" ");
        let name: String = name.trim_start_matches('.').chars().take(NAMED).collect();
        format!("{}.txt", name.trim())
    }

    fn head(&self) -> String {
        let count = self.mails.len();
        let order = (count > 1).then(|| words::newest_of(count));
        let lines = [
            Some(words::subject_line(&self.subject())),
            Some(words::came_to(&self.address)),
            order,
            Some(say!(each_mail_stands_indented).to_owned()),
        ];
        lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
    }
}

fn one_line(said: &str) -> String {
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn indented(said: &str) -> String {
    let lines = said.lines().map(|line| match line.trim().is_empty() {
        true => String::new(),
        false => format!("{INDENT}{line}"),
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The thread's text. A body this device didn't open yet is opened as it is come to and let go once it is
/// told, for a mail comes with its files.
pub(crate) async fn text(host: &Host, whole: Whole) -> String {
    let mut text = whole.head();
    let Whole { opens, mails, .. } = whole;
    let oldest = mails.last().map(|told| told.mail.id);
    for told in mails {
        text.push_str("\n\n");
        let is_oldest = Some(told.mail.id) == oldest;
        text.push_str(&mail_told(host, opens.clone(), told, is_oldest).await);
        if text.len() > MOST {
            break;
        }
    }
    cut(text)
}

fn cut(mut text: String) -> String {
    if text.len() <= MOST {
        return text;
    }
    let ends = format!("\n\n{}", say!(rest_of_thread_left_out));
    text.truncate(text.floor_char_boundary(MOST - ends.len()));
    text.push_str(&ends);
    text
}

async fn mail_told(host: &Host, opens: Option<Opens>, told: Told, is_oldest: bool) -> String {
    let Told {
        mail,
        envelope,
        by,
        opened,
    } = told;
    let kept = design::date(mail.kept.time);
    let Some(envelope) = envelope else {
        let shut = say!(this_device_cant_open_this_mail);
        return format!("{}\n\n{shut}", words::date_line(&kept));
    };
    let opened = match (opened, opens) {
        (Some(opened), _) => Ok(opened),
        (None, Some(opens)) => opens::body(host.clone(), opens, mail).await.map(Rc::new),
        (None, None) => Err(Error::new(
            "unauthorized",
            say!(this_device_cant_open_this_mail),
        )),
    };
    let read = opened.as_ref().map(|opened| &opened.read);
    let mut said = vec![over(&envelope, by, read.ok(), &kept)];
    match read {
        Ok(read) => said.extend(says(read, is_oldest)),
        Err(refusal) => {
            let unopened = say!(this_mail_did_not_open);
            said.push(words::unread(unopened, &design::sentence(refusal)));
        }
    }
    said.join("\n\n")
}

/// The lines over a mail: whose it is, whom it went to and when it was kept. Its envelope has whoever got a
/// copy among those it went to, so only a mail that opened tells the two apart.
fn over(envelope: &Envelope, by: Option<String>, read: Option<&Read>, kept: &str) -> String {
    let from = written_out(&envelope.from);
    let from = match by {
        Some(by) => words::as_address(&by, &from),
        None => from,
    };
    let to = read.map_or(&envelope.to, |read| &read.to);
    let copied = read.map(|read| read.cc.as_slice()).unwrap_or_default();
    let is_unconfirmed = envelope.sender == Sender::NotConfirmed;
    let lines = [
        Some(words::from_line(&from)),
        is_unconfirmed.then(|| say!(sender_not_confirmed).to_owned()),
        (!to.is_empty()).then(|| words::to_line(&everybody(to))),
        (!copied.is_empty()).then(|| words::copied_line(&everybody(copied))),
        Some(words::date_line(kept)),
    ];
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// What a mail says itself. What it quotes stands in the thread already, but for what the first one does.
fn says(read: &Read, is_oldest: bool) -> impl Iterator<Item = String> + use<> {
    let own = plain(&read.page.own);
    let own = match own.trim().is_empty() {
        true => say!(this_mail_has_no_text).to_owned(),
        false => own,
    };
    let quoted = plain(&read.page.quoted);
    let quoted = (!quoted.trim().is_empty()).then(|| match is_oldest {
        true => format!("{}\n{}", say!(it_quotes), indented(&quoted)),
        false => say!(what_it_quotes_left_out).to_owned(),
    });
    let files: Vec<String> = read.files.iter().map(|file| one_line(&file.name)).collect();
    let files = (!files.is_empty()).then(|| words::files_left_out(&files.join(", ")));
    [Some(indented(&own)), quoted, files].into_iter().flatten()
}

fn written_out(person: &Person) -> String {
    match person.name.is_empty() {
        true => one_line(&person.address),
        false => format!("{} <{}>", one_line(&person.name), one_line(&person.address)),
    }
}

fn everybody(people: &[Person]) -> String {
    let people: Vec<String> = people.iter().map(written_out).collect();
    people.join(", ")
}
