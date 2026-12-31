//! The network's own link: the vote that starts the network has every coordinator it lists keep how it
//! is found by that link. Where the pack's page finds it too, the founder names that page for links
//! to a single thing. A network that started before keeps its own choices.

use abi::role;
use halo_contract::{self as halo, Coordinator};
use profile_contract as profile;

use super::call::{self, Batch};
use super::network::{self, HALO, Vote};
use super::pack::PublicLinks;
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

pub async fn set_page(
    port: &impl Port,
    links: Option<PublicLinks>,
    through: &[Coordinator],
    batch: &mut Batch,
) -> Result<(), Refused> {
    let Some(links) = links else {
        return Ok(());
    };
    let reachable = through.iter().any(|server| server.key == links.through);
    if !reachable {
        return Ok(());
    }
    if super::entry(port, profile::PROGRAM).await?.is_none() {
        return Ok(());
    }
    let kinds = call::asked(port, profile::PROGRAM, profile::ask::Kinds).await?;
    let name = profile::LINKS.to_owned();
    let takes_links = kinds.contains(&(name.clone(), profile::Kind::Text));
    if !takes_links {
        return Ok(());
    }
    let asked = profile::ask::Entries {
        names: vec![name.clone()],
    };
    let entries = call::asked(port, profile::PROGRAM, asked).await?;
    if matches!(entries.as_slice(), [(key, None)] if *key == name) {
        let value = profile::Value::Text(links.page.to_owned());
        batch.add(profile::PROGRAM, &profile::Op::Set { name, value });
    }
    Ok(())
}
