//! The model accounts model holds on chain, read like any program: whose each is, who uses it, and
//! whether its node took it, lapsed or failed it with its words. One added is sealed by the host for
//! the node that will hold it (`op.model_seal`) and sent as model's Add, signed by the person.
use serde::{Deserialize, Serialize};
use view::methods::{ModelPlan, ModelSealAnswer, ModelSealAsk, ModelTo, OpModelSeal, Submit};
use view::prelude::*;

use crate::{Agents, applied, read};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Kind {
    #[default]
    Claude,
    ChatGpt,
    AnthropicKey,
    OpenAiKey,
}

impl Kind {
    pub(crate) const ALL: [Kind; 4] = [
        Kind::Claude,
        Kind::ChatGpt,
        Kind::AnthropicKey,
        Kind::OpenAiKey,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Kind::Claude => "Claude subscription",
            Kind::ChatGpt => "ChatGPT subscription",
            Kind::AnthropicKey => "Anthropic API key",
            Kind::OpenAiKey => "OpenAI API key",
        }
    }

    pub(crate) fn provider(self) -> &'static str {
        match self {
            Kind::Claude | Kind::AnthropicKey => "anthropic",
            Kind::ChatGpt | Kind::OpenAiKey => "openai",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Kind::Claude => "claude",
            Kind::ChatGpt => "chatgpt",
            Kind::AnthropicKey => "anthropic-key",
            Kind::OpenAiKey => "openai-key",
        }
    }

    pub(crate) fn plan(self) -> Option<ModelPlan> {
        match self {
            Kind::Claude => Some(ModelPlan::Claude),
            Kind::ChatGpt => Some(ModelPlan::ChatGpt),
            Kind::AnthropicKey | Kind::OpenAiKey => None,
        }
    }

    fn signed_in(account: &model::Account) -> Kind {
        match account.provider.split('.').next() {
            Some("openai") => Kind::ChatGpt,
            _ => Kind::Claude,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Who {
    #[default]
    Mine,
    Everyone,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Login {
    pub login: String,
    pub url: String,
    pub to: ModelTo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Target {
    pub node: Vec<u8>,
    pub adds: model::Adds,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub accounts: Vec<model::Account>,
    pub target: Option<Target>,
}

impl Held {
    pub(crate) fn operator(&self, me: Option<u64>) -> bool {
        let owner = self.target.as_ref().map(|target| target.adds.owner);
        me.is_some() && owner == me
    }

    fn shares(&self, kind: Kind, me: Option<u64>) -> bool {
        let Some(target) = &self.target else {
            return true;
        };
        let served_to_everyone = |account: &model::Account| {
            account.node == target.node
                && account.owner.is_none()
                && account.provider == kind.provider()
        };
        self.operator(me) || self.accounts.iter().any(served_to_everyone)
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AccountsDraft {
    pub kind: Kind,
    pub who: Who,
    pub key: TextField,
    pub pasted: TextField,
    pub shown: bool,
    pub again: Option<ModelTo>,
    pub login: Option<Login>,
    pub problem: Option<String>,
    #[serde(skip)]
    pub held: Loadable<Held>,
    #[serde(skip)]
    pub sending: Option<Task<()>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Press {
    Toggle,
    Kind(usize),
    Who(Who),
    Add,
    Again(model::Account),
    Open,
    Finish,
    Remove(String, String),
    MembersAdd(bool),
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
                .any(|account| account.name == format!("{stem}{n}"))
        };
        let free = (1..).find(|n| !taken(n)).unwrap_or(1);
        format!("{stem}{free}")
    }

    fn target(&self) -> Option<Vec<u8>> {
        let held = self.held.ready()?;
        held.target.as_ref().map(|target| target.node.clone())
    }

    pub(crate) fn shares(&self, me: Option<u64>) -> bool {
        let held = self.held.ready();
        held.is_none_or(|held| held.shares(self.kind, me))
    }

    pub(crate) fn who(&self, me: Option<u64>) -> Who {
        match self.shares(me) {
            true => self.who,
            false => Who::Mine,
        }
    }

    fn choose(&mut self, kind: Kind, who: Who) {
        let changed = (kind, who) != (self.kind, self.who);
        self.kind = kind;
        self.who = who;
        if changed {
            self.login = None;
            self.pasted = TextField::default();
        }
    }

    fn to(&self, me: u64) -> ModelTo {
        let provider = self.kind.provider();
        let provider = match self.who(Some(me)) {
            Who::Mine => format!("{provider}.{me}"),
            Who::Everyone => provider.to_owned(),
        };
        ModelTo {
            provider,
            name: self.named(self.kind, me),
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
        Then::Send(Box::new(Step::Seal { ask, to, kind }))
    }

    pub fn press(&mut self, press: Press, me: Option<u64>) -> Then {
        if self.sending.is_some() && !matches!(press, Press::Done(_)) {
            return Then::Stay;
        }
        self.problem = None;
        match press {
            Press::Toggle => {
                let shown = !self.shown;
                let held = std::mem::take(&mut self.held);
                *self = AccountsDraft {
                    shown,
                    held,
                    ..AccountsDraft::default()
                };
                Then::Stay
            }
            Press::Kind(place) => {
                let kind = Kind::ALL.get(place).copied().unwrap_or_default();
                self.choose(kind, self.who);
                Then::Stay
            }
            Press::Who(who) => {
                self.choose(self.kind, who);
                Then::Stay
            }
            Press::Add => {
                let to = match (&self.again, me) {
                    (Some(again), _) => again.clone(),
                    (None, Some(me)) => self.to(me),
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
                };
                let held = std::mem::take(&mut self.held);
                *self = AccountsDraft {
                    kind,
                    shown: true,
                    again: Some(to.clone()),
                    held,
                    ..AccountsDraft::default()
                };
                self.begin(kind, to)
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
                }))
            }
            Press::Remove(provider, name) => {
                Then::Send(Box::new(Step::Op(model::Op::Remove { provider, name })))
            }
            Press::MembersAdd(add) => match self.target() {
                Some(node) => Then::Send(Box::new(Step::Op(model::Op::Members { node, add }))),
                None => Then::Stay,
            },
            Press::Done(Ok(Some(login))) => {
                self.sending = None;
                self.login = Some(login);
                Then::Stay
            }
            Press::Done(Ok(None)) => {
                let held = std::mem::take(&mut self.held);
                *self = AccountsDraft {
                    held,
                    ..AccountsDraft::default()
                };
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

pub(crate) fn target(nodes: &[(Vec<u8>, model::Adds)], me: Option<u64>) -> Option<Target> {
    let found = |admits: &dyn Fn(&model::Adds) -> bool| {
        (nodes.iter())
            .find(|(_, adds)| admits(adds))
            .map(|(node, adds)| Target {
                node: node.clone(),
                adds: adds.clone(),
            })
    };
    found(&|adds| Some(adds.owner) == me).or_else(|| found(&|adds| adds.members))
}

pub(crate) async fn held(host: Host, me: Option<u64>) -> Result<Held, Error> {
    let read = host
        .query_all(|after| model::ask::Accounts {
            page: read::page(after),
        })
        .await;
    let rows = match read {
        Err(refusal) if refusal.code == program::code::UNKNOWN_PROGRAM => Vec::new(),
        read => read?,
    };
    let accounts: Vec<model::Account> = rows.into_iter().map(|held| held.account).collect();
    let mut nodes: Vec<(Vec<u8>, model::Adds)> = Vec::new();
    let operators = accounts.iter().filter(|account| account.owner.is_none());
    for account in operators {
        let known = nodes.iter().any(|(node, _)| *node == account.node);
        if known {
            continue;
        }
        let asked = model::ask::Members {
            node: account.node.clone(),
        };
        nodes.push((account.node.clone(), host.query(asked).await?));
    }
    Ok(Held {
        target: target(&nodes, me),
        accounts,
    })
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

async fn submitted(host: &Host, op: model::Op) -> Result<(), String> {
    applied(host.ask::<Submit<model::Model>>(op).await).map(drop)
}

async fn sealed(host: &Host, ask: ModelSealAsk) -> Result<ModelSealAnswer, String> {
    let hosted = host.hosted().await;
    if !hosted.is_some_and(|hosted| hosted.has(OpModelSeal::KIND)) {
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
        Step::Seal { ask, to, kind } => {
            let ModelSealAnswer::Sealed { node, base, sealed } = sealed(&host, ask).await? else {
                return Err("the app began a sign-in nobody asked for".into());
            };
            let add = model::Op::Add {
                node,
                provider: to.provider,
                name: to.name,
                base,
                kind,
                sealed,
            };
            submitted(&host, add).await.map(|()| None)
        }
    }
}

impl Agents {
    pub(crate) fn read_accounts(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        let me = self.me;
        cx.load(self, held(host, me), |view| &mut view.accounts.held);
    }

    pub(crate) fn press_account(&mut self, press: Press, cx: &mut Context<Self>) {
        match self.accounts.press(press, self.me) {
            Then::Stay => {}
            Then::Open(url) => cx.host().open_link(&url),
            Then::Reread => self.read_accounts(cx),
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
