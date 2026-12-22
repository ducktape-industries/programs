//! The team's model, chosen once the network runs: with no account in the pool the founder signs
//! one in by a way model's Ways lists, made by the model node, or leaves it for later and gets no
//! team; then picks a model its ready providers list, as model-wire names them (newest first).

use abi::founding::{Action, Choice, Input, InputKind, Reply};
use model::sign_in::{Answer, Begun, DRAWN, Given, Offered, SEALING};
use model::{Availability, PROGRAM, PageRequest, UsageCheck};
use model_wire::naming::{self, Model};

use super::call;
use crate::port::{Port, Refused};

const LATER: &str = "later";
pub(super) const WITHOUT_AGENTS: &str = "The network opens without agents. Add a model account in Models, then make agents in Agents, whenever you like.";

pub struct Selected {
    pub provider: String,
    pub id: String,
}

async fn availability(
    port: &impl Port,
    provider: &str,
    usage: UsageCheck,
) -> Result<Availability, Refused> {
    let ask = model::ask::Availability {
        usage,
        provider: provider.to_owned(),
    };
    call::asked(port, PROGRAM, ask).await
}

async fn pooled(port: &impl Port) -> Result<Vec<String>, Refused> {
    let mut providers: Vec<String> = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let held = call::asked(port, PROGRAM, model::ask::Status { page }).await?;
        for status in held.items {
            if !providers.contains(&status.account.provider) {
                providers.push(status.account.provider);
            }
        }
        match held.next {
            Some(next) => after = Some(next),
            None => return Ok(providers),
        }
    }
}

async fn text(port: &impl Port, input: Input) -> Result<String, Refused> {
    match call::answered(port, input).await? {
        Reply::Text(text) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        _ => Err("Answer the question to go on.".to_owned()),
    }
}

async fn ways(port: &impl Port) -> Result<Vec<Offered>, Refused> {
    let mut ways = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let listed = call::asked(port, PROGRAM, model::ask::Ways { page }).await?;
        ways.extend(listed.items);
        match listed.next {
            Some(next) => after = Some(next),
            None => return Ok(ways),
        }
    }
}

async fn given(port: &impl Port) -> Result<Option<Given>, Refused> {
    let ways = ways(port).await?;
    let later = Choice {
        id: LATER.to_owned(),
        title: "Later".to_owned(),
        caption: WITHOUT_AGENTS.to_owned(),
        chosen: false,
    };
    let choices = ways
        .iter()
        .map(|offered| Choice {
            id: format!("{}/{}", offered.provider, offered.way),
            title: offered.name.clone(),
            caption: offered.provider_name.clone(),
            chosen: false,
        })
        .chain([later]);
    let input = Input {
        title: "A model account".to_owned(),
        caption: "Your network has no model account yet. Choose how it signs in.".to_owned(),
        kind: InputKind::Choose {
            choices: choices.collect(),
            many: false,
        },
    };
    let Reply::Chosen(ids) = call::answered(port, input).await? else {
        return Err("Choose one of the ways listed.".to_owned());
    };
    let answer = ids.first().map(String::as_str);
    if answer == Some(LATER) {
        return Ok(None);
    }
    let picked = answer.and_then(|id| id.split_once('/'));
    let chosen = picked.and_then(|(provider, way)| {
        ways.iter()
            .find(|offered| offered.provider == provider && offered.way == way)
    });
    let Some(offered) = chosen else {
        return Err("Choose one of the ways listed.".to_owned());
    };
    let (provider, way) = (offered.provider.as_str(), offered.way.as_str());
    if !offered.plan {
        let input = Input {
            title: format!("{}: the key", offered.name),
            caption: "The node that holds the account keeps it sealed.".to_owned(),
            kind: InputKind::Secret,
        };
        return Ok(Some(Given::Key {
            provider: provider.to_owned(),
            way: way.to_owned(),
            name: way.to_owned(),
            key: text(port, input).await?,
        }));
    }
    let begun = Begun::new(&call::random(port, DRAWN).await?)?;
    let ask = model::ask::SignIn {
        provider: provider.to_owned(),
        way: way.to_owned(),
        challenge: begun.challenge(),
        state: begun.state.clone(),
        nonce: begun.nonce.clone(),
    };
    let Some(opening) = call::asked(port, PROGRAM, ask).await? else {
        return Err(format!("model offers no sign-in called {way}"));
    };
    let input = Input {
        title: format!("Sign in: {}", offered.name),
        caption: "Open the page and sign in. Paste the code it shows if it asks you to.".to_owned(),
        kind: InputKind::Open {
            url: opening.url,
            back: opening.back,
        },
    };
    let returned = text(port, input).await?;
    begun.given(provider, way, way, &returned).map(Some)
}

async fn signed_in(port: &impl Port, node: &[u8]) -> Result<bool, Refused> {
    let Some(given) = given(port).await? else {
        return Ok(false);
    };
    let name = match &given {
        Given::Key { name, .. } | Given::Code { name, .. } => name.clone(),
    };
    let drawn = call::random(port, SEALING).await?;
    let body = model::sign_in::request(PROGRAM, node, &given, &drawn)?;
    let lane = model::sign_in::lane(PROGRAM);
    let answer = call::laned(port, node, lane, body).await?;
    let made = abi::decode(&answer).map_err(|refusal| refusal.sentence)?;
    let (base, kind, sealed) = match made {
        Answer::Made { base, kind, sealed } => (base, kind, sealed),
        Answer::Failed(why) => return Err(why),
    };
    let op = model::Op::Add {
        node: node.to_vec(),
        name,
        base,
        kind,
        sealed,
    };
    call::send(port, PROGRAM, &op).await?;
    Ok(true)
}

async fn usage(port: &impl Port, provider: &str, since: u64) -> Result<Availability, Refused> {
    call::send(port, PROGRAM, &model::Op::AskUsage).await?;
    loop {
        match availability(port, provider, UsageCheck::After(since)).await? {
            Availability::NeedsUsage { after } => call::written(port, PROGRAM, after).await?,
            status => return Ok(status),
        };
    }
}

async fn ready(port: &impl Port, provider: &str, action: &Action) -> Result<(), Refused> {
    let known = availability(port, provider, UsageCheck::Known).await?;
    let mut status = match (known, action) {
        (Availability::Unavailable(_) | Availability::Limited { .. }, Action::Retry) => {
            availability(port, provider, UsageCheck::Refresh).await?
        }
        (status, _) => status,
    };
    loop {
        status = match status {
            Availability::Available(_) => return Ok(()),
            Availability::Waiting { after } => {
                call::written(port, PROGRAM, after).await?;
                availability(port, provider, UsageCheck::Known).await?
            }
            Availability::NeedsUsage { after } => usage(port, provider, after).await?,
            Availability::Limited { until: Some(reset) } => {
                let reset = i64::try_from(reset)
                    .ok()
                    .and_then(chrono::DateTime::from_timestamp_millis);
                let Some(reset) = reset else {
                    return Err(format!(
                        "All {provider} accounts are limited. The reset time is unavailable."
                    ));
                };
                return Err(format!(
                    "All {provider} accounts are limited until {reset}."
                ));
            }
            Availability::Limited { until: None } => {
                return Err(format!(
                    "All {provider} accounts are limited. The provider gave no reset time."
                ));
            }
            Availability::Unavailable(why) => return Err(why),
            Availability::Missing => {
                return Err(format!("The model pool holds no {provider} account."));
            }
        };
    }
}

async fn listed(port: &impl Port, provider: &str) -> Result<Vec<harness::ProviderModel>, Refused> {
    let list = harness::Op::ListModels {
        provider: provider.to_owned(),
    };
    let count: u64 = call::made(port, harness::PROGRAM, &list).await?;
    let mut models = Vec::new();
    if count == 0 {
        return Ok(models);
    }
    let mut after = None;
    loop {
        let page = harness::PageRequest { after, limit: None };
        let ask = harness::ask::ProviderModels {
            provider: provider.to_owned(),
            page,
        };
        let listed = call::asked(port, harness::PROGRAM, ask).await?;
        models.extend(listed.items);
        match listed.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    Ok(models)
}

async fn chosen(port: &impl Port, listed: &[harness::ProviderModel]) -> Result<Selected, Refused> {
    let models: Vec<Model> = listed
        .iter()
        .map(|model| Model {
            provider: &model.provider,
            id: &model.id,
            name: &model.name,
        })
        .collect();
    let shown = naming::shown(&models);
    let choices: Vec<Choice> = shown
        .iter()
        .enumerate()
        .map(|(at, row)| Choice {
            id: format!("{}/{}", row.model.provider, row.model.id),
            title: row.label.clone(),
            caption: row.model.id.to_owned(),
            chosen: at == 0,
        })
        .collect();
    if choices.is_empty() {
        return Err("The model accounts that answer list no model yet.".to_owned());
    }
    let input = Input {
        title: "The team's model".to_owned(),
        caption: "Your agents work with this model. Each family's newest comes first.".to_owned(),
        kind: InputKind::Choose {
            choices,
            many: false,
        },
    };
    let Reply::Chosen(ids) = call::answered(port, input).await? else {
        return Err("Choose one of the models listed.".to_owned());
    };
    let picked = ids.first().and_then(|id| id.split_once('/'));
    let Some((provider, id)) = picked else {
        return Err("Choose one of the models listed.".to_owned());
    };
    Ok(Selected {
        provider: provider.to_owned(),
        id: id.to_owned(),
    })
}

pub async fn team_model(
    port: &impl Port,
    node: &[u8],
    action: &Action,
) -> Result<Option<Selected>, Refused> {
    let mut providers = pooled(port).await?;
    if providers.is_empty() {
        if !signed_in(port, node).await? {
            return Ok(None);
        }
        providers = pooled(port).await?;
    }
    let mut models = Vec::new();
    let mut refused = Vec::new();
    for provider in &providers {
        match ready(port, provider, action).await {
            Ok(()) => models.extend(listed(port, provider).await?),
            Err(why) => refused.push(why),
        }
    }
    if models.is_empty() && !refused.is_empty() {
        return Err(refused.join(" "));
    }
    chosen(port, &models).await.map(Some)
}
