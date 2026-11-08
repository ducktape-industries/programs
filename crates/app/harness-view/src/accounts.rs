//! The model accounts the connected node serves (`op.model_accounts`): the person's own, and for
//! the node's operator everyone's; a subscription or key added for the agents they manage or for
//! every agent (the host asks the person's yes, telling a member the operator can read it), and
//! signed in again.
use serde::{Deserialize, Serialize};
use view::methods::{
    ModelAccount, ModelAccountsAnswer, ModelAccountsAsk, ModelPlan, OpModelAccounts,
};
use view::prelude::*;

use crate::Agents;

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

    fn provider(self) -> &'static str {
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

    fn signed_in(account: &ModelAccount) -> Kind {
        match account.service.split('.').next() {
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
pub(crate) struct Start {
    pub kind: Kind,
    pub name: String,
    pub service: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Login {
    pub login: String,
    pub url: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Held {
    pub accounts: Vec<ModelAccount>,
    pub member: Option<u64>,
    pub members_add: bool,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AccountsDraft {
    pub kind: Kind,
    pub who: Who,
    pub key: TextField,
    pub pasted: TextField,
    pub shown: bool,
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
    Again(ModelAccount),
    Open,
    Finish,
    Remove(String),
    MembersAdd(bool),
    Done(Result<Option<Login>, String>),
}

pub(crate) struct Step {
    pub ask: ModelAccountsAsk,
    pub begun: Option<Start>,
}

pub(crate) enum Then {
    Stay,
    Send(Box<Step>),
    Open(String),
    Reread,
}

impl Step {
    fn asking(ask: ModelAccountsAsk) -> Box<Step> {
        Box::new(Step { ask, begun: None })
    }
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

    fn start(&self, me: u64) -> Start {
        let provider = self.kind.provider().to_owned();
        let service = match self.who {
            Who::Mine => format!("{provider}.{me}"),
            Who::Everyone => provider,
        };
        Start {
            kind: self.kind,
            name: self.named(self.kind, me),
            service,
        }
    }

    fn begin(&mut self, start: Start) -> Then {
        let Some(plan) = start.kind.plan() else {
            let key = self.key.text().trim().to_owned();
            if key.is_empty() {
                self.problem = Some("Paste the API key.".into());
                return Then::Stay;
            }
            let ask = ModelAccountsAsk::AddKey {
                name: start.name,
                service: start.service,
                key,
            };
            return Then::Send(Step::asking(ask));
        };
        let ask = ModelAccountsAsk::BeginLogin {
            plan,
            name: start.name.clone(),
            service: start.service.clone(),
        };
        Then::Send(Box::new(Step {
            ask,
            begun: Some(start),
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
                let held = std::mem::take(&mut self.held);
                *self = AccountsDraft {
                    shown,
                    held,
                    ..AccountsDraft::default()
                };
                Then::Stay
            }
            Press::Kind(place) => {
                self.kind = Kind::ALL.get(place).copied().unwrap_or_default();
                Then::Stay
            }
            Press::Who(who) => {
                self.who = who;
                Then::Stay
            }
            Press::Add => match me {
                Some(me) => {
                    let start = self.start(me);
                    self.begin(start)
                }
                None => {
                    self.problem = Some("Sign in to add a model account.".into());
                    Then::Stay
                }
            },
            Press::Again(account) => {
                let start = Start {
                    kind: Kind::signed_in(&account),
                    name: account.name,
                    service: account.service,
                };
                self.begin(start)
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
                let ask = ModelAccountsAsk::FinishLogin {
                    login: login.login,
                    pasted,
                };
                Then::Send(Step::asking(ask))
            }
            Press::Remove(name) => Then::Send(Step::asking(ModelAccountsAsk::Remove { name })),
            Press::MembersAdd(add) => {
                Then::Send(Step::asking(ModelAccountsAsk::MembersAdd { add }))
            }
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

pub(crate) async fn held(host: Host) -> Result<Held, Error> {
    let answers = host.hosted().await;
    if !answers.is_some_and(|hosted| hosted.has(OpModelAccounts::KIND)) {
        let update = "This app can't manage model accounts yet. Update it to add one here.";
        return Err(Error::new("unsupported", update));
    }
    let mut accounts = Vec::new();
    let mut after = None;
    loop {
        let ask = ModelAccountsAsk::Held { after, limit: None };
        let ModelAccountsAnswer::Held {
            accounts: page,
            next,
            member,
            members_add,
        } = host.ask::<OpModelAccounts>(ask).await?
        else {
            let unexpected = "the node answered its accounts with something else";
            return Err(view::host::malformed(unexpected.into()));
        };
        accounts.extend(page);
        if next.is_none() {
            return Ok(Held {
                accounts,
                member,
                members_add,
            });
        }
        after = next;
    }
}

fn said(error: Error) -> String {
    design::sentence(&error)
}

pub(crate) async fn sent(host: Host, step: Box<Step>) -> Result<Option<Login>, String> {
    let answer = host.ask::<OpModelAccounts>(step.ask).await.map_err(said)?;
    let ModelAccountsAnswer::Begun { login, url } = answer else {
        return Ok(None);
    };
    let Some(start) = step.begun else {
        return Err("the node began a sign-in nobody asked for".into());
    };
    Ok(Some(Login {
        login,
        url,
        name: start.name,
    }))
}

impl Agents {
    pub(crate) fn read_accounts(&mut self, cx: &mut Context<Self>) {
        let host = cx.host();
        cx.load(self, held(host), |view| &mut view.accounts.held);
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
