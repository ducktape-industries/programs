//! The model accounts model holds on chain, each provider's in the order model asks them, as model's
//! Status tells them, and the form that adds one by the ways model's Ways lists: what the person
//! gives, sealed to the chosen node, made into an account on model's sign-in lane, sent as Register.
use std::collections::BTreeMap;

use halo_contract as halo;
use model_contract::sign_in::{Answer, Begun, DRAWN, Given, Offered, Opening, SEALING};
use serde::{Deserialize, Serialize};
use view::host::all_pages;
use view::methods::{
    CallLane, CatchAsk, ChainStorage, HostRandom, LaneCall, LinkCatch, Submit, refusal,
    storage::StorageAsk,
};
use view::prelude::*;

use crate::words::Told;
use crate::{Models, applied, page};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Chosen {
    pub provider: String,
    pub way: String,
}

impl Chosen {
    pub(crate) fn of(offered: &Offered) -> Chosen {
        Chosen {
            provider: offered.provider.clone(),
            way: offered.way.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct To {
    pub provider: String,
    pub name: String,
    pub node: Vec<u8>,
    pub program: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Login {
    pub chosen: Chosen,
    pub to: To,
    pub begun: Begun,
    pub opening: Opening,
}

impl Login {
    fn given(&self, returned: &str) -> Result<Given, String> {
        let (chosen, to) = (&self.chosen, &self.to);
        self.begun
            .given(&chosen.provider, &chosen.way, &to.name, returned)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub accounts: Vec<Told>,
    pub orders: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ModelNodes {
    pub nodes: Vec<Vec<u8>>,
    pub owners: BTreeMap<Vec<u8>, u64>,
    pub here: Option<Vec<u8>>,
    pub runs_as: Option<String>,
    pub catches: bool,
    pub ways: Vec<Offered>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AccountsDraft {
    pub chosen: Chosen,
    pub node: Option<Vec<u8>>,
    pub label: TextField,
    #[serde(skip)]
    pub key: TextField,
    #[serde(skip)]
    pub pasted: TextField,
    pub shown: bool,
    pub again: Option<To>,
    pub problem: Option<String>,
    #[serde(skip)]
    pub login: Option<Login>,
    #[serde(skip)]
    pub held: Reread<Held>,
    #[serde(skip)]
    pub model_nodes: Reread<ModelNodes>,
    #[serde(skip)]
    pub sending: Option<Task<()>>,
    #[serde(skip)]
    pub catching: Option<Task<()>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    Toggle,
    Provider(usize),
    Way(usize),
    Node(usize),
    Add,
    Again(model_contract::Account),
    Open,
    Finish,
    Returned(Result<String, String>),
    Remove(String, String),
    Rename(model_contract::Registered, String),
    Move(String, String, u64),
    Done(Result<Option<Login>, String>),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Step {
    Begin {
        chosen: Chosen,
        to: To,
    },
    Make {
        given: Given,
        to: To,
        label: Option<String>,
    },
    Op(model_contract::Op),
}

#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Stay,
    Send(Box<Step>),
    Open(String),
    Catch(CatchAsk),
    Reread,
}

impl AccountsDraft {
    fn named(&self, chosen: &Chosen, me: u64) -> String {
        let stem = format!("{}-{me}-", chosen.way);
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

    pub(crate) fn ways(&self) -> &[Offered] {
        self.model_nodes
            .ready()
            .map_or(&[][..], |placed| placed.ways.as_slice())
    }

    pub(crate) fn offered(&self) -> Option<&Offered> {
        let ways = self.ways();
        let (provider, way) = (&self.chosen.provider, &self.chosen.way);
        let chosen = ways
            .iter()
            .find(|offered| &offered.provider == provider && &offered.way == way);
        let same = || ways.iter().find(|offered| &offered.provider == provider);
        chosen.or_else(same).or_else(|| ways.first())
    }

    pub(crate) fn providers(&self) -> Vec<&Offered> {
        let mut providers: Vec<&Offered> = Vec::new();
        for offered in self.ways() {
            if !providers
                .iter()
                .any(|seen| seen.provider == offered.provider)
            {
                providers.push(offered);
            }
        }
        providers
    }

    pub(crate) fn provider_ways(&self) -> Vec<&Offered> {
        let Some(chosen) = self.offered() else {
            return Vec::new();
        };
        let ways = self.ways().iter();
        ways.filter(|offered| offered.provider == chosen.provider)
            .collect()
    }

    fn again_of(&self, account: &model_contract::Account) -> Option<Chosen> {
        let ways = self.ways().iter();
        let plan = ways
            .filter(|offered| offered.provider == account.provider)
            .find(|offered| offered.plan)?;
        Some(Chosen::of(plan))
    }

    pub(crate) fn nodes(&self) -> &[Vec<u8>] {
        self.model_nodes
            .ready()
            .map_or(&[][..], |placed| placed.nodes.as_slice())
    }

    pub(crate) fn chosen_node(&self) -> Option<Vec<u8>> {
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

    fn catches(&self) -> bool {
        self.model_nodes
            .ready()
            .is_some_and(|placed| placed.catches)
    }

    fn chosen_to_add(&self) -> Result<(Vec<u8>, String), String> {
        match &*self.model_nodes {
            Loadable::Idle | Loadable::Loading(_) => {
                Err("Still reading which nodes run model.".into())
            }
            Loadable::Failed(refusal) => Err(design::sentence(refusal)),
            Loadable::Ready(_) | Loadable::Reloading(..) => {
                let none = "No node runs model yet, so no account can be added.";
                let node = self.chosen_node().ok_or_else(|| none.to_owned())?;
                Ok((node, self.model_program()))
            }
        }
    }

    fn given_label(&self) -> Option<String> {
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

    fn choose(&mut self, chosen: Chosen, node: Option<Vec<u8>>) {
        let shown = (self.offered().map(Chosen::of), self.chosen_node());
        self.chosen = chosen;
        self.node = node;
        if shown != (self.offered().map(Chosen::of), self.chosen_node()) {
            self.login = None;
            self.catching = None;
            self.pasted = TextField::default();
        }
    }

    fn begin(&mut self, offered: &Offered, to: To) -> Then {
        let chosen = Chosen::of(offered);
        if offered.plan {
            return Then::Send(Box::new(Step::Begin { chosen, to }));
        }
        let key = self.key.text().trim().to_owned();
        if key.is_empty() {
            self.problem = Some("Paste the API key.".into());
            return Then::Stay;
        }
        let given = Given::Key {
            provider: chosen.provider,
            way: chosen.way,
            name: to.name.clone(),
            key,
        };
        let label = self.given_label();
        Then::Send(Box::new(Step::Make { given, to, label }))
    }

    fn finish(&mut self, returned: &str) -> Then {
        let Some(login) = self.login.clone() else {
            return Then::Stay;
        };
        match login.given(returned) {
            Ok(given) => {
                self.catching = None;
                let label = self.given_label();
                Then::Send(Box::new(Step::Make {
                    given,
                    to: login.to,
                    label,
                }))
            }
            Err(problem) => {
                self.problem = Some(problem);
                Then::Stay
            }
        }
    }

    pub fn press(&mut self, press: Press, me: Option<u64>) -> Then {
        let busy = self.sending.is_some();
        if busy && !matches!(press, Press::Done(_) | Press::Returned(_)) {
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
                let Some(offered) = self
                    .providers()
                    .get(place)
                    .map(|offered| Chosen::of(offered))
                else {
                    return Then::Stay;
                };
                let kept = self.offered().map(Chosen::of);
                let chosen = match kept {
                    Some(kept) if kept.provider == offered.provider => kept,
                    _ => offered,
                };
                self.choose(chosen, self.node.clone());
                Then::Stay
            }
            Press::Way(place) => {
                let ways = self.provider_ways();
                let Some(way) = ways.get(place).map(|offered| Chosen::of(offered)) else {
                    return Then::Stay;
                };
                self.choose(way, self.node.clone());
                Then::Stay
            }
            Press::Node(place) => {
                let node = self.nodes().get(place).cloned();
                self.choose(self.chosen.clone(), node);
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
                if self.given_label().is_some_and(|label| label.is_empty()) {
                    self.problem = Some("Give the account a name.".into());
                    return Then::Stay;
                }
                let Some(offered) = self.offered().cloned() else {
                    self.problem = Some("Model offers no way to add an account.".into());
                    return Then::Stay;
                };
                let chosen = Chosen::of(&offered);
                let to = match (&self.again, me) {
                    (Some(again), _) => To {
                        node,
                        program,
                        ..again.clone()
                    },
                    (None, Some(me)) => To {
                        provider: chosen.provider.clone(),
                        name: self.named(&chosen, me),
                        node,
                        program,
                    },
                    (None, None) => {
                        self.problem = Some("Sign in to add a model account.".into());
                        return Then::Stay;
                    }
                };
                self.begin(&offered, to)
            }
            Press::Again(account) => {
                if me.is_none() {
                    self.problem = Some("Sign in to sign this account in again.".into());
                    return Then::Stay;
                }
                let Some(chosen) = self.again_of(&account) else {
                    self.problem = Some(format!("{} offers no sign-in.", account.provider));
                    return Then::Stay;
                };
                let to = To {
                    provider: account.provider,
                    name: account.name,
                    node: account.node.clone(),
                    program: self.model_program(),
                };
                self.reset(AccountsDraft {
                    chosen,
                    node: Some(account.node),
                    shown: true,
                    again: Some(to),
                    ..AccountsDraft::default()
                });
                Then::Stay
            }
            Press::Open => {
                let Some(login) = &self.login else {
                    return Then::Stay;
                };
                let Opening { url, back } = login.opening.clone();
                match !back.is_empty() && self.catches() {
                    true => Then::Catch(CatchAsk { url, back }),
                    false => Then::Open(url),
                }
            }
            Press::Finish => {
                let pasted = self.pasted.text().trim().to_owned();
                if pasted.is_empty() {
                    self.problem = Some("Paste the code the sign-in page showed.".into());
                    return Then::Stay;
                }
                self.finish(&pasted)
            }
            Press::Returned(Ok(returned)) if !busy => self.finish(&returned),
            Press::Returned(Ok(_)) => Then::Stay,
            Press::Returned(Err(problem)) => {
                self.catching = None;
                self.problem = Some(problem);
                Then::Stay
            }
            Press::Remove(provider, name) => {
                Then::Send(Box::new(Step::Op(model_contract::Op::Remove {
                    provider,
                    name,
                })))
            }
            Press::Rename(account, label) => {
                Then::Send(Box::new(Step::Op(model_contract::Op::Label {
                    account,
                    label,
                })))
            }
            Press::Move(provider, name, at) => {
                let order = model_contract::Op::Order { provider, name, at };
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

pub(crate) fn in_order(mut accounts: Vec<Told>, order: &[String]) -> Vec<Told> {
    let place = |name: &String| order.iter().position(|listed| listed == name);
    accounts.sort_by_key(|held| place(&held.account.name).unwrap_or(order.len()));
    accounts
}

pub(crate) fn moves(accounts: &[Told], orders: bool) -> Vec<[Option<u64>; 2]> {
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
    let asked = programs_contract::ask::Program(model_contract::PROGRAM.to_owned());
    let Some(running) = host.query(asked).await?.1 else {
        return Ok(ModelNodes {
            here,
            ..ModelNodes::default()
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
    let ways = host
        .query_all(|after| model_contract::ask::Ways { page: page(after) })
        .await?;
    Ok(ModelNodes {
        nodes: ordered(nodes, here.as_deref()),
        owners,
        here,
        runs_as: Some(running.program),
        catches: catches(&host).await,
        ways,
    })
}

async fn catches(host: &Host) -> bool {
    let hosted = host.hosted().await;
    hosted.is_some_and(|hosted| hosted.has(LinkCatch::KIND))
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
    let Some(group) = host.query(model_contract::ask::Owners).await? else {
        return Ok(false);
    };
    host.query(ownership_contract::ask::InGroup { group, account })
        .await
}

pub(crate) async fn held(host: Host, me: Option<u64>) -> Result<Held, Error> {
    let read = host
        .query_all(|after| model_contract::ask::Status { page: page(after) })
        .await;
    let rows = match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Vec::new(),
        read => read?,
    };
    let (limits, unreached) = match rows.is_empty() {
        true => Default::default(),
        false => (limits(&host).await?, unreached(&host).await?),
    };
    let told = rows.into_iter().map(|status| {
        let named = (status.account.provider.clone(), status.account.name.clone());
        Told::of(status, limits.get(&named), unreached.get(&named))
    });
    let told: Vec<Told> = told.collect();
    let mut accounts = Vec::with_capacity(told.len());
    for same in told.chunk_by(|one, next| one.account.provider == next.account.provider) {
        let provider = same[0].account.provider.clone();
        let order = host.query(model_contract::ask::Order { provider }).await?;
        accounts.extend(in_order(same.to_vec(), &order));
    }
    let orders = match me {
        Some(account) if !accounts.is_empty() => orders(&host, account).await?,
        _ => false,
    };
    Ok(Held { accounts, orders })
}

async fn limits(host: &Host) -> Result<BTreeMap<(String, String), model_contract::Limit>, Error> {
    let rows = host
        .query_all(|after| model_contract::ask::Limits { page: page(after) })
        .await?;
    let named = rows
        .into_iter()
        .filter_map(|row| Some(((row.provider, row.name), row.limit?)));
    Ok(named.collect())
}

async fn unreached(
    host: &Host,
) -> Result<BTreeMap<(String, String), model_contract::Unreached>, Error> {
    let rows = host
        .query_all(|after| model_contract::ask::Unreached { page: page(after) })
        .await?;
    let named = rows
        .into_iter()
        .map(|row| ((row.provider.clone(), row.name.clone()), row));
    Ok(named.collect())
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn submitted(host: &Host, op: model_contract::Op) -> Result<(), String> {
    applied(host.ask::<Submit<model_contract::Contract>>(op).await).map(drop)
}

async fn begun(host: &Host, chosen: Chosen, to: To) -> Result<Login, String> {
    let drawn = host.ask::<HostRandom>(DRAWN as u32).await.map_err(said)?;
    let begun = Begun::new(&drawn)?;
    let asked = model_contract::ask::SignIn {
        provider: chosen.provider.clone(),
        way: chosen.way.clone(),
        challenge: begun.challenge(),
        state: begun.state.clone(),
        nonce: begun.nonce.clone(),
    };
    let opened = host.query(asked).await.map_err(said)?;
    let opening = opened.ok_or_else(|| format!("model offers no sign-in called {}", chosen.way))?;
    Ok(Login {
        chosen,
        to,
        begun,
        opening,
    })
}

async fn made(
    host: &Host,
    given: &Given,
    to: &To,
) -> Result<(String, model_contract::Kind, Vec<u8>), String> {
    let drawn = host.ask::<HostRandom>(SEALING as u32).await.map_err(said)?;
    let body = model_contract::sign_in::request(&to.program, &to.node, given, &drawn)?;
    let call = LaneCall {
        node: to.node.clone(),
        lane: model_contract::sign_in::lane(&to.program),
        meta: Vec::new(),
        body,
    };
    let answer = host.ask::<CallLane>(call).await.map_err(said)?;
    let answer: Answer = borsh::from_slice(&answer)
        .map_err(|_| "the node answered something that is not a made account".to_owned())?;
    match answer {
        Answer::Made { base, kind, sealed } => Ok((base, kind, sealed)),
        Answer::Failed(why) => Err(why),
    }
}

pub(crate) async fn sent(host: Host, step: Box<Step>) -> Result<Option<Login>, String> {
    match *step {
        Step::Op(op) => submitted(&host, op).await.map(|()| None),
        Step::Begin { chosen, to } => begun(&host, chosen, to).await.map(Some),
        Step::Make { given, to, label } => {
            let (base, kind, sealed) = made(&host, &given, &to).await?;
            let (node, name) = (to.node, to.name);
            let op = match label {
                Some(label) => model_contract::Op::Register {
                    node,
                    name,
                    base,
                    kind,
                    sealed,
                    label,
                },
                None => model_contract::Op::Add {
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
        self.read_model_nodes(cx);
    }

    fn read_model_nodes(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.accounts.model_nodes,
            |_, reading| model_nodes(reading.host()),
            Self::read_model_nodes,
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
            Then::Catch(ask) => {
                let caught = cx.host().ask::<LinkCatch>(ask);
                let task = cx.land(caught, |view, caught, cx| {
                    view.press_account(Press::Returned(caught.map_err(said)), cx)
                });
                self.accounts.catching = Some(task);
            }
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
