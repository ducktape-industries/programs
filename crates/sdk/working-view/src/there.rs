//! Who is at what each link names, as `agents`' `Standing` says it, a question for each link: the
//! node works a question's answer out whole again whichever of its links moved, and the agents at one
//! link move with no other's.
use std::collections::BTreeMap;

use abi::open::Open;
use agents_trait::{Standing, Which};
use futures::future::try_join_all;
use view::prelude::*;

/// The open conversations at each link asked about.
pub type There = BTreeMap<String, Vec<Standing>>;

pub async fn there(host: Host, links: impl IntoIterator<Item = String>) -> Result<There, Error> {
    let each = links.into_iter().map(|link| at_one(host.clone(), link));
    Ok(try_join_all(each).await?.into_iter().collect())
}

async fn at_one(host: Host, link: String) -> Result<(String, Vec<Standing>), Error> {
    let of = Which::Link(link.clone());
    let rows = host.query_all(|page| agents_trait::ask::Standing {
        of: of.clone(),
        page,
    });
    Ok((link, rows.await?.iter().filter_map(Open::read).collect()))
}
