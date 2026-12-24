//! Who stands in the village and where each may be found, read from public queries alone.
use harness_contract::{SessionStatus, SessionsOf};
use identity_contract::Sort;
use view::Host;
use view::prelude::Error;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub account: u64,
    pub name: String,
}

/// An open conversation bound to a place: its number and the place's key.
pub type Bound = (u64, String);

pub async fn agents(host: Host) -> Result<Vec<Agent>, Error> {
    let run = host
        .query_all(|after| harness_contract::ask::Agents {
            page: identity_contract::PageRequest {
                after,
                ..identity_contract::PageRequest::every()
            },
        })
        .await?;
    let names = view::accounts::named(&host, run).await?;
    let mut agents: Vec<Agent> = names
        .faces()
        .filter(|face| face.number != 0 && !face.revoked)
        .filter(|face| Sort::of(&face.kind) == Sort::Agent)
        .map(|face| Agent {
            account: face.number,
            name: face.name.clone(),
        })
        .collect();
    agents.sort_by_key(|agent| agent.account);
    Ok(agents)
}

pub async fn bound(
    host: Host,
    agent: u64,
    most: usize,
    leads: impl Fn(&str) -> bool,
) -> Result<Vec<Bound>, Error> {
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let page = host
            .query(harness_contract::ask::SessionRows {
                of: SessionsOf::Listed {
                    agent,
                    status: SessionStatus::Live,
                },
                page: harness_contract::PageRequest::resume(after, store::LISTED),
            })
            .await?;
        let open = page.items.into_iter().map(|row| row.session.row);
        let open = open.filter(|row| leads(&row.place));
        found.extend(open.map(|row| (row.id, row.place)));
        after = page.next;
        if found.len() >= most {
            found.truncate(most);
            return Ok(found);
        }
        if after.is_none() {
            return Ok(found);
        }
    }
}
