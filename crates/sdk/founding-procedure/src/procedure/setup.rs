//! Before genesis: the network's name, where members reach this node, the founder's name and key,
//! and the founding itself, of every program and view the pack founds.

use abi::founding::{Choice, Found, Founded, InputKind, Reply, Start};
use identity_contract::{Founder, Founding, Genesis};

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
    let title = "Where members reach this node";
    let caption = "The address other nodes dial";
    let kind = InputKind::Choose {
        choices,
        many: false,
    };
    let Reply::Chosen(picked) = call::ask(port, title, caption, kind).await? else {
        return Err(format!("{title}: the answer was not a choice"));
    };
    match picked.first().map(String::as_str) {
        Some(ELSEWHERE) | None => text(port, "This node's address", "host:port").await,
        Some(address) => Ok(address.to_owned()),
    }
}

fn identity_params(founder: &[u8], name: String) -> Vec<u8> {
    let founder = Founder {
        scheme: abi::Scheme::Ed25519,
        key: founder.to_vec(),
    };
    let genesis = Genesis {
        founder: Founding::Named { founder, name },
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
    let name = text(port, "Your name", "How others on this network see you").await?;
    let key = call::founder_key(port, &network).await?;
    let params = vec![(IDENTITY.to_owned(), identity_params(&key.founder, name))];
    Ok(Found {
        network,
        founded: key.founded,
        founder: key.founder,
        halo,
        picked: FOUNDED.iter().map(|id| (*id).to_owned()).collect(),
        params,
    })
}
