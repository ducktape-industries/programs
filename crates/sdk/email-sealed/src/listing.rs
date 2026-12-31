//! What email lists, read whole: the addresses, those that appeared under an ending, who carries their
//! mail, and a thread with its mails.
use email_contract::{
    App, Appeared, Carrier, ID, Mail, MailId, Mailbox, MailboxId, Thread, ThreadId, Way, ask,
};
use error::Error;
use mls_view::Device;
use program::Ask;
use store::{Page, PageRequest, all_pages};

use crate::keys::{Contents, contents};
use crate::{Asks, Keys};

pub(crate) async fn every<H: Device, A: Ask<Reply: Page> + 'static>(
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
pub async fn names<H: Device>(host: &H, mailbox: MailboxId) -> Result<Vec<Appeared>, Error> {
    let rows = every(host, |page| ask::Names { mailbox, page }).await?;
    Ok(rows.into_iter().filter_map(|row| row.read()).collect())
}

/// The apps that may mail from an address, with the words a person approved for each.
pub async fn apps<H: Device>(host: &H, mailbox: MailboxId) -> Result<Vec<App>, Error> {
    let rows = every(host, |page| ask::Apps { mailbox, page }).await?;
    Ok(rows.into_iter().filter_map(|row| row.read()).collect())
}

pub async fn carriers<H: Device>(host: &H) -> Result<Vec<Carrier>, Error> {
    let rows = every(host, |page| ask::Carriers { page }).await?;
    Ok(rows.into_iter().filter_map(|row| row.read()).collect())
}

/// The number the network keeps a letter under, by the id it was sealed with: none where it has none.
pub async fn kept_as<H: Device>(
    host: &H,
    mailbox: MailboxId,
    id: [u8; ID],
) -> Result<Option<MailId>, Error> {
    host.query(ask::KeptAs { mailbox, id }).await
}

/// A thread and its mails, oldest first, with the content keys of those under its mailbox's key.
#[derive(Clone, Debug, PartialEq)]
pub struct Held {
    pub thread: Thread,
    pub mails: Vec<Mail>,
    pub contents: Contents,
}

impl Held {
    /// The mail an answer answers: the newest that came, else the newest that went.
    pub fn answered(&self) -> Option<&Mail> {
        let mut came = self.mails.iter().rev().filter(|mail| mail.way == Way::In);
        came.next().or(self.mails.last())
    }
}

pub async fn thread<H: Device, A: Asks>(
    host: &H,
    keys: &Keys<A>,
    thread: ThreadId,
    reader: u64,
) -> Result<Option<Held>, Error> {
    let row = host.query(ask::Thread { thread, reader }).await?;
    let Some(row) = row.and_then(|row| row.read()) else {
        return Ok(None);
    };
    let mails = every(host, |page| ask::Mails { thread, page }).await?;
    let mails: Vec<Mail> = mails.into_iter().filter_map(|mail| mail.read()).collect();
    let sealed = mails.iter().map(|mail| &mail.sealed);
    let contents = contents(keys, row.home(), sealed).await;
    Ok(Some(Held {
        thread: row,
        mails,
        contents,
    }))
}
