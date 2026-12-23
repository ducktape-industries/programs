//! The team's model, chosen once the network runs: with no account in the pool the founder signs
//! one in, picking a provider and then one of the ways model's Ways lists for it, each question
//! leading back to the providers, or leaves it for later; then picks a model its ready providers list.

use abi::founding::{Action, Choice, Input, InputKind, Reply};
use model_contract::sign_in::{Answer, Begun, DRAWN, Given, Offered, SEALING};
use model_contract::{Availability, PROGRAM, PageRequest, UsageCheck};
use model_wire::naming::{self, Model};

use super::call;
use crate::port::{Port, Refused};

const LATER: &str = "later";
const BACK: &str = "back";
const BACK_ON: &str = "To choose again, answer “back”.";
const LATER_ON: &str =
    "Add a model account in Models, then set up the team in Agents, whenever you like.";

pub(super) fn without_agents() -> String {
    format!("The network opens without agents. {LATER_ON}")
}

pub struct Selected {
    pub provider: String,
    pub id: String,
}

async fn availability(
    port: &impl Port,
    provider: &str,
    usage: UsageCheck,
) -> Result<Availability, Refused> {
    let ask = model_contract::ask::Availability {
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
        let held = call::asked(port, PROGRAM, model_contract::ask::Status { page }).await?;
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

async fn text(port: &impl Port, input: Input) -> Result<Option<String>, Refused> {
    let text = match call::answered(port, input).await? {
        Reply::Text(text) => text.trim().to_owned(),
        _ => String::new(),
    };
    match text.as_str() {
        "" => Err("Answer the question to go on.".to_owned()),
        back if back.eq_ignore_ascii_case(BACK) => Ok(None),
        _ => Ok(Some(text)),
    }
}

fn termed(way: &Offered, said: &str) -> String {
    match &way.terms {
        Some(terms) => format!("{said} {terms}"),
        None => said.to_owned(),
    }
}

async fn ways(port: &impl Port) -> Result<Vec<Offered>, Refused> {
    let mut ways = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let listed = call::asked(port, PROGRAM, model_contract::ask::Ways { page }).await?;
        ways.extend(listed.items);
        match listed.next {
            Some(next) => after = Some(next),
            None => return Ok(ways),
        }
    }
}

fn choice(id: &str, title: &str, caption: &str) -> Choice {
    Choice {
        id: id.to_owned(),
        title: title.to_owned(),
        caption: caption.to_owned(),
        chosen: false,
    }
}

async fn picked(
    port: &impl Port,
    title: String,
    caption: String,
    choices: Vec<Choice>,
) -> Result<String, Refused> {
    let input = Input {
        title,
        caption,
        kind: InputKind::Choose {
            choices,
            many: false,
        },
    };
    let answer = match call::answered(port, input).await? {
        Reply::Chosen(ids) => ids.into_iter().next(),
        _ => None,
    };
    answer.ok_or_else(|| "Choose one from the list.".to_owned())
}

fn providers(ways: &[Offered]) -> Vec<Vec<&Offered>> {
    let mut providers: Vec<Vec<&Offered>> = Vec::new();
    for offered in ways {
        let listed = providers
            .iter_mut()
            .find(|ways| ways[0].provider == offered.provider);
        match listed {
            Some(ways) => ways.push(offered),
            None => providers.push(vec![offered]),
        }
    }
    providers
}

async fn provider<'a>(
    port: &impl Port,
    providers: &'a [Vec<&'a Offered>],
) -> Result<Option<&'a [&'a Offered]>, Refused> {
    let named = providers.iter().map(|ways| {
        let names: Vec<&str> = ways.iter().map(|way| way.name.as_str()).collect();
        choice(&ways[0].provider, &ways[0].provider_name, &names.join(", "))
    });
    let later = choice(LATER, "Later", "Open the network without agents");
    let title = "A model account".to_owned();
    let caption =
        format!("Your agents answer with it. With none to hand, choose Later. {LATER_ON}");
    let offers = std::iter::once(later).chain(named).collect();
    let provider = picked(port, title, caption, offers).await?;
    if provider == LATER {
        return Ok(None);
    }
    let ways = providers.iter().find(|ways| ways[0].provider == provider);
    let ways = ways.ok_or_else(|| "Choose one of the providers listed.".to_owned())?;
    Ok(Some(ways))
}

async fn way_of(port: &impl Port, ways: &[&Offered]) -> Result<Option<Offered>, Refused> {
    let offered = ways.iter().map(|way| {
        let caption = match way.plan {
            true => "Sign in on its page.",
            false => "Paste a key.",
        };
        choice(&way.way, &way.name, &termed(way, caption))
    });
    let back = choice(BACK, "Choose again", "Another provider, or Later.");
    let offers = std::iter::once(back).chain(offered).collect();
    let title = format!("Sign in to {}", ways[0].provider_name);
    let id = picked(port, title, "Choose how.".to_owned(), offers).await?;
    if id == BACK {
        return Ok(None);
    }
    let way = ways.iter().find(|way| way.way == id);
    let way = way.ok_or_else(|| "Choose one of the ways listed.".to_owned())?;
    Ok(Some((*way).clone()))
}

pub(super) async fn way(port: &impl Port, ways: &[Offered]) -> Result<Option<Offered>, Refused> {
    let providers = providers(ways);
    loop {
        let Some(ways) = provider(port, &providers).await? else {
            return Ok(None);
        };
        if let [only] = ways {
            return Ok(Some((*only).clone()));
        }
        if let Some(way) = way_of(port, ways).await? {
            return Ok(Some(way));
        }
    }
}

async fn given(port: &impl Port) -> Result<Option<Given>, Refused> {
    let ways = ways(port).await?;
    loop {
        let Some(offered) = way(port, &ways).await? else {
            return Ok(None);
        };
        if let Some(given) = given_in(port, &offered).await? {
            return Ok(Some(given));
        }
    }
}

async fn given_in(port: &impl Port, offered: &Offered) -> Result<Option<Given>, Refused> {
    let caption = |said: &str| format!("{} {BACK_ON}", termed(offered, said));
    let (provider, way) = (offered.provider.as_str(), offered.way.as_str());
    if !offered.plan {
        let input = Input {
            title: format!("{}: the key", offered.name),
            caption: caption("The node that holds the account keeps it sealed."),
            kind: InputKind::Secret,
        };
        let key = text(port, input).await?;
        return Ok(key.map(|key| Given::Key {
            provider: provider.to_owned(),
            way: way.to_owned(),
            name: way.to_owned(),
            key,
        }));
    }
    let begun = Begun::new(&call::random(port, DRAWN).await?)?;
    let ask = model_contract::ask::SignIn {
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
        caption: caption("Open the page and sign in. Paste the code it shows if it asks you to."),
        kind: InputKind::Open {
            url: opening.url,
            back: opening.back,
        },
    };
    let Some(returned) = text(port, input).await? else {
        return Ok(None);
    };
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
    let body = model_contract::sign_in::request(PROGRAM, node, &given, &drawn)?;
    let lane = model_contract::sign_in::lane(PROGRAM);
    let answer = call::laned(port, node, lane, body).await?;
    let made = abi::decode(&answer).map_err(|refusal| refusal.sentence)?;
    let (base, kind, sealed) = match made {
        Answer::Made { base, kind, sealed } => (base, kind, sealed),
        Answer::Failed(why) => return Err(why),
    };
    let op = model_contract::Op::Add {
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
    call::send(port, PROGRAM, &model_contract::Op::AskUsage).await?;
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

async fn listed(
    port: &impl Port,
    provider: &str,
) -> Result<Vec<harness_contract::ProviderModel>, Refused> {
    let list = harness_contract::Op::ListModels {
        provider: provider.to_owned(),
    };
    let count: u64 = call::made(port, harness_contract::PROGRAM, &list).await?;
    let mut models = Vec::new();
    if count == 0 {
        return Ok(models);
    }
    let mut after = None;
    loop {
        let page = harness_contract::PageRequest { after, limit: None };
        let ask = harness_contract::ask::ProviderModels {
            provider: provider.to_owned(),
            page,
        };
        let listed = call::asked(port, harness_contract::PROGRAM, ask).await?;
        models.extend(listed.items);
        match listed.next {
            Some(next) => after = Some(next),
            None => break,
        }
    }
    Ok(models)
}

async fn chosen(
    port: &impl Port,
    listed: &[harness_contract::ProviderModel],
) -> Result<Selected, Refused> {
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
    let title = "The team's model".to_owned();
    let caption = "Your agents work with this model. Each family's newest comes first.".to_owned();
    let answer = picked(port, title, caption, choices).await?;
    let Some((provider, id)) = answer.split_once('/') else {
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
