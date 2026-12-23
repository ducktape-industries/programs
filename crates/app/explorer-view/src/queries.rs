//! Typed reads of the system programs: accounts (identity), validators (valset), programs
//! (programs), and what each account did (activity), a page at a time. The window's blocks and their
//! transactions are the host's (`load.rs`).
use view::host::Page;
use view::prelude::*;

use crate::state::{Accounts, Network, Used};

pub(crate) async fn accounts(host: Host) -> Result<Accounts, Error> {
    let list = host
        .query_all(|after| identity_contract::ask::List {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let (list, hidden) = list
        .into_iter()
        .partition(identity_contract::view::account_listed);
    Ok(Accounts { list, hidden })
}

pub(crate) async fn validators(host: Host) -> Result<Vec<Vec<u8>>, Error> {
    host.query(valset_contract::ask::Validators).await
}

pub(crate) async fn network(host: Host) -> Result<Network, Error> {
    let (height, programs, views) = host.query(programs_contract::ask::Roster).await?;
    let hooks = host.query(programs_contract::ask::Hooks(height)).await?;
    let roles = host.query(programs_contract::ask::Roles).await?;
    let mut changes = host
        .query_all(|after| programs_contract::ask::Scheduled {
            page: programs_contract::PageRequest {
                after,
                ..programs_contract::PageRequest::every()
            },
        })
        .await?;
    changes.retain(|change| change.height > height);
    let sources = host.query(programs_contract::ask::Sources).await;
    let sources = sources.map(|(_, built)| built).unwrap_or_default();
    Ok(Network {
        programs,
        views,
        changes,
        hooks,
        roles: Some(roles),
        sources,
    })
}

pub(crate) async fn used(host: Host) -> Result<Used, Error> {
    let list = host
        .query_all(|after| activity_contract::ask::Used {
            page: activity_contract::PageRequest {
                after,
                ..activity_contract::PageRequest::every()
            },
        })
        .await?;
    Ok(Used { list })
}

// A page of what an account did, newest first: one page holds the phone's Activity rows
// (`load::ACTED`), and an unbounded ask is every frame the account acted in at once.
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

pub(crate) fn newest_days(account: u64, count: u64) -> activity_contract::ask::Days {
    activity_contract::ask::Days {
        account,
        page: activity_contract::PageRequest::resume(None, count),
    }
}
