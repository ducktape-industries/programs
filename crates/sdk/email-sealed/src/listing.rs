//! What email lists, read whole: the addresses, those that appeared under an ending, who carries their
//! mail, and a thread with its mails.
use email_contract::{Carrier, Mail, Mailbox, MailboxId, Name, Thread, ThreadId, Way, ask};
use error::Error;
use mls_view::Device;
use program::Ask;
use store::{Page, PageRequest, all_pages};

async fn every<H: Device, A: Ask<Reply: Page> + 'static>(
    host: &H,
    mut ask: impl FnMut(PageRequest) -> A,
) -> Result<Vec<<A::Reply as Page>::Row>, Error> {
    let page = |after| {
        let asked = host.query(ask(PageRequest::resume(after, u64::MAX)));
        async move { asked.await.map(Page::into_parts) }
    };
    all_pages(page).await
}

pub async fn mailboxes<H: Device>(host: &H, reader: Option<u64>) -> Result<Vec<Mailbox>, Error> {
    let rows = every(host, |page| ask::Mailboxes { reader, page }).await?;
    Ok(rows.into_iter().filter_map(|row| row.read()).collect())
}

/// The addresses that appeared under an ending, the one with the newest mail first.
pub async fn names<H: Device>(host: &H, mailbox: MailboxId) -> Result<Vec<Name>, Error> {
    let rows = every(host, |page| ask::Names { mailbox, page }).await?;
    Ok(rows.into_iter().filter_map(|row| row.read()).collect())
}

pub async fn carriers<H: Device>(host: &H) -> Result<Vec<Carrier>, Error> {
    let rows = every(host, |page| ask::Carriers { page }).await?;
    Ok(rows.into_iter().filter_map(|row| row.read()).collect())
}

/// A thread and its mails, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub thread: Thread,
    pub mails: Vec<Mail>,
}

impl Held {
    /// The mail an answer answers: the newest that came, else the newest that went.
    pub fn answered(&self) -> Option<&Mail> {
        let mut came = self.mails.iter().rev().filter(|mail| mail.way == Way::In);
        came.next().or(self.mails.last())
    }
}

pub async fn thread<H: Device>(
    host: &H,
    thread: ThreadId,
    reader: u64,
) -> Result<Option<Held>, Error> {
    let row = host.query(ask::Thread { thread, reader }).await?;
    let Some(row) = row.and_then(|row| row.read()) else {
        return Ok(None);
    };
    let mails = every(host, |page| ask::Mails { thread, page }).await?;
    Ok(Some(Held {
        thread: row,
        mails: mails.into_iter().filter_map(|mail| mail.read()).collect(),
    }))
}
