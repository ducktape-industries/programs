//! What the view asks the network: the addresses the reader may see, a page of a mailbox's threads,
//! and one thread whole.
use email_contract::{Mail, Mailbox, MailboxId, PageRequest, Thread, ThreadId, Way, ask};
use view::host::Page;
use view::prelude::*;

const PAGE: u64 = 30;

/// The addresses the reader sees: those they read, and for an owner of the network every one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Addresses {
    pub(crate) owns: bool,
    pub(crate) mailboxes: Vec<Mailbox>,
}

/// A thread and its mails, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Held {
    pub(crate) thread: Thread,
    pub(crate) mails: Vec<Mail>,
}

impl Held {
    /// The mail an answer answers: the newest that came, else the newest that went.
    pub(crate) fn answered(&self) -> Option<&Mail> {
        let mut came = self.mails.iter().rev().filter(|mail| mail.way == Way::In);
        came.next().or(self.mails.last())
    }
}

pub(crate) async fn addresses(host: Host, me: u64) -> Result<Addresses, Error> {
    let owners = host.query(ownership_contract::ask::Owners).await?;
    let owns = match owners {
        Some(group) => {
            let account = me;
            let asked = ownership_contract::ask::InGroup { group, account };
            host.query(asked).await?
        }
        None => false,
    };
    let reader = (!owns).then_some(me);
    let rows = host.query_all(|page| ask::Mailboxes { reader, page });
    let rows = rows.await?;
    Ok(Addresses {
        owns,
        mailboxes: rows.into_iter().filter_map(|row| row.read()).collect(),
    })
}

pub(crate) async fn domains(host: Host) -> Result<Vec<String>, Error> {
    let carriers = host.query_all(|page| ask::Carriers { page }).await?;
    let carriers = carriers.into_iter().filter_map(|carrier| carrier.read());
    Ok(carriers.map(|carrier| carrier.domain).collect())
}

pub(crate) async fn threads(
    host: Host,
    (mailbox, archived, reader): (MailboxId, bool, u64),
    after: Option<Vec<u8>>,
) -> Result<Page<Thread>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let asked = ask::Threads {
        mailbox,
        archived,
        reader,
        page,
    };
    let threads = host.query(asked).await?;
    let rows = threads.items.into_iter().filter_map(|row| row.read());
    Ok((rows.collect(), threads.next))
}

pub(crate) async fn thread(
    host: Host,
    thread: ThreadId,
    reader: u64,
) -> Result<Option<Held>, Error> {
    let row = host.query(ask::Thread { thread, reader }).await?;
    let Some(row) = row.and_then(|row| row.read()) else {
        return Ok(None);
    };
    let mails = host.query_all(|page| ask::Mails { thread, page }).await?;
    Ok(Some(Held {
        thread: row,
        mails: mails.into_iter().filter_map(|mail| mail.read()).collect(),
    }))
}
