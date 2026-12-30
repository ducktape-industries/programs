//! Who stands in the village and where each may be found, read from public queries alone.
use abi::open::Open;
use agents_trait::{PageRequest, Which, Work};
use identity_role::{Known, Sort};
use messaging_trait::Address;
use view::Host;
use view::prelude::Error;

use crate::navigation::opens_to;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Agent {
    pub account: u64,
    pub name: String,
}

/// An open conversation held for a room: its number and the room, with its thread.
pub type Bound = (u64, Address);

pub async fn agents(host: Host) -> Result<Vec<Agent>, Error> {
    let agents = host
        .query_all(|page| identity_role::ask::Find {
            which: identity_role::Which::Of(Sort::Agent),
            page,
        })
        .await?;
    let agents = agents.iter().filter_map(Open::<Known>::read);
    let agents = agents.map(|known| Agent {
        account: known.number,
        name: known.name,
    });
    Ok(agents.collect())
}

/// The newest `most` of the rooms an agent's open conversations are held for that `me` may open.
pub async fn bound(host: Host, agent: u64, me: u64, most: usize) -> Result<Vec<Bound>, Error> {
    let rooms = host.seat(rooms_trait::NAME).await?;
    let mut found = Vec::new();
    let mut after = None;
    loop {
        let works = agents_trait::ask::At {
            which: Which::Of(agent),
            page: PageRequest::resume(after, store::LISTED),
        };
        let works = host.query(works).await?;
        let open = works.items.iter().filter_map(Open::<Work>::read);
        let open = open.filter_map(|work| Some((work.conversation, work.held_for?.at)));
        found.extend(open.filter(|(_, at)| opens_to(at, me, &rooms)));
        found.truncate(most);
        after = works.next.filter(|_| found.len() < most);
        if after.is_none() {
            return Ok(found);
        }
    }
}
