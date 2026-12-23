//! The group that owns the network, the founder alone at first: the validators' vote names it to
//! ownership, which every program its owners manage asks.

use ownership_contract as ownership;
use valset_contract as valset;

use super::OWNERSHIP;
use super::call::{self, Batch};
use super::network::{self, Vote};
use crate::port::{Port, Refused};

const GROUP: &str = "Owners";

pub async fn name(
    port: &impl Port,
    founder: u64,
    batch: &mut Batch,
) -> Result<Option<Vote>, Refused> {
    let named = call::asked(port, OWNERSHIP, ownership::ask::Owners).await?;
    if named.is_some() {
        return Ok(None);
    }
    let create = ownership::Op::CreateGroup {
        name: GROUP.to_owned(),
        manager: ownership::Party::Account(founder),
        members: vec![founder],
    };
    let made = batch.add(OWNERSHIP, &create);
    let about = port
        .tongue()
        .say("name this network's owners", "네트워크 소유자 정하기");
    Ok(Some(network::voted_naming(batch, made, naming, about)))
}

fn naming(group: ownership::GroupId) -> valset::Motion {
    network::moved(abi::role::OWNERSHIP, &ownership::Op::NameOwners { group })
}
