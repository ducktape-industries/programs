//! What the view asks the network: the addresses the reader may see and may add one at, those that
//! appeared under an ending, and a page of a mailbox's threads.
use email_contract::{Mailbox, MailboxId, Name, PageRequest, Thread, ask};
use view::host::Page;
use view::prelude::*;

const PAGE: u64 = 30;

/// The addresses the reader sees: those they read, and for an owner of the network every one.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Addresses {
    pub(crate) owns: bool,
    pub(crate) mailboxes: Vec<Mailbox>,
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
    Ok(Addresses {
        owns,
        mailboxes: email_sealed::mailboxes(&host, reader).await?,
    })
}

pub(crate) async fn domains(host: Host) -> Result<Vec<String>, Error> {
    let carriers = email_sealed::carriers(&host).await?.into_iter();
    Ok(carriers.map(|carrier| carrier.domain).collect())
}

/// An address that appeared under an ending, which no list of addresses holds.
pub(crate) async fn named(host: Host, mailbox: MailboxId) -> Result<Option<Mailbox>, Error> {
    let found = host.query(ask::Mailbox { mailbox }).await?;
    let found = found.and_then(|mailbox| mailbox.read());
    Ok(found.filter(|mailbox| mailbox.home() != mailbox.id))
}

pub(crate) async fn names(
    host: Host,
    ending: MailboxId,
    after: Option<Vec<u8>>,
) -> Result<Page<Name>, Error> {
    let (mailbox, page) = (ending, PageRequest::resume(after, PAGE));
    let names = host.query(ask::Names { mailbox, page }).await?;
    let rows = names.items.into_iter().filter_map(|row| row.read());
    Ok((rows.collect(), names.next))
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
