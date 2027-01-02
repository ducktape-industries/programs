//! What the network holds of model (`Served`): its accounts, each provider's in the order model asks
//! them, the nodes that run it and the ways it offers; and the form that adds an account (`Adding`):
//! what the person gives, sealed to the chosen node, made into an account on model's sign-in lane.
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use abi::open::Open;
use computers_view::Door;
use futures::future::try_join_all;
use halo_role as halo;
use model_contract::sign_in::{Answer, Begun, Blank, DRAWN, Given, Opening, SEALING, WayToAdd};
use ownership_role::{WhichGroup, WhichMembers};
use serde::{Deserialize, Serialize};
use view::host::all_pages;
use view::methods::{CallLane, CatchAsk, HaloAt, HostRandom, LaneCall, LinkCatch};
use view::prelude::*;

use crate::words::{self, Told};
use crate::{Models, Picking};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Chosen {
    pub provider: String,
    pub way: String,
}

impl Chosen {
    pub(crate) fn of(offered: &WayToAdd) -> Chosen {
        Chosen {
            provider: offered.provider.clone(),
            way: offered.way.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct To {
    pub owner: u64,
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
        let Chosen { provider, way } = &self.chosen;
        let To { owner, name, .. } = &self.to;
        self.begun.given(*owner, provider, way, name, returned)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub accounts: Vec<Told>,
    pub orders: bool,
    /// The soonest time the clock alone makes a word of theirs another (`words::turns_at`).
    pub turns_at: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ModelNodes {
    /// Those that let model do what an account added here needs.
    pub nodes: Vec<Vec<u8>>,
    pub owners: BTreeMap<Vec<u8>, u64>,
    pub runs_as: Option<String>,
    pub catches: bool,
    pub ways: Vec<WayToAdd>,
}

/// What the network holds, as the page and the form that adds to it both read it.
#[derive(Default)]
pub(crate) struct Served {
    pub held: Reread<Held>,
    pub model_nodes: Reread<ModelNodes>,
    pub here: Reread<Door>,
}

impl Served {
    pub(crate) fn accounts(&self) -> &[Told] {
        let held = self.held.ready();
        held.map_or(&[][..], |held| held.accounts.as_slice())
    }

    pub(crate) fn ways(&self) -> impl Iterator<Item = &WayToAdd> {
        let placed = self.model_nodes.ready().into_iter();
        placed.flat_map(|placed| &placed.ways)
    }

    pub(crate) fn providers(&self) -> Vec<&WayToAdd> {
        let mut providers: Vec<&WayToAdd> = Vec::new();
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

    /// The nodes that can hold an account, the app's own first.
    pub(crate) fn nodes(&self) -> Vec<Vec<u8>> {
        let placed = self.model_nodes.ready();
        placed.map_or_else(Vec::new, |placed| {
            ordered(placed.nodes.clone(), self.here())
        })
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

    fn free_name(&self, chosen: &Chosen, me: u64) -> String {
        let stem = stem(&chosen.way, me);
        let taken = |n: &usize| {
            let mut held = self.accounts().iter();
            held.any(|row| row.account.name == format!("{stem}{n}"))
        };
        let free = (1..).find(|n| !taken(n)).unwrap_or(1);
        format!("{stem}{free}")
    }
}

/// What the name of an account that came by a way opens with.
fn stem(way: &str, owner: u64) -> String {
    format!("{way}-{owner}-")
}

/// The form that adds an account or signs one in again. It holds what it asks for, so closing it ends
/// that.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Adding {
    pub chosen: Chosen,
    pub node: Option<Vec<u8>>,
    pub label: TextField,
    pub filled: RefCell<BTreeMap<String, TextField>>,
    #[serde(skip)]
    pub key: TextField,
    #[serde(skip)]
    pub pasted: TextField,
    pub again: Option<To>,
    #[serde(skip)]
    pub login: Option<Login>,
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
}

#[derive(Debug, PartialEq)]
pub(crate) enum Then {
    Stay,
    Ask(Box<Step>),
    Open(String),
    Catch(CatchAsk),
}

/// What a step came to: the sign-in begun, or the write that adds the account made.
pub(crate) enum Stepped {
    Begun(Box<Login>),
    Made(model_contract::Op),
}

/// A field the form needs a person to fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Needed {
    Name,
    /// What the way asks for beside the key, by its place.
    Blank(usize),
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
            Problem::Empty(Needed::Name) => say!(give_account_name),
            Problem::Empty(Needed::Blank(_)) => say!(fill_this_in),
            Problem::Empty(Needed::Key) => say!(paste_api_key),
            Problem::Empty(Needed::Code) => say!(paste_code_sign_in_page),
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
        let ways = || {
            let ways = served.ways();
            ways.filter(|way| way.provider == account.provider)
        };
        let named = |way: &&WayToAdd| account.name.starts_with(&stem(&way.way, account.owner));
        let alike = |way: &&WayToAdd| way.signs_in() == signs_in;
        let way = ways().find(named).or_else(|| ways().find(alike));
        let way = way.ok_or_else(|| match signs_in {
            true => say!(provider_offers_no_sign_in, provider = account.provider),
            false => say!(provider_takes_no_key, provider = account.provider),
        })?;
        let chosen = Chosen::of(way);
        let to = To {
            owner: account.owner,
            provider: account.provider,
            name: account.name,
            node: account.node.clone(),
            program: served.model_program(),
        };
        Ok(Adding {
            chosen,
            node: Some(account.node),
            again: Some(to),
            ..Adding::default()
        })
    }

    pub(crate) fn offered<'a>(&self, served: &'a Served) -> Option<&'a WayToAdd> {
        let (provider, way) = (&self.chosen.provider, &self.chosen.way);
        let chosen =
            (served.ways()).find(|offered| &offered.provider == provider && &offered.way == way);
        let same = || served.ways().find(|offered| &offered.provider == provider);
        chosen.or_else(same).or_else(|| served.ways().next())
    }

    pub(crate) fn provider_ways<'a>(&self, served: &'a Served) -> Vec<&'a WayToAdd> {
        let Some(chosen) = self.offered(served) else {
            return Vec::new();
        };
        let ways = served.ways();
        ways.filter(|offered| offered.provider == chosen.provider)
            .collect()
    }

    pub(crate) fn chosen_node(&self, served: &Served) -> Option<Vec<u8>> {
        let nodes = served.nodes();
        let kept = self.node.clone().filter(|node| nodes.contains(node));
        kept.or_else(|| nodes.first().cloned())
    }

    fn chosen_to_add(&self, served: &Served) -> Result<(Vec<u8>, String), String> {
        match &*served.model_nodes {
            Loadable::Idle | Loadable::Loading(_) => {
                Err(say!(still_reading_which_nodes_run).into())
            }
            Loadable::Failed(refusal) => Err(design::sentence(refusal)),
            Loadable::Ready(_) | Loadable::Reloading(..) => {
                let node = self.chosen_node(served);
                let node = node.ok_or_else(|| say!(no_node_runs_model_yet).to_owned())?;
                Ok((node, served.model_program()))
            }
        }
    }

    fn given_label(&self) -> Option<String> {
        match self.again {
            Some(_) => None,
            None => Some(self.label.text().trim().to_owned()),
        }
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
            self.login = None;
            self.catching = None;
            self.pasted = TextField::default();
        }
    }

    fn add(&self, served: &Served, me: Option<u64>) -> Result<Then, Problem> {
        let (node, program) = self.chosen_to_add(served)?;
        let label = self.given_label();
        if label.as_ref().is_some_and(String::is_empty) {
            return Err(Problem::Empty(Needed::Name));
        }
        let offered = self.offered(served);
        let offered = offered.ok_or(say!(model_offers_no_way_to))?;
        let chosen = Chosen::of(offered);
        let to = match (&self.again, me) {
            (Some(again), _) => To {
                node,
                program,
                ..again.clone()
            },
            (None, Some(me)) => To {
                owner: me,
                provider: chosen.provider.clone(),
                name: served.free_name(&chosen, me),
                node,
                program,
            },
            (None, None) => return Err(say!(to_add_model_account_create).into()),
        };
        if offered.signs_in() {
            return Ok(Then::Ask(Box::new(Step::Begin { chosen, to })));
        }
        let blanks = self.filled(offered)?;
        let key = self.key.text().trim().to_owned();
        if key.is_empty() {
            return Err(Problem::Empty(Needed::Key));
        }
        let Chosen { provider, way } = &chosen;
        let given = Given::key(to.owner, provider, way, &to.name, &key, blanks);
        Ok(Then::Ask(Box::new(Step::Make { given, to, label })))
    }

    /// What a way asks for beside the key, each with the field it is typed in.
    pub(crate) fn blanks(&self, way: &WayToAdd) -> Vec<(Blank, TextField)> {
        let mut filled = self.filled.borrow_mut();
        let field = |blank: Blank| {
            let of = format!("{}/{}", way.way, blank.name);
            let field = filled.entry(of).or_default().clone();
            (blank, field)
        };
        way.blanks().into_iter().map(field).collect()
    }

    fn filled(&self, way: &WayToAdd) -> Result<Vec<(String, String)>, Problem> {
        let asked = self.blanks(way).into_iter().enumerate();
        let filled = asked.map(|(place, (blank, field))| {
            let typed = field.text().trim().to_owned();
            match typed.is_empty() {
                true => Err(Problem::Empty(Needed::Blank(place))),
                false => Ok((blank.name, typed)),
            }
        });
        filled.collect()
    }

    fn open(&self, served: &Served) -> Then {
        let Some(login) = &self.login else {
            return Then::Stay;
        };
        let Opening { url, back } = login.opening.clone();
        match !back.is_empty() && served.catches() {
            true => Then::Catch(CatchAsk { url, back }),
            false => Then::Open(url),
        }
    }

    fn finish(&mut self, returned: &str) -> Result<Then, Problem> {
        let Some(login) = &self.login else {
            return Ok(Then::Stay);
        };
        let given = login.given(returned)?;
        let to = login.to.clone();
        self.catching = None;
        let label = self.given_label();
        Ok(Then::Ask(Box::new(Step::Make { given, to, label })))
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
                let node = served.nodes().get(place).cloned();
                self.choose(self.chosen.clone(), node, served);
            }
            Press::Add => return self.add(served, me),
            Press::Open => return Ok(self.open(served)),
            Press::Finish => {
                let pasted = self.pasted.text().trim().to_owned();
                if pasted.is_empty() {
                    return Err(Problem::Empty(Needed::Code));
                }
                return self.finish(&pasted);
            }
            Press::Returned(Ok(returned)) => return self.finish(&returned),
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

/// The names right before and right after `account`, of its provider's accounts as they are shown.
pub(crate) fn beside<'a>(
    shown: &[&'a Told],
    account: &model_contract::Registered,
) -> [Option<&'a str>; 2] {
    let same: Vec<&str> = (shown.iter())
        .map(|held| held.account.name.as_str())
        .collect();
    let Some(place) = same.iter().position(|name| *name == account.name) else {
        return [None, None];
    };
    let before = place.checked_sub(1).map(|before| same[before]);
    [before, same.get(place + 1).copied()]
}

pub(crate) async fn model_nodes(host: Host, languages: Vec<String>) -> Result<ModelNodes, Error> {
    let asked = programs_role::ask::Program(model_contract::PROGRAM.to_owned());
    let Some(running) = host.query(asked).await?.1 else {
        return Ok(ModelNodes::default());
    };
    let slots = all_pages(|after| {
        host.query(halo::ask::Slots {
            program: running.program.clone(),
            node: None,
            taking: None,
            after,
            limit: None,
        })
    })
    .await?;
    let slots = slots.iter().filter_map(Open::read);
    let slots = slots.map(|slot| slot.placement);
    let holds = |slot: &halo::Placement| {
        let mut needs = model_contract::HOLDS_A_KEY.iter();
        needs.all(|need| slot.grants.contains(need))
    };
    let nodes: Vec<Vec<u8>> = slots.filter(holds).map(|slot| slot.node).collect();
    let listed = nodes.iter().map(|node| {
        let node = node.clone();
        let listed = host.query(halo::ask::Node { key: node.clone() });
        async move { Ok::<_, Error>(listed.await?.and_then(|listed| Some((node, listed.owner?)))) }
    });
    let ways = host.query_all(|page| model_contract::ask::WaysToAdd {
        languages: languages.clone(),
        page,
    });
    let (owners, ways) = futures::try_join!(try_join_all(listed), ways)?;
    let owners = owners.into_iter().flatten().collect();
    Ok(ModelNodes {
        nodes,
        owners,
        runs_as: Some(running.program),
        catches: catches(&host).await,
        ways: ways.iter().filter_map(Open::read).collect(),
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
    let asked = ownership_role::ask::GroupWith {
        of: WhichGroup::Number(group),
        members: WhichMembers::These(vec![account]),
    };
    let group = host.query(asked).await?.and_then(|group| group.read());
    Ok(group.is_some_and(|group| group.members.items.contains(&account)))
}

pub(crate) async fn held(host: Host, me: Option<u64>) -> Result<Held, Error> {
    let read = host
        .query_all(|page| model_contract::ask::Status { page })
        .await;
    let rows = match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Vec::new(),
        read => read?,
    };
    if rows.is_empty() {
        return Ok(Held::default());
    }
    let providers: BTreeSet<String> = (rows.iter())
        .map(|status| status.account.provider.clone())
        .collect();
    let order = providers.into_iter().map(|provider| {
        let asked = model_contract::ask::Order {
            provider: provider.clone(),
        };
        let order = host.query(asked);
        async move { Ok::<_, Error>((provider, order.await?)) }
    });
    let orders = async {
        match me {
            Some(account) => orders(&host, account).await,
            None => Ok(false),
        }
    };
    let (limits, unreached, order, orders) =
        futures::try_join!(limits(&host), unreached(&host), try_join_all(order), orders)?;
    let order: BTreeMap<String, Vec<String>> = order.into_iter().collect();
    let turns_at = rows.iter().filter_map(words::turns_at).min();
    let told = rows.into_iter().map(|status| {
        let named = (status.account.provider.clone(), status.account.name.clone());
        Told::of(status, limits.get(&named), unreached.get(&named))
    });
    let told: Vec<Told> = told.collect();
    let mut accounts = Vec::with_capacity(told.len());
    for same in told.chunk_by(|one, next| one.account.provider == next.account.provider) {
        let order = &order[&same[0].account.provider];
        accounts.extend(in_order(same.to_vec(), order));
    }
    Ok(Held {
        accounts,
        orders,
        turns_at,
    })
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
    let opening = opened.ok_or_else(|| say!(model_offers_no_sign_in, way = chosen.way))?;
    Ok(Login {
        chosen,
        to,
        begun,
        opening,
    })
}

async fn answered(host: &Host, given: &Given, to: &To) -> Result<Answer, String> {
    let drawn = host.ask::<HostRandom>(SEALING as u32).await.map_err(said)?;
    let body = model_contract::sign_in::request(&to.program, &to.node, given, &drawn)?;
    let call = LaneCall {
        node: to.node.clone(),
        lane: model_contract::sign_in::lane(&to.program),
        meta: Vec::new(),
        body,
    };
    let answer = host.ask::<CallLane>(call).await.map_err(said)?;
    borsh::from_slice(&answer).map_err(|_| say!(node_answered_no_sign_in).to_owned())
}

async fn made(
    host: &Host,
    given: &Given,
    to: &To,
) -> Result<(String, model_contract::Kind, Vec<u8>), String> {
    match answered(host, given, to).await? {
        Answer::Made { base, kind, sealed } => Ok((base, kind, sealed)),
        Answer::Failed(why) => Err(design::capital(&why)),
    }
}

pub(crate) async fn stepped(host: Host, step: Step) -> Result<Stepped, String> {
    let (given, to, label) = match step {
        Step::Begin { chosen, to } => {
            let login = begun(&host, chosen, to).await?;
            return Ok(Stepped::Begun(Box::new(login)));
        }
        Step::Make { given, to, label } => (given, to, label),
    };
    let (base, kind, sealed) = made(&host, &given, &to).await?;
    Ok(Stepped::Made(model_contract::Op::Join {
        provider: to.provider,
        node: to.node,
        name: to.name,
        base,
        kind,
        sealed,
        label,
    }))
}

impl Models {
    pub(crate) fn read_accounts(&mut self, cx: &mut Context<Self>) {
        self.read_held(cx);
        self.read_model_nodes(cx);
    }

    pub(crate) fn read_model_nodes(&mut self, cx: &mut Context<Self>) {
        cx.reread_then(
            self,
            |view| &mut view.served.model_nodes,
            |view, reading| model_nodes(reading.host(), view.languages.clone()),
            Self::read_model_nodes,
            Self::open_linked,
        );
        self.read_here(cx);
    }

    fn read_here(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.served.here,
            |_, reading| computers_view::door(reading.host(), HaloAt::Node),
            Self::read_here,
        );
    }

    /// A limit ends and an item is reset with nothing written, so no answer moves by it: once the network's
    /// time is past the soonest of them, the accounts are read again.
    pub(crate) fn time_passed(&mut self, now: u64, cx: &mut Context<Self>) {
        let turns_at = self.served.held.ready().and_then(|held| held.turns_at);
        if turns_at.is_some_and(|at| at <= now) {
            self.served.held.ask_anew();
            self.read_held(cx);
        }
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
}

#[cfg(test)]
mod tests;
