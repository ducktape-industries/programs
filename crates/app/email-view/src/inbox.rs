//! A mailbox's list as it is open: its threads a page at a time, in the inbox or in the archive, and
//! the envelopes this device opened of their newest mails.
use std::collections::BTreeMap;

use email_contract::{Envelope, MailId, MailboxId, Thread};
use view::Paged;
use view::prelude::*;

use crate::opens::Opens;
use crate::read;

pub(crate) struct Inbox {
    pub(crate) mailbox: MailboxId,
    pub(crate) archived: bool,
    pub(crate) threads: Paged<Thread, Inbox>,
    opens: Option<Opens>,
    envelopes: BTreeMap<MailId, Envelope>,
}

impl Inbox {
    pub(crate) fn of(
        mailbox: MailboxId,
        archived: bool,
        me: u64,
        opens: Option<Opens>,
        cx: &mut Context<Self>,
    ) -> Self {
        let threads = Paged::new(
            move |reading, after| read::threads(reading.host(), (mailbox, archived, me), after),
            |inbox: &mut Self| Some(&mut inbox.threads),
            cx,
        );
        Self {
            mailbox,
            archived,
            threads: threads.on_moved(Self::open),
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

    pub(crate) fn read_again(&mut self, cx: &mut Context<Self>) {
        self.threads.reread(cx);
    }

    pub(crate) fn more(&mut self, cx: &mut Context<Self>) {
        self.threads.more(cx);
        cx.notify();
    }
}
