//! Before genesis: the network's name, where members reach this node, the programs it runs, the
//! founder's key for it, and the founding itself.

use abi::founding::{Choice, Found, Founded, InputKind, Reply, Start};
use identity_contract::{Founder, Genesis};

use super::call;
use super::pack::FOUNDED;
use crate::port::{Port, Refused};

const IDENTITY: &str = "identity";
const ELSEWHERE: &str = "elsewhere";

async fn text(port: &impl Port, title: &str, caption: &str) -> Result<String, Refused> {
    loop {
        let kind = InputKind::Text {
            default: String::new(),
        };
        let Reply::Text(written) = call::ask(port, title, caption, kind).await? else {
            return Err(format!("{title}: the answer was not text"));
        };
        let written = written.trim();
        if !written.is_empty() {
            return Ok(written.to_owned());
        }
    }
}

async fn chosen(
    port: &impl Port,
    (title, caption): (&str, &str),
    choices: Vec<Choice>,
    many: bool,
) -> Result<Vec<String>, Refused> {
    let kind = InputKind::Choose { choices, many };
    match call::ask(port, title, caption, kind).await? {
        Reply::Chosen(ids) => Ok(ids),
        _ => Err(format!("{title}: the answer was not a choice")),
    }
}

fn choice(id: &str, title: &str, caption: &str, chosen: bool) -> Choice {
    Choice {
        id: id.to_owned(),
        title: title.to_owned(),
        caption: caption.to_owned(),
        chosen,
    }
}

async fn halo(port: &impl Port, start: &Start) -> Result<String, Refused> {
    let mut choices: Vec<Choice> = start
        .halo
        .iter()
        .enumerate()
        .map(|(nth, address)| choice(address, address, "", nth == 0))
        .collect();
    choices.push(choice(
        ELSEWHERE,
        "Somewhere else",
        "Type the address",
        false,
    ));
    let where_ = (
        "Where members reach this node",
        "The address other nodes dial",
    );
    let picked = chosen(port, where_, choices, false).await?;
    match picked.first().map(String::as_str) {
        Some(ELSEWHERE) | None => text(port, "This node's address", "host:port").await,
        Some(address) => Ok(address.to_owned()),
    }
}

fn needs(id: &str) -> &'static [&'static str] {
    let offer = FOUNDED.iter().find(|offer| offer.id == id);
    offer.map_or(&[], |offer| offer.needs)
}

pub(super) fn fixed() -> Vec<&'static str> {
    let required = FOUNDED.iter().filter(|offer| {
        let roles = offer.roles.iter();
        roles
            .copied()
            .any(|role| abi::role::REQUIRED.contains(&role))
    });
    let mut fixed: Vec<&'static str> = required.map(|offer| offer.id).collect();
    let mut at = 0;
    while let Some(id) = fixed.get(at).copied() {
        at += 1;
        for need in needs(id) {
            if !fixed.contains(need) {
                fixed.push(need);
            }
        }
    }
    fixed
}

pub(super) fn left_in(offered: &[&'static str], chosen: &[String]) -> Vec<&'static str> {
    let offered = offered.iter().copied();
    let mut left: Vec<&'static str> = offered
        .clone()
        .filter(|id| chosen.iter().any(|chosen| chosen == id))
        .collect();
    let offered: Vec<&'static str> = offered.collect();
    loop {
        let lacking = |id: &&'static str| {
            let lacked = |need: &&str| offered.contains(need) & !left.contains(need);
            needs(id).iter().any(lacked)
        };
        let dropped: Vec<&'static str> = left.iter().copied().filter(lacking).collect();
        if dropped.is_empty() {
            return left;
        }
        left.retain(|id| !dropped.contains(id));
    }
}

async fn picked(port: &impl Port) -> Result<Vec<String>, Refused> {
    let fixed = fixed();
    let offered: Vec<&'static str> = FOUNDED
        .iter()
        .map(|offer| offer.id)
        .filter(|id| !fixed.contains(id))
        .collect();
    let mut left = offered.clone();
    let mut caption = "What this network runs; leave out what it should not";
    loop {
        let choices = FOUNDED
            .iter()
            .filter(|offer| offered.contains(&offer.id))
            .map(|offer| {
                choice(
                    offer.id,
                    offer.title,
                    offer.summary,
                    left.contains(&offer.id),
                )
            })
            .collect();
        let chosen = chosen(port, ("Programs", caption), choices, true).await?;
        let kept = left_in(&offered, &chosen);
        let settled = offered
            .iter()
            .all(|id| chosen.iter().any(|chosen| chosen == id) == kept.contains(id));
        if settled {
            return Ok(kept.into_iter().map(str::to_owned).collect());
        }
        left = kept;
        caption = "What needs a program you left out is left out with it";
    }
}

fn identity_params(founder: &[u8]) -> Vec<u8> {
    let genesis = Genesis {
        founder: Some(Founder {
            scheme: abi::Scheme::Ed25519,
            key: founder.to_vec(),
        }),
    };
    abi::encode(&genesis)
}

pub async fn found(port: &impl Port, start: &Start) -> Result<Founded, Refused> {
    let found = named(port, start).await?;
    let genesis = call::genesis(port, found.clone()).await?;
    Ok(Founded { found, genesis })
}

async fn named(port: &impl Port, start: &Start) -> Result<Found, Refused> {
    let network = text(
        port,
        "Name your network",
        "Lowercase letters, digits and dashes",
    )
    .await?;
    let halo = halo(port, start).await?;
    let picked = picked(port).await?;
    let key = call::founder_key(port, &network).await?;
    let params = vec![(IDENTITY.to_owned(), identity_params(&key.founder))];
    Ok(Found {
        network,
        founded: key.founded,
        founder: key.founder,
        halo,
        picked,
        params,
    })
}
