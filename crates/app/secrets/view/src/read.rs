//! What the view reads, as plain rows it draws: a page of the account's secrets and of those others
//! let it read.
use secrets_contract::{PageRequest, RefRow, ask};
use view::host::Page;
use view::prelude::*;

pub(crate) const PAGE: u64 = 50;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Listed {
    pub(crate) owner: u64,
    pub(crate) name: String,
    pub(crate) label: String,
}

fn row(row: RefRow) -> Listed {
    Listed {
        owner: row.owner,
        name: row.name,
        label: row.secret.label,
    }
}

pub(crate) async fn listed(
    host: Host,
    owner: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<Listed>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let refs = host.query(ask::Refs { owner, page }).await?;
    Ok((refs.items.into_iter().map(row).collect(), refs.next))
}

pub(crate) async fn shared(
    host: Host,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<Listed>, Error> {
    let page = PageRequest::resume(after, PAGE);
    let shared = host.query(ask::Shared { account, page }).await?;
    Ok((shared.items.into_iter().map(row).collect(), shared.next))
}
