//! Setting up the team a new network starts with, on one whose harness runs no agent: what its
//! members answer with, picked as any agent's is, then starting-team's plan as one `op.bulk` the
//! reader confirms once, and chief told once it has landed, in the language the reader reads.
use std::collections::BTreeSet;
use std::rc::Rc;

use harness_contract::Thinking;
use model_wire::naming;
use serde::{Deserialize, Serialize};
use starting_team::{Model, Node, Reader, Setting};
use view::methods::{BlobBody, BulkFill, BulkStep, NewBlob, PutBlobs, decode};
use view::prelude::*;

use crate::sends::{self, Sent, Undone};
use crate::ui::model_pick::{Picked, newest};
use crate::{Agents, Screen, read, words};

pub(crate) const TITLE: &str = "Set up the team";

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    provider: Option<String>,
    model: Option<String>,
    pub thinking: Option<Thinking>,
    #[serde(skip)]
    pub problem: Option<String>,
    #[serde(skip)]
    pub sending: Option<Rc<Sent>>,
}

impl State {
    pub fn verb(&self) -> &'static str {
        match (&self.sending, &self.problem) {
            (Some(_), _) => "Setting up…",
            (None, Some(_)) => "Try again",
            (None, None) => TITLE,
        }
    }
}

struct Network<'a>(&'a Host);

impl Reader for Network<'_> {
    async fn asked<A: program::Ask + 'static>(&self, ask: A) -> Result<A::Reply, String> {
        self.0.query(ask).await.map_err(said)
    }
}

fn said(refusal: Error) -> String {
    design::sentence(&refusal)
}

async fn nodes(host: &Host) -> Result<Vec<Node>, Error> {
    let held = read::held_accounts(host).await?.into_iter();
    let keys: BTreeSet<Vec<u8>> = held.map(|held| held.account.node).collect();
    let node = |key| Node {
        key,
        reads: None,
        workspace: false,
    };
    Ok(keys.into_iter().map(node).collect())
}

struct Asked {
    network: String,
    founder: u64,
    key: Vec<u8>,
    model: Model,
}

async fn bundle(host: &Host, asked: Asked) -> Result<Vec<BulkStep>, String> {
    let setting = Setting {
        network: &asked.network,
        founder: asked.founder,
        key: &asked.key,
        model: &asked.model,
        nodes: &nodes(host).await.map_err(said)?,
        introduction: None,
    };
    let plan = starting_team::plan(&Network(host), &setting).await?;
    let blobs = starting_team::chunks(&plan.files)
        .into_iter()
        .map(|bytes| NewBlob {
            kind: files_contract::CHUNK.to_owned(),
            body: BlobBody::Bytes(bytes),
        })
        .collect();
    let held = host.put(PutBlobs { blobs }).await.map_err(said)?;
    let steps = plan.steps(held.into_iter().map(abi::BlobId::Sha256).collect())?;
    Ok(steps.into_iter().map(sent).collect())
}

fn sent(step: abi::bulk::Step) -> BulkStep {
    let fill = |fill: abi::bulk::Fill| BulkFill {
        step: fill.step,
        len: fill.len,
        at: fill.at,
    };
    BulkStep {
        target: step.target,
        body: step.payload,
        fills: step.fills.into_iter().map(fill).collect(),
    }
}

type Made = Vec<(&'static str, u64)>;

async fn set_up(host: &Host, asked: Asked) -> Result<Made, Undone> {
    const DOUBTED: &str = " Look for chief among the agents before you try again.";
    let steps = bundle(host, asked).await?;
    let outputs = sends::output(sends::steps(host, steps).await, DOUBTED)?;
    let outputs: Vec<Vec<u8>> = decode(&outputs)?;
    Ok(starting_team::made(&outputs)?)
}

impl Agents {
    pub(crate) fn start_team(&mut self, cx: &mut Context<Self>) {
        self.team = State::default();
        self.go(Screen::Team, cx);
    }

    pub(crate) fn team_provider(&self) -> Option<String> {
        let offers = self.offers();
        let held = offers.providers.ready()?;
        let picked = self.team.provider.as_ref();
        let kept = held.iter().find(|held| Some(&held.provider) == picked);
        let named = |provider: &str| held.iter().find(|held| held.provider == provider);
        let ready: Vec<&str> = (held.iter())
            .filter(|held| held.serving > 0)
            .map(|held| held.provider.as_str())
            .collect();
        let answering = naming::starts_on(&ready).and_then(named);
        let provider = kept.or(answering).or(held.first())?;
        Some(provider.provider.clone())
    }

    pub(crate) fn team_model(&self) -> Option<String> {
        let provider = self.team_provider()?;
        let offers = self.offers();
        let offered = offers.models.ready()?;
        if offered.provider != provider {
            return None;
        }
        let picked = self.team.model.as_ref();
        let kept = offered
            .models
            .iter()
            .find(|model| Some(&model.id) == picked);
        kept.map(|model| model.id.clone())
            .or_else(|| newest(offered))
    }

    pub(crate) fn pick_for_team(&mut self, picked: Picked, cx: &mut Context<Self>) {
        match picked {
            Picked::Provider(provider) => {
                self.team.provider = Some(provider);
                self.pick_provider(cx);
            }
            Picked::Model(model) => self.team.model = Some(model),
            Picked::Thinking(thinking) => self.team.thinking = thinking,
        }
        cx.notify();
    }

    pub(crate) fn set_up_team(&mut self, languages: Vec<String>, cx: &mut Context<Self>) {
        if self.team.sending.is_some() {
            return;
        }
        let answering = self.team_provider().zip(self.team_model());
        let (Some(founder), Some((provider, id))) = (self.me, answering) else {
            return;
        };
        let set_up_meanwhile =
            (self.roll().roster.ready()).is_some_and(|roster| !roster.is_empty());
        if set_up_meanwhile {
            return self.go(Screen::List, cx);
        }
        let asked = Asked {
            network: words::network(&self.chain).to_owned(),
            founder,
            key: self.signer.clone(),
            model: Model {
                provider,
                id,
                thinking: self.team.thinking,
            },
        };
        self.team.problem = None;
        let sent = Rc::new(Sent {
            doing: "Setting up the team".to_owned(),
            from: self.screen,
            asks: None,
        });
        self.team.sending = Some(sent.clone());
        let host = cx.host();
        let work = async move { set_up(&host, asked).await };
        cx.hear(work, move |view, made, cx| {
            view.team_answered(&sent, made, founder, &languages, cx);
        })
        .detach();
        cx.notify();
    }

    fn team_answered(
        &mut self,
        sent: &Rc<Sent>,
        made: Result<Made, Undone>,
        founder: u64,
        languages: &[String],
        cx: &mut Context<Self>,
    ) {
        let is_open = sends::ends(&mut self.team.sending, sent);
        let is_in_sight = is_open && self.screen == sent.from;
        match made {
            Ok(made) => {
                if is_open {
                    self.team = State::default();
                }
                if is_in_sight {
                    self.visits.replaces();
                    self.go(Screen::List, cx);
                }
                self.greet(&made, founder, languages, cx);
            }
            Err(undone) => {
                let why = undone.why();
                let is_elsewhere = !is_in_sight;
                if let Some(why) = why.as_ref().filter(|_| is_elsewhere) {
                    self.notice = Some(sent.notice(why));
                }
                if is_open {
                    self.team.problem = why;
                }
            }
        }
        cx.notify();
    }

    fn greet(
        &mut self,
        made: &[(&'static str, u64)],
        founder: u64,
        languages: &[String],
        cx: &mut Context<Self>,
    ) {
        let Some(&(name, chief)) = made.first() else {
            return;
        };
        let greeting = starting_team::first_greeting(chief, founder, languages);
        let host = cx.host();
        let told =
            async move { sends::op::<conversations_contract::Contract>(&host, greeting).await };
        cx.hear(told, move |view, told, cx| {
            if let Err(Undone::Because(problem)) = told {
                let room = starting_team::ONBOARDING.room;
                view.notice = Some(format!(
                    "The team is set up, but {name} was not told: {problem} Say hello to it in #{room}."
                ));
                cx.notify();
            }
        })
        .detach();
    }
}
