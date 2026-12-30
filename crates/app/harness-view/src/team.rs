//! Setting up the team a new network starts with, on one whose harness runs no agent: what its
//! members answer with, picked as any agent's is, then starting-team's plan as one `op.bulk` the
//! reader confirms once, and chief told once it has landed, in the language the reader reads. What the
//! plan rests on is read while the page stands, so the press waits for nothing but its files on their way.
use std::rc::Rc;

use harness_contract::Thinking;
use serde::{Deserialize, Serialize};
use starting_team::{Ground, Model, Plan, Reader};
use view::methods::{BlobBody, BulkFill, BulkStep, NewBlob, PutBlobs, decode};
use view::prelude::*;

use crate::sends::{self, Sent, Undone};
use crate::ui::model_pick::{Picked, newest};
use crate::{Agents, Screen};

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct State {
    provider: Option<String>,
    model: Option<String>,
    pub thinking: Option<Thinking>,
    #[serde(skip)]
    ground: Reread<Ground>,
    #[serde(skip)]
    problem: Option<String>,
    #[serde(skip)]
    pub sending: Option<Rc<Sent>>,
}

impl State {
    pub fn verbs() -> [&'static str; 3] {
        [say!(set_up_team), say!(try_again), say!(setting_up)]
    }

    /// Why the team was not set up, or can't be yet.
    pub fn problem(&self) -> Option<String> {
        let unread = || self.ground.unread().map(design::sentence);
        self.problem.clone().or_else(unread)
    }

    pub fn takes_a_press(&self) -> bool {
        self.ground.ready().is_some() || self.ground.unread().is_some()
    }

    pub fn is_busy(&self) -> bool {
        self.sending.is_some() || self.ground.is_tried()
    }

    pub fn verb(&self) -> &'static str {
        let [rests, again, goes] = Self::verbs();
        match (&self.sending, self.problem()) {
            (Some(_), _) => goes,
            (None, Some(_)) => again,
            (None, None) => rests,
        }
    }
}

struct Network(Host);

impl Reader for Network {
    type Refused = Error;

    async fn asked<A: program::Ask + 'static>(&self, ask: A) -> Result<A::Reply, Error> {
        self.0.query(ask).await
    }
}

fn said(refusal: Error) -> String {
    design::sentence(&refusal)
}

async fn bundle(host: &Host, plan: &Plan) -> Result<Vec<BulkStep>, String> {
    let of_kind = |kind: &'static str| {
        move |bytes| NewBlob {
            kind: kind.to_owned(),
            body: BlobBody::Bytes(bytes),
        }
    };
    let chunks = starting_team::chunks(&plan.files).into_iter();
    let chunks = chunks.map(of_kind(files_trait::BLOB_KIND));
    let pictures = starting_team::pictures().into_iter();
    let pictures = pictures.map(of_kind(starting_team::PICTURE));
    let written = chunks.len();
    let blobs = chunks.chain(pictures).collect();
    let held = host.put(PutBlobs { blobs }).await.map_err(said)?;
    let mut held = held.into_iter().map(abi::BlobId::Sha256);
    let chunks = held.by_ref().take(written).collect();
    let steps = plan.steps(chunks, held.collect())?;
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

async fn set_up(host: &Host, plan: Plan) -> Result<Made, Undone> {
    let steps = bundle(host, &plan).await?;
    let outputs = sends::output(
        sends::steps(host, steps).await,
        say!(look_for_chief_among_agents),
    )?;
    let outputs: Vec<Vec<u8>> = decode(&outputs)?;
    Ok(starting_team::made(&outputs)?)
}

impl Agents {
    pub(crate) fn start_team(&mut self, cx: &mut Context<Self>) {
        self.team = State::default();
        self.go(Screen::Team, cx);
    }

    /// Reads what the team is set up on while its page stands, and forgets it with the page.
    pub(crate) fn follow_team(&mut self, cx: &mut Context<Self>) {
        match self.active_screen() {
            Screen::Team if self.team.ground.rests() => self.read_ground(cx),
            Screen::Team => {}
            _ => self.team.ground = Reread::default(),
        }
    }

    fn read_ground(&mut self, cx: &mut Context<Self>) {
        cx.reread(
            self,
            |view| &mut view.team.ground,
            |_, reading| {
                let network = Network(reading.host());
                async move { starting_team::ground(&network).await }
            },
            Self::read_ground,
        );
    }

    pub(crate) fn team_provider(&self) -> Option<String> {
        let offers = self.offers();
        let held = offers.providers.ready()?;
        let picked = self.team.provider.as_deref();
        let kept = picked.and_then(|picked| held.iter().find(|held| held.is_named_by(picked)));
        let answering = held.iter().find(|held| held.serving > 0);
        let provider = kept.or(answering).or(held.first())?;
        Some(provider.in_settings.clone())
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
            .or_else(|| newest(&offers, offered))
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

    pub(crate) fn set_up_team(&mut self, cx: &mut Context<Self>) {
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
        if self.team.ground.unread().is_some() {
            self.team.ground.try_anew();
            return self.read_ground(cx);
        }
        let Some(ground) = self.team.ground.ready() else {
            return;
        };
        let plan = ground.plan(&Model {
            provider,
            id,
            thinking: self.team.thinking,
        });
        self.team.problem = None;
        let sent = Rc::new(Sent {
            doing: say!(setting_up_team).to_owned(),
            from: self.screen,
            asks: None,
        });
        self.team.sending = Some(sent.clone());
        let host = cx.host();
        let work = async move { set_up(&host, plan).await };
        cx.hear(work, move |view, made, cx| {
            view.team_answered(&sent, made, founder, cx);
        })
        .detach();
        cx.notify();
    }

    fn team_answered(
        &mut self,
        sent: &Rc<Sent>,
        made: Result<Made, Undone>,
        founder: u64,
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
                self.greet(&made, founder, cx);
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

    fn greet(&mut self, made: &[(&'static str, u64)], founder: u64, cx: &mut Context<Self>) {
        let Some(&(name, chief)) = made.first() else {
            return;
        };
        let greeting = starting_team::first_greeting(chief, founder, None);
        let host = cx.host();
        let told = async move { sends::op::<starting_team::Greeted>(&host, greeting).await };
        cx.hear(told, move |view, told, cx| {
            if let Err(Undone::Because(problem)) = told {
                let room = starting_team::ONBOARDING.room;
                view.notice = Some(say!(team_is_set_up_but, name, problem, room));
                cx.notify();
            }
        })
        .detach();
    }
}
