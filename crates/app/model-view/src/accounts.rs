//! The model accounts model holds on chain, each provider's in the order model asks them, as model's
//! Status tells them, and the form that adds one: sealed by the host for the node the person chose,
//! sent as model's Register under the name they gave it, or as Add when one signs in again.
use std::collections::BTreeMap;

use halo_contract as halo;
use serde::{Deserialize, Serialize};
use view::host::all_pages;
use view::methods::{
    ChainStorage, ModelPlan, ModelSealAnswer, ModelSealAsk, ModelTo, OpModelSeal, Submit, refusal,
    storage::StorageAsk,
};
use view::prelude::*;

use crate::{Models, applied, page};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Kind {
    #[default]
    Claude,
    ChatGpt,
    AnthropicKey,
    OpenAiKey,
    GoogleKey,
    GoogleAiUltra,
}

impl Kind {
    pub(crate) const ALL: [Kind; 6] = [
        Kind::Claude,
        Kind::ChatGpt,
        Kind::AnthropicKey,
        Kind::OpenAiKey,
        Kind::GoogleKey,
        Kind::GoogleAiUltra,
    ];

    pub(crate) fn way(self) -> &'static str {
        match self {
            Kind::Claude => "Claude subscription",
            Kind::ChatGpt => "ChatGPT subscription",
            Kind::AnthropicKey | Kind::OpenAiKey => "API key",
            Kind::GoogleKey => "Gemini API key",
            Kind::GoogleAiUltra => "Google AI Ultra plan",
        }
    }

    pub(crate) fn providers() -> Vec<&'static str> {
        let mut providers = Vec::new();
        for kind in Kind::ALL {
            if !providers.contains(&kind.provider()) {
                providers.push(kind.provider());
            }
        }
        providers
    }

    pub(crate) fn of(provider: &str) -> impl Iterator<Item = (usize, Kind)> + '_ {
        let ways = Kind::ALL.into_iter().enumerate();
        ways.filter(move |(_, kind)| kind.provider() == provider)
    }

    pub(crate) fn provider(self) -> &'static str {
        match self {
            Kind::Claude | Kind::AnthropicKey => "anthropic",
            Kind::ChatGpt | Kind::OpenAiKey => "openai",
            Kind::GoogleKey | Kind::GoogleAiUltra => "google",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::ChatGpt => "chatgpt",
            Kind::AnthropicKey => "anthropic-key",
            Kind::OpenAiKey => "openai-key",
            Kind::GoogleKey => "gemini-key",
            Kind::GoogleAiUltra => "google-ai-ultra",
        }
    }

    pub(crate) fn plan(self) -> Option<ModelPlan> {
        match self {
            Kind::Claude => Some(ModelPlan::Claude),
            Kind::ChatGpt => Some(ModelPlan::ChatGpt),
            Kind::GoogleAiUltra => Some(ModelPlan::GoogleAiUltra),
            Kind::AnthropicKey | Kind::OpenAiKey | Kind::GoogleKey => None,
        }
    }

    fn signed_in(account: &model::Account) -> Kind {
        match account.provider.split('.').next() {
            Some("openai") => Kind::ChatGpt,
            Some("google") => Kind::GoogleAiUltra,
            _ => Kind::Claude,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Login {
    pub login: String,
    pub url: String,
    pub to: ModelTo,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub accounts: Vec<model::AccountStatus>,
    pub limits: BTreeMap<(String, String), model::Limit>,
    pub orders: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ModelNodes {
    pub nodes: Vec<Vec<u8>>,
    pub owners: BTreeMap<Vec<u8>, u64>,
    pub here: Option<Vec<u8>>,
    pub runs_as: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AccountsDraft {
    pub kind: Kind,
    pub node: Option<Vec<u8>>,
    pub label: TextField,
    pub key: TextField,
    pub pasted: TextField,
    pub shown: bool,
    pub again: Option<ModelTo>,
    pub login: Option<Login>,
    pub problem: Option<String>,
    #[serde(skip)]
    pub held: Reread<Held>,
    #[serde(skip)]
    pub model_nodes: Loadable<ModelNodes>,
    #[serde(skip)]
    pub sending: Option<Task<()>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    Toggle,
    Provider(usize),
    Kind(usize),
    Node(usize),
    Add,
    Again(model::Account),
    Open,
    Finish,
    Remove(String, String),
    Rename(model::Registered, String),
    Move(String, String, u64),
    Done(Result<Option<Login>, String>),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Begin {
        plan: ModelPlan,
        to: ModelTo,
    },
    Seal {
        ask: ModelSealAsk,
        to: ModelTo,
        kind: model::Kind,
        label: Option<String>,
    },
    Op(model::Op),
}

pub(crate) enum Then {
    Stay,
    Send(Box<Step>),
    Open(String),
    Reread,
}

impl AccountsDraft {
    fn named(&self, kind: Kind, me: u64) -> String {
        let stem = format!("{}-{me}-", kind.word());
        let held = self
            .held
            .ready()
            .map_or(&[][..], |held| held.accounts.as_slice());
        let taken = |n: &usize| {
            held.iter()
                .any(|row| row.account.name == format!("{stem}{n}"))
        };
        let free = (1..).find(|n| !taken(n)).unwrap_or(1);
        format!("{stem}{free}")
    }

    pub(crate) fn nodes(&self) -> &[Vec<u8>] {
        self.model_nodes
            .ready()
            .map_or(&[][..], |placed| placed.nodes.as_slice())
    }

    pub(crate) fn chosen(&self) -> Option<Vec<u8>> {
        let nodes = self.nodes();
        let kept = self.node.clone().filter(|node| nodes.contains(node));
        kept.or_else(|| nodes.first().cloned())
    }

    fn model_program(&self) -> String {
        self.model_nodes
            .ready()
            .and_then(|placed| placed.runs_as.clone())
            .unwrap_or_default()
    }

    fn chosen_to_add(&self) -> Result<(Vec<u8>, String), String> {
        match &self.model_nodes {
            Loadable::Idle | Loadable::Loading(_) => {
                Err("Still reading which nodes run model.".into())
            }
            Loadable::Failed(refusal) => Err(design::sentence(refusal)),
            Loadable::Ready(_) | Loadable::Reloading(..) => {
                let none = "No node runs model yet, so no account can be added.";
                let node = self.chosen().ok_or_else(|| none.to_owned())?;
                Ok((node, self.model_program()))
            }
        }
    }

    fn given(&self) -> Option<String> {
        match self.again {
            Some(_) => None,
            None => Some(self.label.text().trim().to_owned()),
        }
    }

    fn reset(&mut self, draft: AccountsDraft) {
        let held = std::mem::take(&mut self.held);
        let model_nodes = std::mem::take(&mut self.model_nodes);
        *self = AccountsDraft {
            held,
            model_nodes,
            ..draft
        };
    }

    fn choose(&mut self, kind: Kind, node: Option<Vec<u8>>) {
        let changed = (kind, &node) != (self.kind, &self.node);
        self.kind = kind;
        self.node = node;
        if changed {
            self.login = None;
            self.pasted = TextField::default();
        }
    }

    fn begin(&mut self, kind: Kind, to: ModelTo) -> Then {
        if let Some(plan) = kind.plan() {
            return Then::Send(Box::new(Step::Begin { plan, to }));
        }
        let key = self.key.text().trim().to_owned();
        if key.is_empty() {
            self.problem = Some("Paste the API key.".into());
            return Then::Stay;
        }
        let ask = ModelSealAsk::Key {
            key,
            to: to.clone(),
        };
        let kind = model::Kind::Key;
        let label = self.given();
        Then::Send(Box::new(Step::Seal {
            ask,
            to,
            kind,
            label,
        }))
    }

    pub fn press(&mut self, press: Press, me: Option<u64>) -> Then {
        if self.sending.is_some() && !matches!(press, Press::Done(_)) {
            return Then::Stay;
        }
        self.problem = None;
        match press {
            Press::Toggle => {
                let shown = !self.shown;
                self.reset(AccountsDraft {
                    shown,
                    ..AccountsDraft::default()
                });
                Then::Stay
            }
            Press::Provider(place) => {
                let provider = Kind::providers().get(place).copied().unwrap_or_default();
                let kept = self.kind.provider() == provider;
                let first = Kind::of(provider).next().map(|(_, kind)| kind);
                let kind = match kept {
                    true => self.kind,
                    false => first.unwrap_or_default(),
                };
                self.choose(kind, self.node.clone());
                Then::Stay
            }
            Press::Kind(place) => {
                let kind = Kind::ALL.get(place).copied().unwrap_or_default();
                self.choose(kind, self.node.clone());
                Then::Stay
            }
            Press::Node(place) => {
                let node = self.nodes().get(place).cloned();
                self.choose(self.kind, node);
                Then::Stay
            }
            Press::Add => {
                let (node, program) = match self.chosen_to_add() {
                    Ok(recipient) => recipient,
                    Err(problem) => {
                        self.problem = Some(problem);
                        return Then::Stay;
                    }
                };
                if self.given().is_some_and(|label| label.is_empty()) {
                    self.problem = Some("Give the account a name.".into());
                    return Then::Stay;
                }
                let to = match (&self.again, me) {
                    (Some(again), _) => ModelTo {
                        node,
                        program,
                        ..again.clone()
                    },
                    (None, Some(me)) => ModelTo {
                        provider: self.kind.provider().to_owned(),
                        name: self.named(self.kind, me),
                        node,
                        program,
                    },
                    (None, None) => {
                        self.problem = Some("Sign in to add a model account.".into());
                        return Then::Stay;
                    }
                };
                self.begin(self.kind, to)
            }
            Press::Again(account) => {
                if me.is_none() {
                    self.problem = Some("Sign in to sign this account in again.".into());
                    return Then::Stay;
                }
                let kind = Kind::signed_in(&account);
                let to = ModelTo {
                    provider: account.provider,
                    name: account.name,
                    node: account.node.clone(),
                    program: self.model_program(),
                };
                self.reset(AccountsDraft {
                    kind,
                    node: Some(account.node),
                    shown: true,
                    again: Some(to),
                    ..AccountsDraft::default()
                });
                Then::Stay
            }
            Press::Open => match &self.login {
                Some(login) => Then::Open(login.url.clone()),
                None => Then::Stay,
            },
            Press::Finish => {
                let Some(login) = self.login.clone() else {
                    return Then::Stay;
                };
                let pasted = self.pasted.text().trim().to_owned();
                if pasted.is_empty() {
                    self.problem = Some("Paste the code the sign-in page showed.".into());
                    return Then::Stay;
                }
                let ask = ModelSealAsk::Finish {
                    login: login.login,
                    pasted,
                    to: login.to.clone(),
                };
                let kind = model::Kind::Grant;
                Then::Send(Box::new(Step::Seal {
                    ask,
                    to: login.to,
                    kind,
                    label: self.given(),
                }))
            }
            Press::Remove(provider, name) => {
                Then::Send(Box::new(Step::Op(model::Op::Remove { provider, name })))
            }
            Press::Rename(account, label) => {
                Then::Send(Box::new(Step::Op(model::Op::Label { account, label })))
            }
            Press::Move(provider, name, at) => {
                let order = model::Op::Order { provider, name, at };
                Then::Send(Box::new(Step::Op(order)))
            }
            Press::Done(Ok(Some(login))) => {
                self.sending = None;
                self.login = Some(login);
                Then::Stay
            }
            Press::Done(Ok(None)) => {
                self.reset(AccountsDraft::default());
                Then::Reread
            }
            Press::Done(Err(problem)) => {
                self.sending = None;
                self.problem = Some(problem);
                Then::Stay
            }
        }
    }
}

pub(crate) fn ordered(mut nodes: Vec<Vec<u8>>, here: Option<&[u8]>) -> Vec<Vec<u8>> {
    if let Some(at) = nodes.iter().position(|node| Some(node.as_slice()) == here) {
        let node = nodes.remove(at);
        nodes.insert(0, node);
    }
    nodes
}

pub(crate) fn in_order(
    mut accounts: Vec<model::AccountStatus>,
    order: &[String],
) -> Vec<model::AccountStatus> {
    let place = |name: &String| order.iter().position(|listed| listed == name);
    accounts.sort_by_key(|held| place(&held.account.name).unwrap_or(order.len()));
    accounts
}

pub(crate) fn moves(accounts: &[model::AccountStatus], orders: bool) -> Vec<[Option<u64>; 2]> {
    let mut moves = Vec::with_capacity(accounts.len());
    for same in accounts.chunk_by(|one, next| one.account.provider == next.account.provider) {
        let last = same.len() - 1;
        for place in 0..same.len() {
            let up = (orders && place > 0).then(|| place as u64 - 1);
            let down = (orders && place < last).then(|| place as u64 + 1);
            moves.push([up, down]);
        }
    }
    moves
}

pub(crate) async fn model_nodes(host: Host) -> Result<ModelNodes, Error> {
    let here = here(&host).await?;
    let asked = programs::ask::Program(model::PROGRAM.to_owned());
    let Some(running) = host.query(asked).await?.1 else {
        return Ok(ModelNodes {
            nodes: Vec::new(),
            owners: BTreeMap::new(),
            here,
            runs_as: None,
        });
    };
    let slots = all_pages(|after| {
        let asked = halo::ask::SlotsOf {
            program: running.program.clone(),
            after,
            limit: None,
        };
        let reply = host.query(asked);
        async move { reply.await.map(|(_, placements, next)| (placements, next)) }
    })
    .await?;
    let nodes: Vec<Vec<u8>> = slots.into_iter().map(|slot| slot.node).collect();
    let mut owners = BTreeMap::new();
    for node in &nodes {
        let listed = host.query(halo::ask::Node { key: node.clone() }).await?;
        if let Some(owner) = listed.and_then(|listed| listed.owner) {
            owners.insert(node.clone(), owner);
        }
    }
    Ok(ModelNodes {
        nodes: ordered(nodes, here.as_deref()),
        owners,
        here,
        runs_as: Some(running.program),
    })
}

async fn here(host: &Host) -> Result<Option<Vec<u8>>, Error> {
    let hosted = host.hosted().await;
    if !hosted.is_some_and(|hosted| hosted.has(ChainStorage::KIND)) {
        return Ok(None);
    }
    let ask = StorageAsk {
        namespace_after: None,
        namespace_limit: 0,
    };
    match host.ask::<ChainStorage>(ask).await {
        Ok(page) => Ok(Some(page.node_key)),
        Err(refused) if refused.code == refusal::UNKNOWN_REQUEST => Ok(None),
        Err(error) => Err(error),
    }
}

async fn orders(host: &Host, account: u64) -> Result<bool, Error> {
    let Some(group) = host.query(model::ask::Owners).await? else {
        return Ok(false);
    };
    host.query(ownership::ask::InGroup { group, account }).await
}

pub(crate) async fn held(host: Host, me: Option<u64>) -> Result<Held, Error> {
    let read = host
        .query_all(|after| model::ask::Status { page: page(after) })
        .await;
    let rows = match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Vec::new(),
        read => read?,
    };
    let mut accounts = Vec::with_capacity(rows.len());
    for same in rows.chunk_by(|one, next| one.account.provider == next.account.provider) {
        let provider = same[0].account.provider.clone();
        let order = host.query(model::ask::Order { provider }).await?;
        accounts.extend(in_order(same.to_vec(), &order));
    }
    let orders = match me {
        Some(account) if !accounts.is_empty() => orders(&host, account).await?,
        _ => false,
    };
    let limits = match accounts.is_empty() {
        true => BTreeMap::new(),
        false => limits(&host).await?,
    };
    Ok(Held {
        accounts,
        limits,
        orders,
    })
}

async fn limits(host: &Host) -> Result<BTreeMap<(String, String), model::Limit>, Error> {
    let rows = host
        .query_all(|after| model::ask::Limits { page: page(after) })
        .await?;
    let named = rows
        .into_iter()
        .filter_map(|row| Some(((row.provider, row.name), row.limit?)));
    Ok(named.collect())
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn submitted(host: &Host, op: model::Op) -> Result<(), String> {
    applied(host.ask::<Submit<model::Model>>(op).await).map(drop)
}

async fn sealed(host: &Host, ask: ModelSealAsk) -> Result<ModelSealAnswer, String> {
    let hosted = host.hosted().await;
    let seals = hosted
        .is_some_and(|hosted| hosted.has(OpModelSeal::KIND) && hosted.seals_for_chosen_nodes());
    if !seals {
        return Err("This app can't add model accounts yet. Update it to add one here.".into());
    }
    host.ask::<OpModelSeal>(ask).await.map_err(said)
}

pub(crate) async fn sent(host: Host, step: Box<Step>) -> Result<Option<Login>, String> {
    match *step {
        Step::Op(op) => submitted(&host, op).await.map(|()| None),
        Step::Begin { plan, to } => match sealed(&host, ModelSealAsk::Begin { plan }).await? {
            ModelSealAnswer::Begun { login, url } => Ok(Some(Login { login, url, to })),
            ModelSealAnswer::Sealed { .. } => {
                Err("the app sealed an account before its sign-in".into())
            }
        },
        Step::Seal {
            ask,
            to,
            kind,
            label,
        } => {
            let ModelSealAnswer::Sealed { node, base, sealed } = sealed(&host, ask).await? else {
                return Err("the app began a sign-in nobody asked for".into());
            };
            let name = to.name;
            let op = match label {
                Some(label) => model::Op::Register {
                    node,
                    name,
                    base,
                    kind,
                    sealed,
                    label,
                },
                None => model::Op::Add {
                    node,
                    name,
                    base,
                    kind,
                    sealed,
                },
            };
            submitted(&host, op).await.map(|()| None)
        }
    }
}

impl Models {
    pub(crate) fn read_accounts(&mut self, cx: &mut Context<Self>) {
        self.read_held(cx);
        let host = cx.host();
        cx.load_then(
            self,
            model_nodes(host),
            |view| &mut view.accounts.model_nodes,
            Self::read_names,
        );
    }

    pub(crate) fn read_held(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.accounts.held,
            |view, cx| held(cx.host(), view.me),
            Self::read_held,
            Self::read_names,
        );
    }

    pub(crate) fn press_account(&mut self, press: Press, cx: &mut Context<Self>) {
        let then = self.accounts.press(press, self.me);
        if !self.accounts.shown {
            self.picking = None;
        }
        match then {
            Then::Stay => {}
            Then::Open(url) => cx.host().open_link(&url),
            Then::Reread => {
                self.renaming = None;
                self.removing = None;
                self.read_held(cx);
            }
            Then::Send(step) => {
                let host = cx.host();
                let sending = async move { Ok::<_, Error>(sent(host, step).await) };
                let task = cx.land(sending, |view, done, cx| {
                    let done = done.map_err(said).and_then(|done| done);
                    view.press_account(Press::Done(done), cx)
                });
                self.accounts.sending = Some(task);
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
