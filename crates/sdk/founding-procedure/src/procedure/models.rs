//! The team's model once the network runs. While no account of the pool answers, the founder is asked
//! which product to work with, beside going on without one, then for a way of model's Ways to sign in to
//! it, until an account answers. The team starts on the model naming puts first.

use abi::founding::{Action, Choice, Input, InputKind, Reply};
use model_contract::sign_in::{Answer, Begun, DRAWN, Given, Offered, SEALING};
use model_contract::{Availability, PROGRAM, PageRequest, UsageCheck};
use model_wire::naming::{self, Model};
use model_wire::sign_in;

use super::{call, folder};
use crate::port::{Port, Refused};

const LATER: &str = "later";
const AGAIN: &str = "again";
pub(super) const WITHOUT: &str = "The network opens with its rooms and no agents. Add an AI in Models, then set up your team in Agents, whenever you like.";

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

struct Product {
    id: String,
    name: String,
    ways: Vec<Offered>,
}

fn products(ways: Vec<Offered>) -> Vec<Product> {
    let mut products: Vec<Product> = Vec::new();
    for way in ways {
        let known = products.iter_mut().find(|known| known.id == way.provider);
        if let Some(known) = known {
            known.ways.push(way);
            continue;
        }
        products.push(Product {
            id: way.provider.clone(),
            name: match sign_in::offering(&way.provider) {
                Some(offering) => offering.product.to_owned(),
                None => way.provider_name.clone(),
            },
            ways: vec![way],
        });
    }
    products
}

impl Product {
    fn takes(&self) -> &'static str {
        let plan = self.ways.iter().any(|way| way.plan);
        let key = self.ways.iter().any(|way| !way.plan);
        match (plan, key) {
            (true, true) => "Subscription or API key",
            (true, false) => "Subscription",
            (false, _) => "API key",
        }
    }

    fn pressed(&self) -> At<'_> {
        match self.ways.as_slice() {
            [way] if way.terms.is_none() => At::Way(way),
            _ => At::Ways(self),
        }
    }
}

#[derive(Clone, Copy)]
enum At<'a> {
    Products,
    Ways(&'a Product),
    Way(&'a Offered),
}

impl<'a> At<'a> {
    fn chosen(products: &'a [Product], id: &str) -> Option<Self> {
        if let Some(product) = products.iter().find(|product| product.id == id) {
            return Some(product.pressed());
        }
        let mut ways = products.iter().flat_map(|product| &product.ways);
        ways.find(|way| id_of(way) == id).map(Self::Way)
    }
}

fn id_of(way: &Offered) -> String {
    format!("{}/{}", way.provider, way.way)
}

fn choice(id: impl Into<String>, title: &str, caption: &str) -> Choice {
    Choice {
        id: id.into(),
        title: title.to_owned(),
        caption: caption.to_owned(),
        chosen: false,
    }
}

fn later() -> Choice {
    choice(LATER, "Choose later", WITHOUT)
}

fn which(products: &[Product], held: bool, folder: bool, refused: Option<Refused>) -> Input {
    let again = held.then(|| {
        let caption = "With the account this network already has";
        choice(AGAIN, "Try again", caption)
    });
    let offered = products
        .iter()
        .map(|product| choice(&product.id, &product.name, product.takes()));
    let told = [
        refused.as_deref(),
        Some("Sign in with an account you already use, and your agents work on it."),
        folder.then_some(folder::GIVEN),
    ];
    let told: Vec<&str> = told.into_iter().flatten().collect();
    Input {
        title: "Which AI will you work with?".to_owned(),
        caption: told.join(" "),
        kind: InputKind::Choose {
            choices: std::iter::once(later())
                .chain(again)
                .chain(offered)
                .collect(),
            many: false,
        },
    }
}

fn ways_of(product: &Product) -> Input {
    let ways = product.ways.iter().map(|way| {
        let terms = way.terms.as_deref().unwrap_or_default();
        choice(id_of(way), &way.name, terms)
    });
    Input {
        title: format!("Sign in to {}", product.name),
        caption: String::new(),
        kind: InputKind::Choose {
            choices: ways.chain([later()]).collect(),
            many: false,
        },
    }
}

struct Asked {
    begun: Option<Begun>,
    input: Input,
}

impl Asked {
    fn plain(input: Input) -> Self {
        Self { begun: None, input }
    }
}

async fn asking(
    port: &impl Port,
    way: &Offered,
    refused: Option<Refused>,
) -> Result<Asked, Refused> {
    let caption = |said: &str| {
        let told = [refused.as_deref(), Some(said), way.terms.as_deref()];
        let told: Vec<&str> = told.into_iter().flatten().collect();
        told.join(" ")
    };
    if !way.plan {
        let input = Input {
            title: way.name.clone(),
            caption: caption("The network's node keeps the key sealed."),
            kind: InputKind::Secret,
        };
        return Ok(Asked::plain(input));
    }
    let begun = Begun::new(&call::random(port, DRAWN).await?)?;
    let ask = model_contract::ask::SignIn {
        provider: way.provider.clone(),
        way: way.way.clone(),
        challenge: begun.challenge(),
        state: begun.state.clone(),
        nonce: begun.nonce.clone(),
    };
    let Some(opening) = call::asked(port, PROGRAM, ask).await? else {
        return Err(format!("model offers no sign-in called {}", way.way));
    };
    let said = match opening.back.is_empty() {
        true => "Sign in on the page, and paste the code it shows.",
        false => "Sign in on the page.",
    };
    let input = Input {
        title: format!("Sign in: {}", way.name),
        caption: caption(said),
        kind: InputKind::Open {
            url: opening.url,
            back: opening.back,
        },
    };
    Ok(Asked {
        begun: Some(begun),
        input,
    })
}

fn given(way: &Offered, begun: Option<&Begun>, text: &str) -> Result<Given, Refused> {
    let (provider, name) = (way.provider.as_str(), way.way.as_str());
    if let Some(begun) = begun {
        return begun.given(provider, name, name, text);
    }
    if text.is_empty() {
        return Err("Paste the key to go on.".to_owned());
    }
    Ok(Given::Key {
        provider: provider.to_owned(),
        way: name.to_owned(),
        name: name.to_owned(),
        key: text.to_owned(),
    })
}

async fn sign_in(
    port: &impl Port,
    node: &[u8],
    way: &Offered,
    given: Given,
    action: &Action,
) -> Result<Selected, Refused> {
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
        name: way.way.clone(),
        base,
        kind,
        sealed,
    };
    call::send(port, PROGRAM, &op).await?;
    ready(port, &way.provider, action).await?;
    newest(port, &way.provider).await
}

async fn signed_in(
    port: &impl Port,
    node: &[u8],
    folder: bool,
    mut refused: Option<Refused>,
    action: &Action,
) -> Result<Option<Selected>, Refused> {
    let products = products(ways(port).await?);
    let mut at = At::Products;
    loop {
        let Asked { begun, input } = match at {
            At::Products => {
                let held = !pooled(port).await?.is_empty();
                Asked::plain(which(&products, held, folder, refused.take()))
            }
            At::Ways(product) => Asked::plain(ways_of(product)),
            At::Way(way) => asking(port, way, refused.take()).await?,
        };
        let (way, text) = match (call::answered(port, input).await?, at) {
            (Reply::Text(text), At::Way(way)) => (way, text),
            (Reply::Chosen(ids), _) => {
                match ids.first().map(String::as_str) {
                    None => at = At::Products,
                    Some(LATER) => return Ok(None),
                    Some(AGAIN) => {
                        match pool(port, &Action::Retry).await? {
                            Pool::Answers(model) => return Ok(Some(model)),
                            Pool::Refuses(why) => refused = Some(why),
                            Pool::Empty => {}
                        }
                        at = At::Products;
                    }
                    Some(id) => {
                        let chosen = At::chosen(&products, id);
                        at = chosen.ok_or_else(|| "Choose one of the ways listed.".to_owned())?;
                    }
                }
                continue;
            }
            _ => continue,
        };
        let tried = match given(way, begun.as_ref(), text.trim()) {
            Ok(given) => sign_in(port, node, way, given, action).await,
            Err(why) => Err(why),
        };
        match tried {
            Ok(model) => return Ok(Some(model)),
            Err(why) => refused = Some(why),
        }
    }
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

async fn newest(port: &impl Port, provider: &str) -> Result<Selected, Refused> {
    let listed = listed(port, provider).await?;
    let models: Vec<Model> = listed
        .iter()
        .map(|model| Model {
            provider: &model.provider,
            id: &model.id,
            name: &model.name,
        })
        .collect();
    let newest = naming::newest(&models);
    let newest = newest.ok_or_else(|| format!("{provider} lists no model yet."))?;
    Ok(Selected {
        provider: newest.provider.to_owned(),
        id: newest.id.to_owned(),
    })
}

enum Pool {
    Answers(Selected),
    Refuses(Refused),
    Empty,
}

async fn pool(port: &impl Port, action: &Action) -> Result<Pool, Refused> {
    let providers = pooled(port).await?;
    let mut answering = Vec::new();
    let mut refused = Vec::new();
    for provider in &providers {
        match ready(port, provider, action).await {
            Ok(()) => answering.push(provider.as_str()),
            Err(why) => refused.push(why),
        }
    }
    if let Some(provider) = naming::starts_on(&answering) {
        match newest(port, provider).await {
            Ok(model) => return Ok(Pool::Answers(model)),
            Err(why) => refused.push(why),
        }
    }
    Ok(match refused.is_empty() {
        true => Pool::Empty,
        false => Pool::Refuses(refused.join(" ")),
    })
}

pub async fn team_model(
    port: &impl Port,
    node: &[u8],
    folder: bool,
    action: &Action,
) -> Result<Option<Selected>, Refused> {
    let refused = match pool(port, action).await? {
        Pool::Answers(model) => return Ok(Some(model)),
        Pool::Refuses(why) => Some(why),
        Pool::Empty => None,
    };
    signed_in(port, node, folder, refused, action).await
}
