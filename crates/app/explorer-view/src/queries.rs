//! Typed reads of the system programs: accounts (identity), validators (valset), programs
//! (programs), and what each account did (activity), a page at a time. The window's blocks and their
//! transactions are the host's (`load.rs`).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::try_join_all;
use programs_contract::Holder;
use schedule_view::Held;
use view::host::Page;
use view::prelude::*;

use crate::state::{Changers, Network, Team};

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

/// Who holds and who changes each name that runs, is listed or changes, and the teams among them.
pub(crate) async fn changers(host: Host) -> Result<Changers, Error> {
    let roster = host.query(programs_contract::ask::Roster);
    let filled = host.query(programs_contract::ask::Filled);
    let changes = host.query_all(|page| programs_contract::ask::Scheduled { page });
    let ((_, programs, views), filled, changes) = futures::try_join!(roster, filled, changes)?;
    let roles = programs_contract::every_role(filled);
    let running = programs.into_iter().map(|entry| entry.program);
    let listed = views.into_iter().map(|view| view.name);
    let changing = changes.iter();
    let changing = changing.map(|pending| pending.change.program().to_owned());
    let names: BTreeSet<String> = running.chain(listed).chain(changing).collect();
    let (host, roles) = (&host, &roles);
    let asked = names.into_iter().map(|name| async move {
        let held = schedule_view::held(host, roles, &name).await?;
        Ok::<_, Error>((name, held))
    });
    let of: BTreeMap<String, Held> = try_join_all(asked).await?.into_iter().collect();
    let teams = teams(host, &of).await?;
    Ok(Changers { of, teams })
}

async fn teams(host: &Host, of: &BTreeMap<String, Held>) -> Result<BTreeMap<u64, Team>, Error> {
    let groups: BTreeSet<u64> = of
        .values()
        .filter_map(|held| match held.holder {
            Some(Holder::Group(group)) => Some(group),
            _ => None,
        })
        .collect();
    let asked = groups.into_iter().map(|id| async move {
        let group = host.query(ownership_contract::ask::Group { id });
        let members = host.query_all(|page| ownership_contract::ask::Members { group: id, page });
        let (group, members) = futures::try_join!(group, members)?;
        let team = |group: ownership_contract::Group| Team {
            name: group.name,
            members,
        };
        Ok::<_, Error>(group.map(|group| (id, team(group))))
    });
    let found = try_join_all(asked).await?;
    Ok(found.into_iter().flatten().collect())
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
