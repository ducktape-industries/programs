//! What the view asks the network: the addresses the reader reads and, for an owner of the network,
//! every one, the domains they may add one at, the addresses that appeared under an ending, a page of
//! a list's threads with what opens their newest mails, and how many of them are new.
use std::collections::{BTreeMap, BTreeSet};

use email_contract::{ASKED, Appeared, Mailbox, MailboxId, PageRequest, Thread, ask};
use email_sealed::{Contents, Keys};
use futures::future::{join_all, try_join_all};
use ownership_role::ask::GroupWith;
use ownership_role::{WhichGroup, lists_any};
use view::host::Page;
use view::prelude::*;

use crate::route::Listed;

const PAGE: u64 = 30;

/// A thread, and the content key of its newest mail where that is under its address's key at the role
/// `encryption`.
#[derive(Clone, PartialEq)]
pub(crate) struct Row {
    pub(crate) thread: Thread,
    pub(crate) contents: Contents,
}

pub(crate) async fn addresses(host: Host, me: u64) -> Result<Vec<Mailbox>, Error> {
    email_sealed::mailboxes(&host, Some(me)).await
}

/// Every address of the network, for one who owns it: nobody else is shown them.
pub(crate) async fn every_address(host: Host, me: u64) -> Result<Option<Vec<Mailbox>>, Error> {
    let owners = host.query(GroupWith::listing(WhichGroup::Owners, me));
    match lists_any(owners.await?) {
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
    let addresses = addresses.into_iter();
    let asked = addresses.map(|address| host.query(ask::AtAddress { address }));
    let found = try_join_all(asked).await?.into_iter().flatten();
    Ok(found.filter_map(|mailbox| mailbox.read()).collect())
}

/// How many threads of each of these mailboxes a reader has still to see.
pub(crate) async fn unread(
    host: Host,
    reader: u64,
    mailboxes: Vec<MailboxId>,
) -> Result<BTreeMap<MailboxId, u64>, Error> {
    let asked = mailboxes.chunks(ASKED).map(|some| {
        let mailboxes = some.to_vec();
        host.query(ask::Unread { reader, mailboxes })
    });
    let counts = try_join_all(asked).await?;
    let counted = mailboxes.chunks(ASKED).zip(counts);
    let counted = counted.flat_map(|(some, counts)| some.iter().copied().zip(counts));
    Ok(counted.collect())
}

pub(crate) async fn names(
    host: Host,
    ending: MailboxId,
    after: Option<Vec<u8>>,
) -> Result<Page<Appeared>, Error> {
    let (mailbox, page) = (ending, PageRequest::resume(after, PAGE));
    let names = host.query(ask::Names { mailbox, page }).await?;
    let rows = names.items.into_iter().filter_map(|row| row.read());
    Ok((rows.collect(), names.next))
}

pub(crate) async fn threads(
    host: Host,
    (listed, reader): (Listed, u64),
    after: Option<Vec<u8>>,
) -> Result<Page<Row>, Error> {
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
    let next = threads.next;
    let threads = threads.items.into_iter().filter_map(|row| row.read());
    Ok((opened(&host, threads.collect()).await, next))
}

async fn opened(host: &Host, threads: Vec<Thread>) -> Vec<Row> {
    let homes: BTreeSet<MailboxId> = threads.iter().map(Thread::home).collect();
    let keys = Keys(host.clone());
    let of_each = homes.into_iter().map(|home| {
        let of_it = threads.iter().filter(move |thread| thread.home() == home);
        let newest = of_it.map(|thread| &thread.newest.sealed);
        let keys = &keys;
        async move { (home, email_sealed::contents(keys, home, newest).await) }
    });
    let of_each: BTreeMap<MailboxId, Contents> = join_all(of_each).await.into_iter().collect();
    let row = |thread: Thread| {
        let id = thread.newest.sealed.id;
        let key = of_each.get(&thread.home()).and_then(|keys| keys.get(&id));
        let contents = key.map(|key| (id, key.clone())).into_iter().collect();
        Row { thread, contents }
    };
    threads.into_iter().map(row).collect()
}
