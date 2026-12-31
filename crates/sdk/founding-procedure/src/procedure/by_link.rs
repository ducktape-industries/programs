//! The network's own link: the vote that starts the network has every coordinator it lists keep how it
//! is found by that link. A network that started before is found as its validators chose since.

use abi::role;
use halo_contract::{self as halo, Coordinator};

use super::call::{self, Batch};
use super::network::{self, HALO, Vote};
use crate::port::{Port, Refused};

/// Whom the network is found through: nobody where it lists none, and where its halo is from before a
/// network was found by its link.
pub async fn through(port: &impl Port, started_before: bool) -> Result<Vec<Coordinator>, Refused> {
    let chosen = call::asked_where_known(port, HALO, halo::ask::OpensByLink).await?;
    let Some(chosen) = chosen else {
        return Ok(Vec::new());
    };
    let mut servers = call::asked(port, HALO, halo::ask::Coordinators).await?.list;
    if started_before {
        servers.retain(|server| chosen.contains(&server.key));
    }
    Ok(servers)
}

pub fn open(through: &[Coordinator], batch: &mut Batch) -> Option<Vote> {
    if through.is_empty() {
        return None;
    }
    let keys = through.iter().map(|server| server.key.clone());
    let op = halo::Op::OpenByLink {
        through: keys.collect(),
    };
    let motion = network::moved(role::HALO, &op);
    let about = say!(open_it_from_anywhere).to_owned();
    Some(network::voted(batch, motion, about))
}
