//! Typed reads of whichever programs keep the accounts, the validators and what runs, by their roles,
//! and of what each account did (activity), a page at a time. The window's blocks and their
//! transactions are the host's (`load.rs`).
use std::collections::{BTreeMap, BTreeSet};

use futures::future::try_join_all;
use identity_role::{Known, Which as Whom};
use ownership_role::{WhichGroup, WhichMembers};
use programs_role::{Holder, Pending, Provenance, Section, Which};
use schedule_view::Held;
use validators_role::WhichComputers;
use view::host::Page;
use view::prelude::*;

use crate::state::{Changers, Network, Team};

pub(crate) async fn listed(host: Host, after: Option<Vec<u8>>) -> Result<Page<Known>, Error> {
    let which = Whom::Every;
    let page = identity_role::PageRequest::resume(after, PAGE);
    let listed = host.query(identity_role::ask::Find { which, page }).await?;
    let known = listed
        .accounts
        .items
        .iter()
        .filter_map(|known| known.read());
    let accounts = known.filter(|account| !account.revoked());
    Ok((accounts.collect(), listed.accounts.next))
}

pub(crate) async fn validators(host: Host) -> Result<Vec<Vec<u8>>, Error> {
    let of = WhichComputers::Validators;
    let computers = host.query_all(|page| validators_role::ask::Computers {
        of: of.clone(),
        page,
    });
    let computers = computers.await?;
    let computers = computers.iter().filter_map(|computer| computer.read());
    Ok(computers.map(|computer| computer.key).collect())
}

async fn waiting(host: &Host) -> Result<Vec<Pending>, Error> {
    let of = Which::Waiting;
    let courses = host.query_all_where_offered(|page| programs_role::ask::Changes { of, page });
    let courses = courses.await?.unwrap_or_default();
    let courses = courses.iter().filter_map(|course| course.read());
    Ok(courses.map(Pending::from).collect())
}

pub(crate) async fn network(host: Host) -> Result<Network, Error> {
    let roster = host.query(programs_role::ask::Roster);
    let filled = host.query(programs_role::ask::Filled);
    let ((height, programs, views), filled, changes) =
        futures::try_join!(roster, filled, waiting(&host))?;
    Ok(Network {
        height,
        programs,
        views,
        changes,
        roles: Some(programs_role::every_role(filled)),
    })
}

/// Who holds and who changes each name that runs, is listed or changes, the teams among them, and which
/// of the names hear every op.
pub(crate) async fn changers(host: Host) -> Result<Changers, Error> {
    let roster = host.query(programs_role::ask::Roster);
    let filled = host.query(programs_role::ask::Filled);
    let ((_, programs, views), filled, changes) =
        futures::try_join!(roster, filled, waiting(&host))?;
    let roles = programs_role::every_role(filled);
    let running = programs.into_iter().map(|entry| entry.program);
    let listed = views.into_iter().map(|view| view.name);
    let changing = changes.iter();
    let changing = changing.map(|pending| pending.change.program().to_owned());
    let names: BTreeSet<String> = running.chain(listed).chain(changing).collect();
    let names: Vec<String> = names.into_iter().collect();
    let (host, roles) = (&host, &roles);
    let read = schedule_view::all_of_each(host, &names).await?;
    let read = || names.iter().zip(&read);
    let hears_all = read().filter(|(_, read)| read.as_ref().is_some_and(|name| name.hears_all));
    let hooks = hears_all.map(|(name, _)| name.clone()).collect();
    let asked = read().map(|(name, read)| async move {
        let holder = read.as_ref().and_then(|name| name.holder.clone());
        let held = schedule_view::held_by(host, roles, name, holder).await?;
        Ok::<_, Error>((name.clone(), held))
    });
    let of: BTreeMap<String, Held> = try_join_all(asked).await?.into_iter().collect();
    let teams = teams(host, &of).await?;
    Ok(Changers { of, hooks, teams })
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
        let team = team(host, id).await?;
        Ok::<_, Error>(team.map(|team| (id, team)))
    });
    let found = try_join_all(asked).await?;
    Ok(found.into_iter().flatten().collect())
}

async fn team(host: &Host, id: u64) -> Result<Option<Team>, Error> {
    let (mut members, mut after) = (Vec::new(), None);
    loop {
        let page = ownership_role::PageRequest::resume(after, u64::MAX);
        let grouped = host.query(ownership_role::ask::GroupWith {
            of: WhichGroup::Number(id),
            members: WhichMembers::All(page),
        });
        let Some(grouped) = grouped.await?.and_then(|grouped| grouped.read()) else {
            return Ok(None);
        };
        members.extend(grouped.members.items);
        after = grouped.members.next;
        if after.is_none() {
            let name = grouped.name;
            return Ok(Some(Team { name, members }));
        }
    }
}

/// What the code of each program that runs says it was built from.
pub(crate) async fn built(host: Host) -> Result<BTreeMap<String, Provenance>, Error> {
    let carried = host.query_all(|page| programs_role::ask::Carries {
        programs: Vec::new(),
        sections: vec![::program::source::SECTION.to_owned()],
        page,
    });
    let carried = carried.await?.into_iter().map(|carried| {
        let source = carried.sections.into_iter().next();
        let source = source.unwrap_or(Section::Absent);
        (carried.program, Provenance::from(source))
    });
    Ok(carried.collect())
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
