//! What the view asks the network: the addresses the reader may see and may add one at, and a page of
//! a mailbox's threads.
use email_contract::{Mailbox, MailboxId, PageRequest, Thread, ask};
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
