//! Who stands in the village and where each may be found, read from public queries alone.
use std::cmp::Reverse;
use std::collections::BTreeSet;

use view::Host;
use view::prelude::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub account: u64,
    pub name: String,
}

/// An open conversation bound to a place: its number and the place's key.
pub type Bound = (u64, String);

fn page(after: Option<Vec<u8>>) -> identity_contract::PageRequest {
    identity_contract::PageRequest {
        after,
        ..identity_contract::PageRequest::every()
    }
}

pub async fn agents(host: Host) -> Result<Vec<Agent>, Error> {
    let run: BTreeSet<u64> = host
        .query_all(|after| harness_contract::ask::Agents { page: page(after) })
        .await?
        .into_iter()
        .collect();
    let accounts = host
        .query_all(|after| identity_contract::ask::List { page: page(after) })
        .await?;
    let mut agents: Vec<Agent> = accounts
        .into_iter()
        .filter(|account| account.number != 0 && run.contains(&account.number))
        .filter(identity_contract::view::account_listed)
        .filter(|account| is_agent(&account.control))
        .map(|account| Agent {
            account: account.number,
            name: account.card.name,
        })
        .collect();
    agents.sort_by_key(|agent| agent.account);
    Ok(agents)
}

fn is_agent(control: &identity_contract::Control) -> bool {
    matches!(
        control,
        identity_contract::Control::Program {
            category: identity_contract::Category::Agent,
            ..
        }
    )
}

pub async fn bound(host: Host, agent: u64) -> Result<Vec<Bound>, Error> {
    let mut open = host
        .query_all(|after| harness_contract::ask::Bound {
            agent,
            page: page(after),
        })
        .await?;
    open.retain(|row| !row.closed);
    open.sort_by_key(|row| Reverse((row.last_height, row.id)));
    Ok(open.into_iter().map(|row| (row.id, row.place)).collect())
}
