//! A mailbox's list as it is open: its threads a page at a time, in the inbox or in the archive, the
//! envelopes this device opened of their newest mails, and over an ending's inbox the addresses that
//! appeared under it.
use std::collections::BTreeMap;

use email_contract::{Envelope, MailId, Mailbox, MailboxId, Name, Thread, ending};
use email_sealed::Opens;
use view::Paged;
use view::prelude::*;

use crate::read;

pub(crate) struct Inbox {
    pub(crate) mailbox: MailboxId,
    pub(crate) archived: bool,
    pub(crate) threads: Paged<Thread, Inbox>,
    pub(crate) names: Option<Paged<Name, Inbox>>,
    opens: Option<Opens>,
    envelopes: BTreeMap<MailId, Envelope>,
}

impl Inbox {
    pub(crate) fn of(
        at: &Mailbox,
        archived: bool,
        me: u64,
        opens: Option<Opens>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mailbox = at.id;
        let has_names = !archived && ending(&at.address) == Some(at.address.as_str());
        let names = has_names.then(|| {
            Paged::new(
                move |reading, after| read::names(reading.host(), mailbox, after),
                |inbox: &mut Self| inbox.names.as_mut(),
                cx,
            )
        });
        let threads = Paged::new(
            move |reading, after| read::threads(reading.host(), (mailbox, archived, me), after),
            |inbox: &mut Self| Some(&mut inbox.threads),
            cx,
        );
        Self {
            mailbox,
            archived,
            threads: threads.on_moved(Self::open),
            names,
            opens,
            envelopes: BTreeMap::new(),
        }
    }

    pub(crate) fn opens_with(&mut self, opens: Option<Opens>, cx: &mut Context<Self>) {
        if self.opens != opens {
            self.opens = opens;
            self.open(cx);
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let Some(opens) = &self.opens else {
            return;
        };
        let newest = self.threads.rows().iter().map(|thread| &thread.newest);
        let unopened = newest.filter(|mail| !self.envelopes.contains_key(&mail.id));
        let opened: Vec<(MailId, Envelope)> = unopened
            .filter_map(|mail| Some((mail.id, opens.envelope(&mail.sealed)?)))
            .collect();
        self.envelopes.extend(opened);
        cx.notify();
    }

    pub(crate) fn envelope(&self, thread: &Thread) -> Option<&Envelope> {
        self.envelopes.get(&thread.newest.id)
    }

    pub(crate) fn is_loading(&self) -> bool {
        let is_reading = |names: &Paged<Name, Self>| names.is_loading();
        self.threads.is_loading() || self.names.as_ref().is_some_and(is_reading)
    }

    pub(crate) fn failed(&self) -> Option<&Error> {
        let names = self.names.as_ref();
        self.threads.failed().or(names.and_then(Paged::failed))
    }

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        self.threads.reread(cx);
        if let Some(names) = &mut self.names {
            names.reread(cx);
        }
    }

    pub(crate) fn more_names(&mut self, cx: &mut Context<Self>) {
        if let Some(names) = &mut self.names {
            names.more(cx);
        }
        cx.notify();
    }

    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        self.threads.more(cx);
        cx.notify();
    }
}
