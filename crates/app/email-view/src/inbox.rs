//! A list as it is open: its threads a page at a time, the envelopes this device opened of their newest
//! mails, and what is looked for among them, which no computer but this one can read.
use std::collections::{BTreeMap, BTreeSet};

use email_contract::{Envelope, MailId, MailboxId, Thread};
use email_sealed::{Opens, Secrets, Unopened};
use encryption_role::Waits;
use view::Paged;
use view::prelude::*;

use crate::read::{self, Row};
use crate::route::Listed;
use crate::waits::lacked;

/// How many threads are read for what is looked for before its reader is asked whether to go on.
const FAR: usize = 300;

pub(crate) struct Inbox {
    pub(crate) listed: Listed,
    pub(crate) threads: Paged<Row, Inbox>,
    chain: String,
    secrets: BTreeMap<MailboxId, Secrets>,
    envelopes: BTreeMap<MailId, Envelope>,
    looking: Option<Looking>,
    waits: Waits,
}

/// The field over a list whose words are looked for in it.
pub(crate) struct Looks {
    /// How deep the page was it was opened over.
    pub(crate) over: usize,
    pub(crate) field: TextField,
}

/// Words looked for, and how many threads are read for them by themselves.
struct Looking {
    words: Vec<String>,
    far: usize,
}

/// Whether an envelope says all of these, in whichever of its parts.
fn says(envelope: &Envelope, address: &str, words: &[String]) -> bool {
    let people = std::iter::once(&envelope.from).chain(&envelope.to);
    let people = people.flat_map(|person| [person.name.as_str(), person.address.as_str()]);
    let parts = [&envelope.subject, &envelope.first_words, address].into_iter();
    let parts = people.chain(parts).map(str::to_lowercase);
    let said = parts.collect::<Vec<_>>().join("\n");
    words.iter().all(|word| said.contains(word))
}

impl Inbox {
    pub(crate) fn of(
        listed: Listed,
        (chain, me): (&str, u64),
        secrets: BTreeMap<MailboxId, Secrets>,
        cx: &mut Context<Self>,
    ) -> Self {
        let threads = Paged::new(
            move |reading, after| read::threads(reading.host(), (listed, me), after),
            |inbox: &mut Self| Some(&mut inbox.threads),
            cx,
        );
        Self {
            listed,
            threads: threads.on_moved(Self::moved),
            chain: chain.to_owned(),
            secrets,
            envelopes: BTreeMap::new(),
            looking: None,
            waits: Waits::default(),
        }
    }

    pub(crate) fn opens_with(
        &mut self,
        home: MailboxId,
        secrets: Option<Secrets>,
        cx: &mut Context<Self>,
    ) {
        if self.secrets.get(&home) == secrets.as_ref() {
            return;
        }
        match secrets {
            Some(secrets) => self.secrets.insert(home, secrets),
            None => self.secrets.remove(&home),
        };
        self.open();
        cx.notify();
    }

    fn moved(&mut self, cx: &mut Context<Self>) {
        self.open();
        self.wait(cx);
        self.looks_on(cx);
        cx.notify();
    }

    fn rows_of(&self, home: MailboxId) -> impl Iterator<Item = &Row> {
        let rows = self.threads.rows().iter();
        rows.filter(move |row| row.thread.home() == home)
    }

    fn wait(&mut self, cx: &mut Context<Self>) {
        let homes: BTreeSet<MailboxId> = self.held().map(Thread::home).collect();
        for home in homes {
            let mails = self.rows_of(home);
            let lacked = lacked(mails.map(|row| (&row.thread.newest.sealed, &row.contents)));
            let again = |inbox: &mut Self, cx: &mut Context<Self>| inbox.threads.reread(cx);
            let thing = email_sealed::thing(home);
            self.waits
                .wait(&thing, &lacked, |inbox| &mut inbox.waits, again, cx);
        }
    }

    pub(crate) fn shut(&self, home: MailboxId) -> Option<Unopened> {
        let mut contents = self.rows_of(home).flat_map(|row| row.contents.values());
        contents.find_map(|content| content.as_ref().err().cloned())
    }

    fn opened(&self, Row { thread, contents }: &Row) -> Option<Envelope> {
        let secrets = self.secrets.get(&thread.home()).cloned();
        let opens = Opens::of(&self.chain, &thread.address.0, secrets.unwrap_or_default());
        let opens = opens.with(contents.clone());
        opens.envelope(&thread.newest.sealed)
    }

    fn open(&mut self) {
        let rows = self.threads.rows().iter();
        let rows = rows.map(|row| (row, row.thread.newest.id));
        let unopened = rows.filter(|(_, newest)| !self.envelopes.contains_key(newest));
        let opened: Vec<(MailId, Envelope)> = unopened
            .filter_map(|(row, newest)| Some((newest, self.opened(row)?)))
            .collect();
        self.envelopes.extend(opened);
    }

    pub(crate) fn held(&self) -> impl Iterator<Item = &Thread> {
        self.threads.rows().iter().map(|row| &row.thread)
    }

    pub(crate) fn envelope(&self, thread: &Thread) -> Option<&Envelope> {
        self.envelopes.get(&thread.newest.id)
    }

    /// Looks for words among what this device opened, and for nothing where there are none.
    pub(crate) fn looks_for(&mut self, written: &str, cx: &mut Context<Self>) {
        let words = written.split_whitespace().map(str::to_lowercase);
        let words: Vec<String> = words.collect();
        let far = self.looking.as_ref().map_or(FAR, |looking| looking.far);
        self.looking = (!words.is_empty()).then_some(Looking { words, far });
        self.looks_on(cx);
        cx.notify();
    }

    fn looks_on(&mut self, cx: &mut Context<Self>) {
        let is_far_enough =
            (self.looking.as_ref()).is_none_or(|looking| self.threads.rows().len() >= looking.far);
        let may_go_on = self.threads.goes_on() && self.threads.refused().is_none();
        if !is_far_enough && may_go_on {
            self.threads.more(cx);
        }
    }

    /// The threads it shows: all of them, or those that say what is looked for.
    pub(crate) fn shown(&self) -> impl Iterator<Item = &Thread> {
        let is_shown = |thread: &&Thread| match &self.looking {
            None => true,
            Some(looking) => {
                let envelope = self.envelope(thread);
                envelope.is_some_and(|it| says(it, &thread.address.0, &looking.words))
            }
        };
        self.held().filter(is_shown)
    }

    pub(crate) fn is_looking(&self) -> bool {
        self.looking.is_some()
    }

    /// Goes on past the threads it holds: a page, or as far again as it looked.
    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        let held = self.threads.rows().len();
        if let Some(looking) = &mut self.looking {
            looking.far = held + FAR;
        }
        self.threads.more(cx);
        cx.notify();
    }
}

#[test]
fn what_is_looked_for_stands_in_whichever_part_of_an_envelope_in_any_case() {
    let mina = email_contract::Person {
        name: "Mina Park".into(),
        address: "mina@example.com".into(),
    };
    let envelope = Envelope {
        from: mina,
        sender: email_contract::Sender::Confirmed,
        to: Vec::new(),
        subject: "Invoice for December".into(),
        first_words: "Where do I find it?".into(),
        files: 0,
    };
    let is_found = |written: &str| {
        let words: Vec<String> = written.split_whitespace().map(str::to_lowercase).collect();
        says(&envelope, "support@example.org", &words)
    };
    for written in ["invoice", "MINA where", "support december", "example.com"] {
        assert!(is_found(written), "{written}");
    }
    assert!(!is_found("mina january"));
}
