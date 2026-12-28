//! What the network holds of model (`Served`): its accounts, each provider's in the order model asks
//! them, the nodes that run it, the ways it offers and the sign-ins this account opened; and the form
//! that adds an account (`Adding`), each press of which comes to an op, a page or a key sealed here.
use std::collections::BTreeMap;

use abi::role::halo::Capability;
use halo_contract as halo;
use hosting_view::Door;
use model_contract::Op;
use model_contract::sign_in::{
    Joining, Offered, Opening, RANDOM, SignIn, Stage, bound_to, sealed_key,
};
use serde::{Deserialize, Serialize};
use view::host::all_pages;
use view::methods::{CatchAsk, HaloAt, HostRandom, LinkCatch};
use view::prelude::*;

use crate::words::Told;
use crate::{Models, Picking};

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

/// An account the form signs in again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Again {
    pub provider: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub accounts: Vec<Told>,
    pub orders: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ModelNodes {
    pub nodes: Vec<Vec<u8>>,
    /// Those of `nodes` that let model run a command, which an account that is handed work needs.
    pub shells: Vec<Vec<u8>>,
    pub owners: BTreeMap<Vec<u8>, u64>,
    pub runs_as: Option<String>,
    pub catches: bool,
    pub ways: Vec<Offered>,
    /// The ways whose account is handed work and answers no agent's turn.
    pub handed: Vec<Offered>,
}

/// What the network holds, as the page and the form that adds to it both read it.
#[derive(Default)]
pub(crate) struct Served {
    pub held: Reread<Held>,
    pub model_nodes: Reread<ModelNodes>,
    pub here: Reread<Door>,
    /// This account's, the newest first, read while the form follows one.
    pub sign_ins: Reread<Vec<SignIn>>,
}

impl Served {
    pub(crate) fn accounts(&self) -> &[Told] {
        let held = self.held.ready();
        held.map_or(&[][..], |held| held.accounts.as_slice())
    }

    pub(crate) fn ways(&self) -> impl Iterator<Item = &Offered> {
        let placed = self.model_nodes.ready().into_iter();
        placed.flat_map(|placed| placed.ways.iter().chain(&placed.handed))
    }

    pub(crate) fn is_handed(&self, provider: &str) -> bool {
        let placed = self.model_nodes.ready();
        placed.is_some_and(|placed| placed.handed.iter().any(|way| way.provider == provider))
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

    pub(crate) fn here(&self) -> Option<&[u8]> {
        self.here.ready().and_then(Door::halo)
    }

    pub(crate) fn runs_nowhere(&self) -> bool {
        let placed = self.model_nodes.ready();
        placed.is_none_or(|placed| placed.nodes.is_empty())
    }

    fn nodes_for(&self, provider: &str) -> Vec<Vec<u8>> {
        let Some(placed) = self.model_nodes.ready() else {
            return Vec::new();
        };
        let nodes = match self.is_handed(provider) {
            true => &placed.shells,
            false => &placed.nodes,
        };
        ordered(nodes.clone(), self.here())
    }

    fn model_program(&self) -> String {
        let placed = self.model_nodes.ready();
        placed
            .and_then(|placed| placed.runs_as.clone())
            .unwrap_or_default()
    }

    fn catches(&self) -> bool {
        let placed = self.model_nodes.ready();
        placed.is_some_and(|placed| placed.catches)
    }

    fn stage(&self, number: u64) -> &Stage {
        let mut opened = self.sign_ins.ready().into_iter().flatten();
        let row = opened.find(|sign_in| sign_in.number == number);
        row.map_or(&Stage::Opening, |sign_in| &sign_in.stage)
    }

    /// Whether model let a sign-in go, which it does for newer ones of the same account alone.
    fn let_go(&self, number: u64) -> bool {
        let opened = self.sign_ins.ready().map(Vec::as_slice).unwrap_or_default();
        let is_older = opened.first().is_some_and(|newest| newest.number > number);
        is_older && !opened.iter().any(|sign_in| sign_in.number == number)
    }

    /// How a sign-in ended, once it has.
    pub(crate) fn ended(&self, number: u64) -> Option<Result<(), String>> {
        match self.stage(number) {
            Stage::SignedIn(_) => Some(Ok(())),
            Stage::Failed(why) => Some(Err(design::capital(why))),
            _ => self.let_go(number).then(|| Err(LET_GO.to_owned())),
        }
    }
}

const LET_GO: &str = "Newer sign-ins took this one's place, so it is over.";

/// The form that adds an account or signs one in again. A plan's sign-in stands on chain: the form
/// follows the one it opened by its number.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Adding {
    pub chosen: Chosen,
    pub node: Option<Vec<u8>>,
    pub label: TextField,
    #[serde(skip)]
    pub key: TextField,
    #[serde(skip)]
    pub pasted: TextField,
    pub again: Option<Again>,
    pub sign_in: Option<u64>,
    #[serde(skip)]
    pub catching: Option<Task<()>>,
    #[serde(skip)]
    pub picking: Option<Picking>,
    #[serde(skip)]
    pub search: TextField,
    #[serde(skip)]
    pub choices: UniformListScrollHandle,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    Provider(usize),
    Way(usize),
    Node(usize),
    Add,
    Open,
    Finish,
    Returned(Result<String, String>),
}

/// A key typed here, and the account it is for.
#[derive(Debug, PartialEq)]
pub(crate) struct Key {
    pub provider: String,
    pub account: Joining,
    pub node: Vec<u8>,
    pub program: String,
    pub owner: u64,
    pub key: String,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Stay,
    Write(Op),
    Seal(Box<Key>),
    Open(String),
    Catch(CatchAsk),
}

/// A field the form needs a person to fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needed {
    Name,
    Key,
    Code,
}

/// Why the form does not go on. An empty field says so where it is; the rest is said by the verbs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    Empty(Needed),
    Told(String),
}

impl Problem {
    pub(crate) fn words(&self) -> &str {
        match self {
            Problem::Empty(Needed::Name) => "Give the account a name.",
            Problem::Empty(Needed::Key) => "Paste the API key.",
            Problem::Empty(Needed::Code) => "Paste the code the sign-in page showed.",
            Problem::Told(words) => words,
        }
    }
}

impl From<String> for Problem {
    fn from(words: String) -> Problem {
        Problem::Told(words)
    }
}

impl From<&str> for Problem {
    fn from(words: &str) -> Problem {
        Problem::Told(words.to_owned())
    }
}

impl Adding {
    pub(crate) fn again(
        account: model_contract::Account,
        served: &Served,
    ) -> Result<Adding, String> {
        let signs_in = account.kind == model_contract::Kind::Grant;
        let mut ways = served.ways();
        let way = ways.find(|way| way.provider == account.provider && way.plan == signs_in);
        let way = way.ok_or_else(|| match signs_in {
            true => format!("{} offers no sign-in.", account.provider),
            false => format!("{} takes no key.", account.provider),
        })?;
        let chosen = Chosen::of(way);
        let again = Again {
            provider: account.provider,
            name: account.name,
        };
        Ok(Adding {
            chosen,
            node: Some(account.node),
            again: Some(again),
            ..Adding::default()
        })
    }

    pub(crate) fn offered<'a>(&self, served: &'a Served) -> Option<&'a Offered> {
        let (provider, way) = (&self.chosen.provider, &self.chosen.way);
        let chosen =
            (served.ways()).find(|offered| &offered.provider == provider && &offered.way == way);
        let same = || served.ways().find(|offered| &offered.provider == provider);
        chosen.or_else(same).or_else(|| served.ways().next())
    }

    pub(crate) fn provider_ways<'a>(&self, served: &'a Served) -> Vec<&'a Offered> {
        let Some(chosen) = self.offered(served) else {
            return Vec::new();
        };
        let ways = served.ways();
        ways.filter(|offered| offered.provider == chosen.provider)
            .collect()
    }

    /// The nodes that can hold the account chosen, the app's own first.
    pub(crate) fn nodes(&self, served: &Served) -> Vec<Vec<u8>> {
        let offered = self.offered(served);
        offered.map_or_else(Vec::new, |offered| served.nodes_for(&offered.provider))
    }

    pub(crate) fn chosen_node(&self, served: &Served) -> Option<Vec<u8>> {
        let nodes = self.nodes(served);
        let kept = self.node.clone().filter(|node| nodes.contains(node));
        kept.or_else(|| nodes.first().cloned())
    }

    fn chosen_to_add(&self, served: &Served) -> Result<(Vec<u8>, String), String> {
        match &*served.model_nodes {
            Loadable::Idle | Loadable::Loading(_) => {
                Err("Still reading which nodes run model.".into())
            }
            Loadable::Failed(refusal) => Err(design::sentence(refusal)),
            Loadable::Ready(_) | Loadable::Reloading(..) => {
                let none = match served.runs_nowhere() {
                    true => "No node runs model yet, so no account can be added.",
                    false => {
                        "No node that runs Model lets it run a command, which this account needs. A node's owner allows it in Nodes."
                    }
                };
                let node = self.chosen_node(served).ok_or_else(|| none.to_owned())?;
                Ok((node, served.model_program()))
            }
        }
    }

    fn joining(&self, chosen: &Chosen) -> Result<Joining, Problem> {
        if let Some(again) = &self.again {
            let name = again.name.clone();
            return Ok(Joining::Again { name });
        }
        let label = self.label.text().trim().to_owned();
        if label.is_empty() {
            return Err(Problem::Empty(Needed::Name));
        }
        let way = chosen.way.clone();
        Ok(Joining::New { way, label })
    }

    fn stage<'a>(&self, served: &'a Served) -> Option<&'a Stage> {
        self.sign_in.map(|number| served.stage(number))
    }

    /// The page to sign in on, from when its node has opened it.
    pub(crate) fn page<'a>(&self, served: &'a Served) -> Option<&'a Opening> {
        match self.stage(served)? {
            Stage::Open { page, .. } | Stage::Finishing { page, .. } => Some(page),
            Stage::Opening | Stage::SignedIn(_) | Stage::Failed(_) => None,
        }
    }

    /// Why the last code was not taken by a page that still gives another.
    pub(crate) fn refused(&self, served: &Served) -> Option<String> {
        match self.stage(served)? {
            Stage::Open { refused, .. } => refused.as_deref().map(design::capital),
            _ => None,
        }
    }

    pub(crate) fn waits_for_its_node(&self, served: &Served) -> bool {
        let stage = self.stage(served);
        matches!(stage, Some(Stage::Opening | Stage::Finishing { .. }))
    }

    pub(crate) fn sign_in_is_over(&mut self) {
        self.sign_in = None;
        self.catching = None;
        self.pasted = TextField::default();
    }

    fn choose(&mut self, chosen: Chosen, node: Option<Vec<u8>>, served: &Served) {
        let shown = |form: &Adding| {
            (
                form.offered(served).map(Chosen::of),
                form.chosen_node(served),
            )
        };
        let was = shown(self);
        self.chosen = chosen;
        self.node = node;
        if was != shown(self) {
            self.sign_in_is_over();
        }
    }

    fn add(&self, served: &Served, me: Option<u64>) -> Result<Then, Problem> {
        if self.waits_for_its_node(served) {
            return Ok(Then::Stay);
        }
        let (node, program) = self.chosen_to_add(served)?;
        let offered = self.offered(served);
        let offered = offered.ok_or("Model offers no way to add an account.")?;
        let provider = offered.provider.clone();
        let account = self.joining(&Chosen::of(offered))?;
        let owner = me.ok_or("Sign in to add a model account.")?;
        if offered.plan {
            return Ok(Then::Write(Op::OpenSignIn {
                provider,
                account,
                node: Some(node),
                helper: None,
            }));
        }
        let key = self.key.text().trim().to_owned();
        if key.is_empty() {
            return Err(Problem::Empty(Needed::Key));
        }
        Ok(Then::Seal(Box::new(Key {
            provider,
            account,
            node,
            program,
            owner,
            key,
        })))
    }

    fn open(&self, served: &Served) -> Then {
        let Some(Opening { url, back }) = self.page(served).cloned() else {
            return Then::Stay;
        };
        match !back.is_empty() && served.catches() {
            true => Then::Catch(CatchAsk { url, back }),
            false => Then::Open(url),
        }
    }

    fn finish(&mut self, returned: String, served: &Served) -> Then {
        let takes_a_code = matches!(self.stage(served), Some(Stage::Open { .. }));
        let Some(number) = self.sign_in.filter(|_| takes_a_code) else {
            return Then::Stay;
        };
        self.catching = None;
        Then::Write(Op::FinishSignIn { number, returned })
    }

    pub(crate) fn press(
        &mut self,
        press: Press,
        served: &Served,
        me: Option<u64>,
    ) -> Result<Then, Problem> {
        match press {
            Press::Provider(place) => {
                let providers = served.providers();
                let Some(offered) = providers.get(place) else {
                    return Ok(Then::Stay);
                };
                let picked = Chosen::of(offered);
                let kept = self.offered(served).map(Chosen::of);
                let kept = kept.filter(|kept| kept.provider == picked.provider);
                self.choose(kept.unwrap_or(picked), self.node.clone(), served);
            }
            Press::Way(place) => {
                let ways = self.provider_ways(served);
                let Some(offered) = ways.get(place) else {
                    return Ok(Then::Stay);
                };
                self.choose(Chosen::of(offered), self.node.clone(), served);
            }
            Press::Node(place) => {
                let node = self.nodes(served).get(place).cloned();
                self.choose(self.chosen.clone(), node, served);
            }
            Press::Add => return self.add(served, me),
            Press::Open => return Ok(self.open(served)),
            Press::Finish => {
                let pasted = self.pasted.text().trim().to_owned();
                if pasted.is_empty() {
                    return Err(Problem::Empty(Needed::Code));
                }
                return Ok(self.finish(pasted, served));
            }
            Press::Returned(Ok(returned)) => return Ok(self.finish(returned, served)),
            Press::Returned(Err(problem)) => {
                self.catching = None;
                return Err(problem.into());
            }
        }
        Ok(Then::Stay)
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

/// The names asked right before and right after `account`, of its provider's accounts in the order
/// they are asked.
pub(crate) fn beside<'a>(
    accounts: &'a [Told],
    account: &model_contract::Registered,
) -> [Option<&'a str>; 2] {
    let same: Vec<&str> = accounts
        .iter()
        .filter(|held| held.account.provider == account.provider)
        .map(|held| held.account.name.as_str())
        .collect();
    let Some(place) = same.iter().position(|name| *name == account.name) else {
        return [None, None];
    };
    let before = place.checked_sub(1).map(|before| same[before]);
    [before, same.get(place + 1).copied()]
}

pub(crate) async fn model_nodes(host: Host) -> Result<ModelNodes, Error> {
    let asked = programs_contract::ask::Program(model_contract::PROGRAM.to_owned());
    let Some(running) = host.query(asked).await?.1 else {
        return Ok(ModelNodes::default());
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
    let runs_commands = |slot: &&halo::Placement| slot.grants.contains(&Capability::Shell);
    let shells = slots.iter().filter(runs_commands);
    let shells = shells.map(|slot| slot.node.clone()).collect();
    let nodes: Vec<Vec<u8>> = slots.into_iter().map(|slot| slot.node).collect();
    let mut owners = BTreeMap::new();
    for node in &nodes {
        let listed = host.query(halo::ask::Node { key: node.clone() }).await?;
        if let Some(owner) = listed.and_then(|listed| listed.owner) {
            owners.insert(node.clone(), owner);
        }
    }
    let ways = host
        .query_all(|page| model_contract::ask::Ways { page })
        .await?;
    let handed = host
        .query_all(|page| model_contract::ask::WaysHanded {
            languages: Vec::new(),
            page,
        })
        .await?;
    Ok(ModelNodes {
        nodes,
        shells,
        owners,
        runs_as: Some(running.program),
        catches: catches(&host).await,
        ways,
        handed,
    })
}

async fn catches(host: &Host) -> bool {
    let hosted = host.hosted().await;
    hosted.is_some_and(|hosted| hosted.has(LinkCatch::KIND))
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
        .query_all(|page| model_contract::ask::Status { page })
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
        .query_all(|page| model_contract::ask::Limits { page })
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
        .query_all(|page| model_contract::ask::Unreached { page })
        .await?;
    let named = rows
        .into_iter()
        .map(|row| ((row.provider.clone(), row.name.clone()), row));
    Ok(named.collect())
}

pub(crate) fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn sign_ins(host: Host, opener: u64) -> Result<Vec<SignIn>, Error> {
    host.query(model_contract::ask::SignIns { opener }).await
}

pub(crate) async fn sealed(host: Host, typed: Key) -> Result<Op, String> {
    let random = host.ask::<HostRandom>(RANDOM as u32).await.map_err(said)?;
    let Key {
        provider,
        account,
        node,
        program,
        owner,
        key,
    } = typed;
    let bound_to = bound_to(owner, &provider);
    let sealed = sealed_key(&program, &node, bound_to, &key, &random)?;
    Ok(Op::AddKey {
        provider,
        account,
        node,
        sealed,
    })
}

impl Models {
    pub(crate) fn read_accounts(&mut self, cx: &mut Context<Self>) {
        self.read_held(cx);
        self.read_model_nodes(cx);
        self.read_sign_ins(cx);
    }

    pub(crate) fn read_model_nodes(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.served.model_nodes,
            |_, reading| model_nodes(reading.host()),
            Self::read_model_nodes,
            Self::open_linked,
        );
        self.read_here(cx);
    }

    fn read_here(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.served.here,
            |_, reading| hosting_view::door(reading.host(), HaloAt::Node),
            Self::read_here,
        );
    }

    pub(crate) fn read_held(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.served.held,
            |view, cx| held(cx.host(), view.me),
            Self::read_held,
            Self::open_linked,
        );
    }

    pub(crate) fn read_sign_ins(&mut self, cx: &mut Context<Self>) {
        let Some(opener) = self.me.filter(|_| self.is_signing_in()) else {
            self.served.sign_ins = Reread::default();
            return;
        };
        cx.reread_then(
            self,
            |view| &mut view.served.sign_ins,
            |_, reading| sign_ins(reading.host(), opener),
            Self::read_sign_ins,
            Self::sign_in_told,
        );
    }
}

#[cfg(test)]
mod tests;
