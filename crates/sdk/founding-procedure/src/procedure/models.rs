//! The team's model: a model account sealed to the node that runs model when the network has none,
//! the models its providers list, and the one the founder picks, newest of its family first.

use abi::founding::{Choice, InputKind, Reply};
use identity_contract::PageRequest;

use super::call;
use crate::port::{Port, Refused};

const MODEL: &str = "model";
const HARNESS: &str = "harness";
const AWAITS: &str = "awaits";
const PAGE: u64 = 100;

/// A model a provider lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offered {
    pub provider: String,
    pub id: String,
    pub name: String,
}

/// A model account by its provider and name.
struct Added {
    provider: String,
    name: String,
}

pub async fn team_model(port: &impl Port, node: &[u8]) -> Result<Offered, Refused> {
    let mut providers = ready(port, node, None).await?;
    if providers.is_empty() {
        let added = connect(port, node).await?;
        providers = ready(port, node, Some(&added)).await?;
    }
    let mut offered = Vec::new();
    for provider in &providers {
        offered.extend(listed(port, provider).await?);
    }
    pick(port, offered).await
}

async fn accounts(port: &impl Port) -> Result<(u64, Vec<model::Account>), Refused> {
    let mut first = None;
    let mut accounts = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let held = call::asked(port, MODEL, model::ask::Accounts { page }).await?;
        let height = *first.get_or_insert(held.height);
        accounts.extend(held.items.into_iter().map(|held| held.account));
        match held.next {
            Some(next) => after = Some(next),
            None => return Ok((height, accounts)),
        }
    }
}

async fn ready(
    port: &impl Port,
    node: &[u8],
    added: Option<&Added>,
) -> Result<Vec<String>, Refused> {
    loop {
        let (height, accounts) = accounts(port).await?;
        let waits = |account: &model::Account| {
            let said = !matches!(account.state, model::State::Waiting);
            (account.node == node) & !said
        };
        if accounts.iter().any(waits) {
            call::written(port, MODEL, height).await?;
            continue;
        }
        if let Some(added) = added {
            let held = accounts.iter().find(|account| {
                (account.provider == added.provider) & (account.name == added.name)
            });
            match held.map(|account| &account.state) {
                Some(model::State::Ready) => {}
                Some(model::State::Failed(why) | model::State::Lapsed(why)) => {
                    return Err(format!(
                        "The model account {} cannot be used: {why}",
                        added.name
                    ));
                }
                _ => {
                    return Err(format!(
                        "model holds no account {} of {}",
                        added.name, added.provider
                    ));
                }
            }
        }
        let mut providers: Vec<String> = Vec::new();
        for account in accounts {
            let ready = matches!(account.state, model::State::Ready);
            if ready & !providers.contains(&account.provider) {
                providers.push(account.provider);
            }
        }
        return Ok(providers);
    }
}

fn kind(kind: &str) -> Result<model::Kind, Refused> {
    match kind {
        "none" => Ok(model::Kind::None),
        "key" => Ok(model::Kind::Key),
        "grant" => Ok(model::Kind::Grant),
        other => Err(format!(
            "The model account's kind {other} is none model takes."
        )),
    }
}

async fn connect(port: &impl Port, node: &[u8]) -> Result<Added, Refused> {
    let asked = InputKind::ModelAccount {
        node: node.to_vec(),
    };
    let caption = "The account your team's agents think with, held by this node";
    let Reply::ModelAccount(account) = call::ask(port, "Model account", caption, asked).await?
    else {
        return Err("Model account: the answer was not a model account".to_owned());
    };
    let added = Added {
        provider: account.provider,
        name: account.name.clone(),
    };
    let add = model::Op::Add {
        node: node.to_vec(),
        name: account.name,
        base: account.base,
        kind: kind(&account.kind)?,
        sealed: account.sealed,
    };
    call::send(port, MODEL, &add).await?;
    Ok(added)
}

async fn listed(port: &impl Port, provider: &str) -> Result<Vec<Offered>, Refused> {
    let (asked_at, _) = provider_models(port, provider).await?;
    let list = harness::Op::ListModels {
        provider: provider.to_owned(),
    };
    call::send(port, HARNESS, &list).await?;
    loop {
        let (height, offered) = provider_models(port, provider).await?;
        if !offered.is_empty() {
            return Ok(offered);
        }
        if !listing(port, asked_at).await? {
            let (_, offered) = provider_models(port, provider).await?;
            return match offered.is_empty() {
                true => Err(format!("The provider {provider} listed no models.")),
                false => Ok(offered),
            };
        }
        call::written(port, AWAITS, height).await?;
    }
}

async fn provider_models(port: &impl Port, provider: &str) -> Result<(u64, Vec<Offered>), Refused> {
    let mut first = None;
    let mut offered = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let asked = harness::ask::ProviderModels {
            provider: provider.to_owned(),
            page,
        };
        let models = call::asked(port, HARNESS, asked).await?;
        let height = *first.get_or_insert(models.height);
        offered.extend(models.items.into_iter().map(|model| Offered {
            provider: model.provider,
            id: model.id,
            name: model.name,
        }));
        match models.next {
            Some(next) => after = Some(next),
            None => return Ok((height, offered)),
        }
    }
}

async fn listing(port: &impl Port, since: u64) -> Result<bool, Refused> {
    let mut after = None;
    loop {
        let owed = awaits_contract::Query::Owed {
            target: MODEL.to_owned(),
            after,
            limit: PAGE as u32,
        };
        let reply: awaits_contract::Reply = call::query(port, AWAITS, &owed).await?;
        let awaits_contract::Reply::Tickets(tickets) = reply else {
            return Err("awaits answered another question than Owed".to_owned());
        };
        let ours =
            |row: &awaits_contract::TicketRow| (row.caller == HARNESS) & (row.opened >= since);
        if tickets.iter().any(ours) {
            return Ok(true);
        }
        match tickets.last() {
            Some(last) if tickets.len() as u64 == PAGE => after = Some(last.ticket),
            _ => return Ok(false),
        }
    }
}

async fn pick(port: &impl Port, offered: Vec<Offered>) -> Result<Offered, Refused> {
    if offered.is_empty() {
        return Err("No provider of your model accounts lists a model.".to_owned());
    }
    let first = newest(&offered).first().copied().unwrap_or_default();
    let choices = (offered.iter().enumerate())
        .map(|(nth, model)| Choice {
            id: nth.to_string(),
            title: model.name.clone(),
            caption: model.provider.clone(),
            chosen: nth == first,
        })
        .collect();
    let kind = InputKind::Choose {
        choices,
        many: false,
    };
    let caption = "The model your team's agents think with";
    let Reply::Chosen(chosen) = call::ask(port, "Your team's model", caption, kind).await? else {
        return Err("Your team's model: the answer was not a choice".to_owned());
    };
    let nth = chosen.first().and_then(|nth| nth.parse::<usize>().ok());
    nth.and_then(|nth| offered.get(nth).cloned())
        .ok_or_else(|| "Your team's model: none of the models offered was chosen".to_owned())
}

pub fn newest(models: &[Offered]) -> Vec<usize> {
    let mut held: Vec<(&str, &str, Vec<u64>, usize)> = Vec::new();
    for (nth, model) in models.iter().enumerate() {
        let (family, version) = versioned(&model.name);
        let kin = held
            .iter_mut()
            .find(|(provider, kin, ..)| *provider == model.provider.as_str() && *kin == family);
        match kin {
            Some(kin) if version > kin.2 => {
                kin.2 = version;
                kin.3 = nth;
            }
            Some(_) => {}
            None => held.push((&model.provider, family, version, nth)),
        }
    }
    held.into_iter().map(|(.., nth)| nth).collect()
}

fn versioned(name: &str) -> (&str, Vec<u64>) {
    let Some((family, last)) = name.trim().rsplit_once(' ') else {
        return (name, Vec::new());
    };
    let version: Option<Vec<u64>> = last.split('.').map(|part| part.parse().ok()).collect();
    match version {
        Some(version) => (family, version),
        None => (name, Vec::new()),
    }
}
