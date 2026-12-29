//! Typed reads of the system programs: accounts (identity), validators (valset), programs
//! (programs), and what each account did (activity), a page at a time. The window's blocks and their
//! transactions are the host's (`load.rs`).
use view::host::Page;
use view::prelude::*;

use crate::state::Network;

pub(crate) async fn listed(
    host: Host,
    after: Option<Vec<u8>>,
) -> Result<Page<identity_contract::Account>, Error> {
    let page = identity_contract::PageRequest::resume(after, PAGE);
    let page = host.query(identity_contract::ask::List { page }).await?;
    let mut accounts = page.items;
    accounts.retain(|account| !account.revoked());
    Ok((accounts, page.next))
}

pub(crate) async fn validators(host: Host) -> Result<Vec<Vec<u8>>, Error> {
    host.query(valset_contract::ask::Validators).await
}

pub(crate) async fn network(host: Host) -> Result<Network, Error> {
    let (height, programs, views) = host.query(programs_contract::ask::Roster).await?;
    let hooks = host.query(programs_contract::ask::Hooks(height));
    let filled = host.query(programs_contract::ask::Filled);
    let changes = host.query_all(|page| programs_contract::ask::Scheduled { page });
    let (hooks, filled, changes) = futures::try_join!(hooks, filled, changes)?;
    Ok(Network {
        height,
        programs,
        views,
        changes,
        hooks,
        roles: Some(programs_contract::every_role(filled)),
    })
}

pub(crate) async fn built(host: Host) -> Result<Vec<programs_contract::Built>, Error> {
    let (_, built) = host.query(programs_contract::ask::Sources).await?;
    Ok(built)
}

pub(crate) const PAGE: u64 = 50;

/// The page of what account `account` did after `after`.
pub(crate) async fn acted(
    host: Host,
    account: u64,
    after: Option<Vec<u8>>,
) -> Result<Page<activity_contract::Frame>, Error> {
    let page = host
        .query(activity_contract::ask::Acted {
            account,
            page: activity_contract::PageRequest::resume(after, PAGE),
        })
        .await?;
    Ok((page.items, page.next))
}

pub(crate) async fn sent_to(
    host: Host,
    (account, program): (u64, String),
    after: Option<Vec<u8>>,
) -> Result<Page<activity_contract::Sent>, Error> {
    let page = host
        .query(activity_contract::ask::SentTo {
            account,
            program,
            page: activity_contract::PageRequest::resume(after, PAGE),
        })
        .await?;
    let sent = page.items.iter().filter_map(abi::open::Open::read);
    Ok((sent.collect(), page.next))
}

pub(crate) fn newest_days(account: u64, count: u64) -> activity_contract::ask::Days {
    activity_contract::ask::Days {
        account,
        page: activity_contract::PageRequest::resume(None, count),
    }
}
