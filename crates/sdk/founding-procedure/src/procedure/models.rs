//! The team's model once the network runs. While no account of the pool answers, the founder is asked
//! which product to work with or to go on without one, then for a way to sign in to it, until one does.
//! The team starts on the model naming puts first of those harness has listed once its call is answered.

use abi::founding::{Action, Choice, Input, InputKind, Reply};
use abi::open::Open;
use awaits_contract::Ticket;
use model_contract::sign_in::{Answer, Begun, Blank, DRAWN, Given, Gives, SEALING, WayToAdd};
use model_contract::{Adapter, Availability, PROGRAM, PageRequest, UsageCheck};
use model_wire::naming::{self, Model};
use store::LISTED;

use super::call;
use super::folder::{self, Works};
use crate::port::{Port, Refused};

const LATER: &str = "later";
const AGAIN: &str = "again";

pub(super) fn without() -> &'static str {
    say!(opens_without_agents)
}

pub struct Selected {
    /// As settings name it.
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

async fn ways(port: &impl Port) -> Result<Vec<WayToAdd>, Refused> {
    let mut ways = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let ask = model_contract::ask::WaysToAdd {
            languages: super::languages(),
            page,
        };
        let Some(listed) = call::asked_where_known(port, PROGRAM, ask).await? else {
            return ways_in(port).await;
        };
        ways.extend(listed.items.iter().filter_map(Open::read));
        match listed.next {
            Some(next) => after = Some(next),
            None => return Ok(ways),
        }
    }
}

/// Of a model from before a way could ask for more than a key.
async fn ways_in(port: &impl Port) -> Result<Vec<WayToAdd>, Refused> {
    let mut ways = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let ask = model_contract::ask::WaysIn {
            languages: super::languages(),
            page,
        };
        let listed = call::asked(port, PROGRAM, ask).await?;
        ways.extend(listed.items.into_iter().map(WayToAdd::from));
        match listed.next {
            Some(next) => after = Some(next),
            None => return Ok(ways),
        }
    }
}

/// None of a model from before it told what its adapters say: its products go by their providers' names.
async fn adapters(port: &impl Port) -> Result<Vec<Adapter>, Refused> {
    let mut adapters = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest { after, limit: None };
        let ask = model_contract::ask::Adapters { page };
        let Some(listed) = call::asked_where_known(port, PROGRAM, ask).await? else {
            return Ok(adapters);
        };
        adapters.extend(listed.items.iter().filter_map(Open::read));
        match listed.next {
            Some(next) => after = Some(next),
            None => return Ok(adapters),
        }
    }
}

/// One line of what the founder chooses from. They stand by the name shown, since a model lists its ways by
/// their providers' words, and a founder looks for a name.
struct Product {
    id: String,
    name: String,
    ways: Vec<WayToAdd>,
}

fn products(ways: Vec<WayToAdd>, adapters: &[Adapter]) -> Vec<Product> {
    let known_as = |provider: &str| {
        let adapter = adapters
            .iter()
            .find(|adapter| adapter.provider == provider)?;
        adapter.product.0.clone()
    };
    let mut products: Vec<Product> = Vec::new();
    for way in ways {
        let listed = products.iter_mut().find(|listed| listed.id == way.provider);
        if let Some(listed) = listed {
            listed.ways.push(way);
            continue;
        }
        products.push(Product {
            id: way.provider.clone(),
            name: known_as(&way.provider).unwrap_or_else(|| way.provider_name.clone()),
            ways: vec![way],
        });
    }
    products.sort_by_key(|product| product.name.to_lowercase());
    products
}

impl Product {
    fn takes(&self) -> &'static str {
        let given = |gives| self.ways.iter().any(|way| way.gives == gives);
        let key = given(Gives::Key);
        match (given(Gives::Subscription), given(Gives::Account)) {
            (true, _) if key => say!(subscription_or_api_key),
            (true, _) => say!(subscription),
            (false, true) if key => say!(account_or_api_key),
            (false, true) => say!(account),
            (false, false) => say!(api_key),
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
    Way(&'a WayToAdd),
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

fn id_of(way: &WayToAdd) -> String {
    format!("{}/{}", way.provider, way.way)
}

fn choice(id: impl Into<String>, title: impl Into<String>, caption: impl Into<String>) -> Choice {
    Choice {
        id: id.into(),
        title: title.into(),
        caption: caption.into(),
        chosen: false,
    }
}

fn later() -> Choice {
    let title = say!(choose_later);
    choice(LATER, title, without())
}

fn told<const N: usize>(said: [Option<&str>; N]) -> String {
    let said: Vec<String> = said.into_iter().flatten().map(sentence).collect();
    said.join(" ")
}

fn sentence(said: &str) -> String {
    let said = said.trim_end();
    match said.ends_with(['.', '!', '?', '…', '。']) {
        true => said.to_owned(),
        false => format!("{said}."),
    }
}

fn unlisted() -> Refused {
    say!(not_one_of_the_ways).to_owned()
}

fn which(products: &[Product], held: bool, works: Works, refused: Option<Refused>) -> Input {
    let again = held.then(|| {
        let caption = say!(with_the_account_it_has);
        choice(AGAIN, say!(try_again), caption)
    });
    let offered = products
        .iter()
        .map(|product| choice(&product.id, product.name.clone(), product.takes()));
    let asked = say!(agents_work_on_your_account);
    Input {
        title: say!(which_ai).to_owned(),
        caption: told([refused.as_deref(), Some(asked), folder::told(works)]),
        kind: InputKind::Choose {
            choices: std::iter::once(later())
                .chain(again)
                .chain(offered)
                .collect(),
            many: false,
        },
    }
}

fn ways_of(product: &Product, refused: Option<Refused>) -> Input {
    let ways = product.ways.iter().map(|way| {
        let terms = way.terms.clone().unwrap_or_default();
        choice(id_of(way), way.name.clone(), terms)
    });
    Input {
        title: say!(sign_in_to, product = product.name),
        caption: told([refused.as_deref()]),
        kind: InputKind::Choose {
            choices: ways.chain([later()]).collect(),
            many: false,
        },
    }
}

/// What the founder wrote in the blanks of a way. Refused, they are asked again from the first, each
/// holding what stood in it.
#[derive(Default)]
struct Written {
    blanks: Vec<(String, String)>,
    /// How many of them were written since.
    since: usize,
}

impl Written {
    fn next(&self, way: &WayToAdd) -> Option<Blank> {
        way.blanks().into_iter().nth(self.since)
    }

    fn write(&mut self, blank: Blank, text: &str) {
        let written = (blank.name, text.to_owned());
        match self.blanks.get_mut(self.since) {
            Some(before) => *before = written,
            None => self.blanks.push(written),
        }
        self.since += 1;
    }

    fn asking(&self, blank: Blank, refused: Option<Refused>) -> Input {
        let example = say!(blank_on_providers_page, example = blank.example);
        let before = self.blanks.get(self.since);
        Input {
            title: blank.label,
            caption: told([refused.as_deref(), Some(&example)]),
            kind: InputKind::Text {
                default: before.map(|(_, text)| text.clone()).unwrap_or_default(),
            },
        }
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
    way: &WayToAdd,
    refused: Option<Refused>,
) -> Result<Asked, Refused> {
    let caption = |said: &str| told([refused.as_deref(), Some(said), way.terms.as_deref()]);
    if !way.signs_in() {
        let input = Input {
            title: way.name.clone(),
            caption: caption(say!(node_keeps_the_key_sealed)),
            kind: InputKind::Secret,
        };
        return Ok(Asked::plain(input));
    }
    let drawn = call::random(port, DRAWN).await?;
    let begun = Begun::new(&drawn).map_err(unsigned)?;
    let ask = model_contract::ask::SignIn {
        provider: way.provider.clone(),
        way: way.way.clone(),
        challenge: begun.challenge(),
        state: begun.state.clone(),
        nonce: begun.nonce.clone(),
    };
    let Some(opening) = call::asked(port, PROGRAM, ask).await? else {
        return Err(say!(model_offers_no_sign_in, way = way.way));
    };
    let said = match opening.back.is_empty() {
        true => say!(sign_in_and_paste_the_code),
        false => say!(sign_in_on_the_page),
    };
    let input = Input {
        title: say!(sign_in_by, way = way.name),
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
    owner: u64,
    way: &WayToAdd,
    begun: Option<&Begun>,
    blanks: &[(String, String)],
    text: &str,
) -> Result<Given, Refused> {
    let (provider, name) = (way.provider.as_str(), way.way.as_str());
    if text.is_empty() {
        let missing = match begun {
            Some(_) => say!(paste_the_code),
            None => say!(paste_the_key),
        };
        return Err(missing.to_owned());
    }
    if let Some(begun) = begun {
        let given = begun.given(owner, provider, name, name, text);
        return given.map_err(unsigned);
    }
    let blanks = blanks.to_vec();
    Ok(Given::key(owner, provider, name, name, text, blanks))
}

fn unsigned(why: String) -> Refused {
    say!(sign_in_failed, why)
}

async fn sign_in(
    port: &impl Port,
    node: &[u8],
    way: &WayToAdd,
    names_providers: bool,
    given: Given,
    action: &Action,
) -> Result<Selected, Refused> {
    let drawn = call::random(port, SEALING).await?;
    let body = model_contract::sign_in::request(PROGRAM, node, &given, &drawn).map_err(unsigned)?;
    let lane = model_contract::sign_in::lane(PROGRAM);
    let answer = call::laned(port, node, lane, body).await?;
    let made = abi::decode(&answer).map_err(|refusal| unsigned(refusal.sentence))?;
    let (base, kind, sealed) = match made {
        Answer::Made { base, kind, sealed } => (base, kind, sealed),
        Answer::Failed(why) => return Err(unsigned(why)),
    };
    let (node, name) = (node.to_vec(), way.way.clone());
    let op = match names_providers {
        true => model_contract::Op::Join {
            provider: way.provider.clone(),
            node,
            name,
            base,
            kind,
            sealed,
            label: None,
        },
        false => model_contract::Op::Add {
            node,
            name,
            base,
            kind,
            sealed,
        },
    };
    call::send(port, PROGRAM, &op).await?;
    ready(port, &way.provider, action).await?;
    newest(port, &way.provider).await
}

async fn signed_in(
    port: &impl Port,
    node: &[u8],
    founder: u64,
    works: Works,
    mut refused: Option<Refused>,
    action: &Action,
) -> Result<Option<Selected>, Refused> {
    let adapters = adapters(port).await?;
    // A model that tells of no adapters has no Join either: it finds the provider by the address.
    let names_providers = !adapters.is_empty();
    let products = products(ways(port).await?, &adapters);
    let mut at = At::Products;
    let mut written = Written::default();
    loop {
        let blank = match at {
            At::Way(way) => written.next(way),
            _ => None,
        };
        let Asked { begun, input } = match at {
            At::Products => {
                let held = !pooled(port).await?.is_empty();
                Asked::plain(which(&products, held, works, refused.take()))
            }
            At::Ways(product) => Asked::plain(ways_of(product, refused.take())),
            At::Way(way) => match blank.clone() {
                Some(blank) => Asked::plain(written.asking(blank, refused.take())),
                None => asking(port, way, refused.take()).await?,
            },
        };
        let (way, text) = match (call::answered(port, input).await?, at) {
            (Reply::Text(text), At::Way(way)) => (way, text),
            (Reply::Chosen(ids), _) => {
                written = Written::default();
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
                        None => refused = Some(unlisted()),
                    },
                }
                continue;
            }
            _ => continue,
        };
        if let Some(blank) = blank {
            match text.trim() {
                "" => refused = Some(say!(fill_this_in).to_owned()),
                text => written.write(blank, text),
            }
            continue;
        }
        let tried = match given(founder, way, begun.as_ref(), &written.blanks, text.trim()) {
            Ok(given) => sign_in(port, node, way, names_providers, given, action).await,
            Err(why) => Err(why),
        };
        match tried {
            Ok(model) => return Ok(Some(model)),
            Err(why) => refused = Some(why),
        }
        written.since = 0;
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
                    return Err(say!(limited_reset_not_read, provider));
                };
                return Err(say!(limited_until, provider, reset));
            }
            Availability::Limited { until: None } => {
                return Err(say!(limited_no_reset_given, provider));
            }
            Availability::Unavailable(why) => {
                return Err(say!(accounts_do_not_answer, provider, why));
            }
            Availability::Missing => {
                return Err(say!(no_account_in_the_pool, provider));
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

/// How the settings of a new agent name a provider: by the program that adapts it, where harness knows it
/// by that. The two may be of different ages, and an older harness, or an older model, knows the word alone.
async fn in_settings(
    port: &impl Port,
    provider: &str,
    adapters: &[Adapter],
) -> Result<String, Refused> {
    let mut adapts = adapters
        .iter()
        .filter(|adapter| adapter.provider == provider);
    if let Some(adapter) = adapts.find_map(|adapter| adapter.program.clone()) {
        let ask = harness_contract::ask::AccountsOf {
            provider: adapter.clone(),
        };
        let word = call::asked_where_known(port, harness_contract::PROGRAM, ask).await?;
        if word.flatten().as_deref() == Some(provider) {
            return Ok(adapter);
        }
    }
    Ok(provider.to_owned())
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
    let adapters = adapters(port).await?;
    let namings: Vec<_> = adapters
        .iter()
        .filter_map(|adapter| Some((adapter.provider.clone(), adapter.naming.0.clone()?)))
        .collect();
    let newest = naming::newest(&models, &namings);
    let newest = newest.ok_or_else(|| say!(no_model_listed_yet, provider))?;
    Ok(Selected {
        provider: in_settings(port, provider, &adapters).await?,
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
    if let Some(provider) = answering.first() {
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
    founder: u64,
    works: Works,
    action: &Action,
) -> Result<Option<Selected>, Refused> {
    let refused = match pool(port, action).await? {
        Pool::Answers(model) => return Ok(Some(model)),
        Pool::Refuses(why) => Some(why),
        Pool::Empty => None,
    };
    signed_in(port, node, founder, works, refused, action).await
}
