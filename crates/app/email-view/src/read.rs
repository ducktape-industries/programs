//! What the view asks the network: the addresses the reader reads and, for an owner of the network,
//! every one, the domains they may add one at, the addresses that appeared under an ending, a page of
//! a list's threads, and how many of them are new.
use std::collections::BTreeMap;

use email_contract::{ASKED, Mailbox, MailboxId, Name, PageRequest, Thread, ask};
use view::host::Page;
use view::prelude::*;

use crate::route::Listed;

const PAGE: u64 = 30;

pub(crate) async fn addresses(host: Host, me: u64) -> Result<Vec<Mailbox>, Error> {
    email_sealed::mailboxes(&host, Some(me)).await
}

/// Every address of the network, for one who owns it: nobody else is shown them.
pub(crate) async fn every_address(host: Host, me: u64) -> Result<Option<Vec<Mailbox>>, Error> {
    let Some(group) = host.query(ownership_contract::ask::Owners).await? else {
        return Ok(None);
    };
    let asked = ownership_contract::ask::InGroup { group, account: me };
    match host.query(asked).await? {
        true => email_sealed::mailboxes(&host, None).await.map(Some),
        false => Ok(None),
    }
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

/// The mailboxes of these addresses, without those no mailbox has.
pub(crate) async fn at(host: Host, addresses: Vec<String>) -> Result<Vec<Mailbox>, Error> {
    let mut found = Vec::new();
    for address in addresses {
        let at = host.query(ask::AtAddress { address }).await?;
        found.extend(at.and_then(|mailbox| mailbox.read()));
    }
    Ok(found)
}

/// How many threads of each of these mailboxes a reader has still to see.
pub(crate) async fn unread(
    host: Host,
    reader: u64,
    mailboxes: Vec<MailboxId>,
) -> Result<BTreeMap<MailboxId, u64>, Error> {
    let mut unread = BTreeMap::new();
    for some in mailboxes.chunks(ASKED) {
        let mailboxes = some.to_vec();
        let counts = host.query(ask::Unread { reader, mailboxes }).await?;
        unread.extend(some.iter().copied().zip(counts));
    }
    Ok(unread)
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
    (listed, reader): (Listed, u64),
    after: Option<Vec<u8>>,
) -> Result<Page<Thread>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let Listed { of, archived } = listed;
    let threads = match of {
        Some(mailbox) => {
            let of_one = ask::Threads {
                mailbox,
                archived,
                reader,
                page,
            };
            host.query(of_one).await?
        }
        None => {
            let of_all = ask::AllThreads {
                archived,
                reader,
                page,
            };
            host.query(of_all).await?
        }
    };
    let rows = threads.items.into_iter().filter_map(|row| row.read());
    Ok((rows.collect(), threads.next))
}
