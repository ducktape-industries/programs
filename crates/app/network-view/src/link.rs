//! The network's short link: whether it opens the network from anywhere, the servers it is looked up at
//! there, and the vote that has them keep the network or forget it (README).
use abi::carrier::valset::FOUND_BY_LINK;
use abi::role;
use futures::future::try_join_all;
use halo_contract::{Coordinator, Op};
use valset_contract::Motion;
use view::prelude::*;

use crate::votes::{Line, What, of_a_role};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub state: State,
    /// Each server's address: those the network chose, else those a vote would choose.
    pub servers: Vec<String>,
    pub turn: Option<Motion>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    On,
    /// Chosen, and no server has taken the network from a validator yet.
    NotTaken,
    Off,
    NoServer,
}

async fn is_taken(host: &Host) -> Result<bool, Error> {
    let validators = host.query(valset_contract::ask::Validators).await?;
    let said = validators.into_iter().map(|key| {
        let asked = valset_contract::ask::Speaks { key };
        host.query(asked)
    });
    let said = try_join_all(said).await?;
    Ok(said.iter().flatten().any(|word| word == FOUND_BY_LINK))
}

fn addresses<'a>(servers: impl IntoIterator<Item = &'a Coordinator>) -> Vec<String> {
    servers
        .into_iter()
        .map(|server| server.at.clone())
        .collect()
}

fn turned(through: Vec<Vec<u8>>) -> Motion {
    let op = Op::OpenByLink { through };
    of_a_role(role::HALO, abi::encode(&op)).motion()
}

/// None where halo is from before a network chose to be found.
pub async fn read(host: Host) -> Result<Option<Link>, Error> {
    let chosen = host.query_where_known(halo_contract::ask::OpensByLink);
    let Some(chosen) = chosen.await? else {
        return Ok(None);
    };
    let listed = host.query(halo_contract::ask::Coordinators).await?.list;
    if listed.is_empty() {
        return Ok(Some(Link {
            state: State::NoServer,
            servers: Vec::new(),
            turn: None,
        }));
    }
    if chosen.is_empty() {
        let keys = listed.iter().map(|server| server.key.clone());
        return Ok(Some(Link {
            state: State::Off,
            servers: addresses(&listed),
            turn: Some(turned(keys.collect())),
        }));
    }
    let state = match is_taken(&host).await? {
        true => State::On,
        false => State::NotTaken,
    };
    let is_chosen = |server: &&Coordinator| chosen.contains(&server.key);
    Ok(Some(Link {
        state,
        servers: addresses(listed.iter().filter(is_chosen)),
        turn: Some(turned(Vec::new())),
    }))
}

/// What a vote for `through` does, in the words this setting is agreed to with.
pub async fn said(host: &Host, through: &[Vec<u8>]) -> Line {
    if through.is_empty() {
        return Line::of(What::Setting, say!(short_link_off), "");
    }
    let listed = host.query(halo_contract::ask::Coordinators).await;
    let listed = listed.map(|coordinators| coordinators.list);
    let listed = listed.unwrap_or_default();
    let named = through.iter().map(|key| {
        let server = listed.iter().find(|server| server.key == *key);
        server.map_or_else(
            || design::short_hex(&abi::hex(key)),
            |server| server.at.clone(),
        )
    });
    let servers: Vec<String> = named.collect();
    let agreed_to = design::agreed_to_with_a_short_link(&servers).join(" ");
    Line::of(What::Setting, say!(short_link_on), agreed_to)
}
