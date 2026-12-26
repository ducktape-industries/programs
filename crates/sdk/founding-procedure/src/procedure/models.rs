//! The team's model once the network runs. While no account of the pool answers, the founder is asked
//! which product to work with or to go on without one, then for a way to sign in to it, until one does.
//! The team starts on the model naming puts first of those harness has listed once its call is answered.

use abi::founding::{Action, Choice, Input, InputKind, Reply};
use awaits_contract::Ticket;
use model_contract::sign_in::{Answer, Begun, DRAWN, Given, Offered, SEALING};
use model_contract::{Availability, PROGRAM, PageRequest, UsageCheck};
use model_wire::naming::{self, Model};
use model_wire::sign_in;
use store::LISTED;

use super::{call, folder};
use crate::port::{Port, Refused};
use crate::words::Tongue;

const LATER: &str = "later";
const AGAIN: &str = "again";

pub(super) fn without(tongue: Tongue) -> String {
    tongue.say(
        "The network opens with its rooms and no agents. Add an AI in Models, then set up your team in Agents, whenever you like.",
        "에이전트 없이 방과 문서만 열립니다. AI는 Models에서, 팀은 Agents에서 언제든 더합니다.",
    )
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

async fn ways(port: &impl Port) -> Result<Vec<Offered>, Refused> {
    let mut ways = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let ask = model_contract::ask::WaysIn {
            languages: port.tongue().languages(),
            page,
        };
        let listed = call::asked(port, PROGRAM, ask).await?;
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
    fn takes(&self, tongue: Tongue) -> String {
        let plan = self.ways.iter().any(|way| way.plan);
        let key = self.ways.iter().any(|way| !way.plan);
        match (plan, key) {
            (true, true) => tongue.say("Subscription or API key", "구독 또는 API 키"),
            (true, false) => tongue.say("Subscription", "구독"),
            (false, _) => tongue.say("API key", "API 키"),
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

fn choice(id: impl Into<String>, title: String, caption: String) -> Choice {
    Choice {
        id: id.into(),
        title,
        caption,
        chosen: false,
    }
}

fn later(tongue: Tongue) -> Choice {
    let title = tongue.say("Choose later", "나중에 고르기");
    choice(LATER, title, without(tongue))
}

fn told<const N: usize>(said: [Option<String>; N]) -> String {
    let said: Vec<String> = said.into_iter().flatten().map(sentence).collect();
    said.join(" ")
}

fn sentence(mut said: String) -> String {
    said.truncate(said.trim_end().len());
    let ends = said.ends_with(['.', '!', '?', '…', '。']);
    if !ends {
        said.push('.');
    }
    said
}

fn unlisted(tongue: Tongue) -> Refused {
    tongue.say(
        "That is not one of the ways listed. Choose one of these.",
        "나온 방법에 없는 것을 골랐습니다. 이 가운데 하나를 고르세요.",
    )
}

fn which(
    tongue: Tongue,
    products: &[Product],
    held: bool,
    folder: bool,
    refused: Option<Refused>,
) -> Input {
    let again = held.then(|| {
        let caption = tongue.say(
            "With the account this network already has",
            "이 네트워크가 이미 가진 계정으로",
        );
        choice(AGAIN, tongue.say("Try again", "다시 해 보기"), caption)
    });
    let offered = products
        .iter()
        .map(|product| choice(&product.id, product.name.clone(), product.takes(tongue)));
    let asked = tongue.say(
        "Sign in with an account you already use, and your agents work on it.",
        "쓰던 계정으로 로그인하면 에이전트가 그 계정으로 일합니다.",
    );
    Input {
        title: tongue.say("Which AI will you work with?", "어떤 AI와 일할까요?"),
        caption: told([refused, Some(asked), folder.then(|| folder::told(tongue))]),
        kind: InputKind::Choose {
            choices: std::iter::once(later(tongue))
                .chain(again)
                .chain(offered)
                .collect(),
            many: false,
        },
    }
}

fn ways_of(tongue: Tongue, product: &Product, refused: Option<Refused>) -> Input {
    let ways = product.ways.iter().map(|way| {
        let terms = way.terms.clone().unwrap_or_default();
        choice(id_of(way), way.name.clone(), terms)
    });
    let name = &product.name;
    Input {
        title: tongue.say(
            format!("Sign in to {name}"),
            format!("{name}에 로그인하세요"),
        ),
        caption: told([refused]),
        kind: InputKind::Choose {
            choices: ways.chain([later(tongue)]).collect(),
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
    let tongue = port.tongue();
    let caption = |said: String| told([refused, Some(said), way.terms.clone()]);
    if !way.plan {
        let input = Input {
            title: way.name.clone(),
            caption: caption(tongue.say(
                "The network's node keeps the key sealed.",
                "키는 네트워크의 노드에 암호화해 보관합니다.",
            )),
            kind: InputKind::Secret,
        };
        return Ok(Asked::plain(input));
    }
    let drawn = call::random(port, DRAWN).await?;
    let begun = Begun::new(&drawn).map_err(|why| unsigned(tongue, why))?;
    let ask = model_contract::ask::SignIn {
        provider: way.provider.clone(),
        way: way.way.clone(),
        challenge: begun.challenge(),
        state: begun.state.clone(),
        nonce: begun.nonce.clone(),
    };
    let Some(opening) = call::asked(port, PROGRAM, ask).await? else {
        return Err(tongue.say(
            format!("model offers no sign-in called {}", way.way),
            format!("model이 열 수 없는 로그인입니다: {}", way.way),
        ));
    };
    let said = match opening.back.is_empty() {
        true => tongue.say(
            "Sign in on the page, and paste the code it shows.",
            "열린 페이지에서 로그인하고, 나오는 코드를 붙여 넣으세요.",
        ),
        false => tongue.say("Sign in on the page.", "열린 페이지에서 로그인하세요."),
    };
    let input = Input {
        title: tongue.say(
            format!("Sign in: {}", way.name),
            format!("로그인: {}", way.name),
        ),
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

fn given(
    tongue: Tongue,
    way: &Offered,
    begun: Option<&Begun>,
    text: &str,
) -> Result<Given, Refused> {
    let (provider, name) = (way.provider.as_str(), way.way.as_str());
    if text.is_empty() {
        return Err(match begun {
            Some(_) => tongue.say(
                "Paste the code the sign-in page showed.",
                "로그인 페이지에 나온 코드를 붙여 넣으세요.",
            ),
            None => tongue.say("Paste the key to go on.", "키를 붙여 넣어야 이어집니다."),
        });
    }
    if let Some(begun) = begun {
        let given = begun.given(provider, name, name, text);
        return given.map_err(|why| unsigned(tongue, why));
    }
    Ok(Given::Key {
        provider: provider.to_owned(),
        way: name.to_owned(),
        name: name.to_owned(),
        key: text.to_owned(),
    })
}

fn unsigned(tongue: Tongue, why: String) -> Refused {
    tongue.fault("로그인하지 못했습니다", why)
}

async fn sign_in(
    port: &impl Port,
    node: &[u8],
    way: &Offered,
    given: Given,
    action: &Action,
) -> Result<Selected, Refused> {
    let failed = |why: String| unsigned(port.tongue(), why);
    let drawn = call::random(port, SEALING).await?;
    let body = model_contract::sign_in::request(PROGRAM, node, &given, &drawn).map_err(failed)?;
    let lane = model_contract::sign_in::lane(PROGRAM);
    let answer = call::laned(port, node, lane, body).await?;
    let made = abi::decode(&answer).map_err(|refusal| failed(refusal.sentence))?;
    let (base, kind, sealed) = match made {
        Answer::Made { base, kind, sealed } => (base, kind, sealed),
        Answer::Failed(why) => return Err(failed(why)),
        Answer::Opened { .. } => {
            return Err(failed(
                "the node opened a sign-in page and made no account".to_owned(),
            ));
        }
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
    let tongue = port.tongue();
    let products = products(ways(port).await?);
    let mut at = At::Products;
    loop {
        let Asked { begun, input } = match at {
            At::Products => {
                let held = !pooled(port).await?.is_empty();
                Asked::plain(which(tongue, &products, held, folder, refused.take()))
            }
            At::Ways(product) => Asked::plain(ways_of(tongue, product, refused.take())),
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
                    Some(id) => match At::chosen(&products, id) {
                        Some(chosen) => at = chosen,
                        None => refused = Some(unlisted(tongue)),
                    },
                }
                continue;
            }
            _ => continue,
        };
        let tried = match given(tongue, way, begun.as_ref(), text.trim()) {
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
    let tongue = port.tongue();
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
                    return Err(tongue.say(
                        format!(
                            "All {provider} accounts are limited. The reset time is unavailable."
                        ),
                        format!(
                            "{provider} 계정이 모두 한도에 걸렸습니다. 언제 풀리는지 읽을 수 없습니다."
                        ),
                    ));
                };
                return Err(tongue.say(
                    format!("All {provider} accounts are limited until {reset}."),
                    format!("{provider} 계정이 모두 한도에 걸렸습니다. {reset}에 풀립니다."),
                ));
            }
            Availability::Limited { until: None } => {
                return Err(tongue.say(
                    format!("All {provider} accounts are limited. The provider gave no reset time."),
                    format!(
                        "{provider} 계정이 모두 한도에 걸렸습니다. 언제 풀리는지는 알려 주지 않았습니다."
                    ),
                ));
            }
            Availability::Unavailable(why) => {
                return Err(tongue.fault(format!("{provider} 계정이 답하지 않습니다"), why));
            }
            Availability::Missing => {
                return Err(tongue.say(
                    format!("The model pool holds no {provider} account."),
                    format!("이 네트워크에 {provider} 계정이 없습니다."),
                ));
            }
        };
    }
}

async fn models(
    port: &impl Port,
    provider: &str,
    after: Option<Vec<u8>>,
) -> Result<harness_contract::PageResponse<harness_contract::ProviderModel>, Refused> {
    let page = harness_contract::PageRequest { after, limit: None };
    let ask = harness_contract::ask::ProviderModels {
        provider: provider.to_owned(),
        page,
    };
    call::asked(port, harness_contract::PROGRAM, ask).await
}

async fn unanswered(port: &impl Port, above: u64) -> Result<Vec<Ticket>, Refused> {
    let mut unanswered = Vec::new();
    let mut after = None;
    loop {
        let ask = awaits_contract::ask::Owed {
            target: PROGRAM.to_owned(),
            after,
            limit: LISTED as u32,
        };
        let owed = call::asked(port, awaits_contract::PROGRAM, ask).await?;
        let Some(last) = owed.last() else {
            return Ok(unanswered);
        };
        after = Some(last.ticket);
        let of_harness = owed
            .iter()
            .filter(|row| row.caller == harness_contract::PROGRAM && row.opened > above);
        unanswered.extend(of_harness.map(|row| row.ticket));
    }
}

async fn list(port: &impl Port, provider: &str) -> Result<(), Refused> {
    let mut at = models(port, provider, None).await?.height;
    let list = harness_contract::Op::ListModels {
        provider: provider.to_owned(),
    };
    call::send(port, harness_contract::PROGRAM, &list).await?;
    for ticket in unanswered(port, at).await? {
        while waits(port, ticket).await? {
            at = call::written(port, awaits_contract::PROGRAM, at).await?;
        }
    }
    Ok(())
}

async fn waits(port: &impl Port, ticket: Ticket) -> Result<bool, Refused> {
    let ask = awaits_contract::ask::Ticket { ticket };
    let open = call::asked(port, awaits_contract::PROGRAM, ask).await?;
    Ok(open.is_some())
}

async fn listed(
    port: &impl Port,
    provider: &str,
) -> Result<Vec<harness_contract::ProviderModel>, Refused> {
    list(port, provider).await?;
    ready(port, provider, &Action::Continue).await?;
    let mut listed = Vec::new();
    let mut after = None;
    loop {
        let page = models(port, provider, after).await?;
        listed.extend(page.items);
        match page.next {
            Some(next) => after = Some(next),
            None => return Ok(listed),
        }
    }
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
    let newest = newest.ok_or_else(|| {
        port.tongue().say(
            format!("{provider} lists no model yet."),
            format!("{provider}에서 쓸 수 있는 모델이 아직 없습니다."),
        )
    })?;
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
