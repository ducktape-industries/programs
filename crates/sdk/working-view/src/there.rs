//! Who is at what each link names, as harness's `StandingAt` says it, a question for each link: the
//! node works a question's answer out whole again whichever of its links moved, and the agents at one
//! link move with no other's.
use std::collections::BTreeMap;

use futures::future::try_join_all;
use harness_contract::BoundConversation;
use view::prelude::*;

/// The open conversations at each link asked about.
pub type There = BTreeMap<String, Vec<BoundConversation>>;

pub async fn there(host: Host, links: impl IntoIterator<Item = String>) -> Result<There, Error> {
    let each = links.into_iter().map(|link| at_one(host.clone(), link));
    Ok(try_join_all(each).await?.into_iter().collect())
}

async fn at_one(host: Host, link: String) -> Result<(String, Vec<BoundConversation>), Error> {
    let rows = host.query_all(|page| harness_contract::ask::StandingAt {
        links: vec![link.clone()],
        page,
    });
    let there = rows.await?.into_iter().map(|(_, row)| row).collect();
    Ok((link, there))
}
