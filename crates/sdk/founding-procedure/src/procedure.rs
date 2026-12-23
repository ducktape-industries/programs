//! The pack declares the three stages it shows: what each makes, and each operation it has started.

mod call;
mod catalog;
mod folder;
mod models;
mod network;
mod owners;
mod pack;
mod setup;
mod team;
#[cfg(test)]
mod tests;

use std::future::Future;

use abi::BlobId;
use abi::founding::{Created, Opened, Part, Progress, Step};
use model_contract::PROGRAM as MODEL;
use programs_contract::Entry;

use crate::drive::{Driven, Stop};
use crate::port::{Port, Refused};

const CROSSPOND: &str = crosspond_contract::PROGRAM;
const EGRESS: &str = egress_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const OWNERSHIP: &str = ownership_contract::PROGRAM;
const PROGRAMS: &str = "programs";
const SECRETS: &str = "ducktape-industries/secrets";

struct Stages<'a, P> {
    port: &'a P,
    steps: Vec<Step>,
    current: usize,
}

impl<'a, P: Port> Stages<'a, P> {
    fn new(port: &'a P) -> Self {
        let first = format!(
            "{} introduces your team in #{}. The network opens once that message is posted.",
            team::lead(),
            team::room()
        );
        let steps = [
            (
                "The network",
                "Your node creates the network and makes your account its first validator, then starts what the network runs on, such as the model pool.".to_owned(),
            ),
            (
                "Your team",
                "Your agents get their accounts, the model they work with, their prompts and tools, and the rooms they work in.".to_owned(),
            ),
            ("First message", first),
        ]
        .into_iter()
        .map(|(title, about)| Step {
            title: title.to_owned(),
            caption: String::new(),
            progress: Progress::Waiting,
            about,
            parts: Vec::new(),
        })
        .collect();
        Self {
            port,
            steps,
            current: 0,
        }
    }

    fn show(&self) {
        self.port.show(self.steps.clone());
    }

    fn complete(&mut self) {
        let step = &mut self.steps[self.current];
        step.progress = Progress::Done;
        step.caption = String::new();
        self.current += 1;
        self.show();
    }

    fn teamless(&mut self) {
        self.steps.truncate(self.current + 1);
        self.steps[self.current].about = models::without_agents();
        self.show();
    }

    async fn run<T>(
        &mut self,
        caption: impl Into<String>,
        work: impl Future<Output = Result<T, Refused>>,
    ) -> Result<T, Refused> {
        let caption = caption.into();
        let step = &mut self.steps[self.current];
        step.caption = caption.clone();
        step.progress = Progress::Running;
        step.parts.push(Part {
            title: caption,
            progress: Progress::Running,
        });
        self.show();
        let result = work.await;
        let step = &mut self.steps[self.current];
        let ended = match result {
            Ok(_) => Progress::Done,
            Err(_) => Progress::Failed,
        };
        if let Some(part) = step.parts.last_mut() {
            part.progress = ended;
        }
        if ended == Progress::Failed {
            step.progress = Progress::Failed;
            self.show();
        }
        result
    }
}

pub async fn found(port: Driven, opened: Opened) -> Result<(), Stop> {
    founding(&port, opened).await
}

struct Runs {
    model: bool,
    crosspond: bool,
    secrets: bool,
    ownership: bool,
    team: bool,
    catalog: Option<BlobId>,
}

async fn entry(port: &impl Port, program: &str) -> Result<Option<Entry>, Refused> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = call::asked(port, PROGRAMS, asked).await?;
    Ok(entry)
}

async fn runs(port: &impl Port) -> Result<Runs, Refused> {
    let team = entry(port, HARNESS).await?.is_some();
    let catalog = match team {
        true => entry(port, EGRESS).await?.map(|entry| entry.code),
        false => None,
    };
    Ok(Runs {
        model: entry(port, MODEL).await?.is_some(),
        crosspond: entry(port, CROSSPOND).await?.is_some(),
        secrets: entry(port, SECRETS).await?.is_some(),
        ownership: entry(port, OWNERSHIP).await?.is_some(),
        team,
        catalog,
    })
}

pub(crate) async fn founding(port: &impl Port, opened: Opened) -> Result<(), Stop> {
    let Opened { named, created } = opened;
    let mut stages = Stages::new(port);
    let Created {
        key,
        genesis,
        action,
    } = match created {
        Some(created) => *created,
        None => {
            stages
                .run("Creating the network", setup::create(port, &named))
                .await?
        }
    };
    let number = stages
        .run("Finding your account", network::account(port, &key.founder))
        .await?;
    let voter = network::voter(port, &key.founder, number, &genesis.node);
    let voter = stages
        .run("Giving your account the validator vote", voter)
        .await?;
    let runs = stages
        .run("Checking what the network runs", runs(port))
        .await?;
    stages
        .run(
            "Starting what the network runs on",
            network::start(port, &genesis.halo, number, voter, &runs),
        )
        .await?;
    if !runs.team {
        stages.steps.truncate(1);
        stages.complete();
        return Ok(());
    }
    stages.complete();
    let selected = models::team_model(port, &genesis.halo, &action);
    let model = stages
        .run("Checking the team's model account", selected)
        .await
        .map_err(Stop::Recover)?;
    let Some(model) = model else {
        stages.teamless();
        stages.run(team::rooms(), team::open_rooms(port)).await?;
        stages.complete();
        return Ok(());
    };
    let folder = stages
        .run(
            "Asking about a folder for your agents",
            folder::wanted(port, &genesis.halo),
        )
        .await?;
    let nodes = [starting_team::Node {
        key: genesis.halo.clone(),
        reads: Some(genesis.read.clone()),
        workspace: folder,
    }];
    let model = starting_team::Model {
        provider: model.provider,
        id: model.id,
        thinking: None,
    };
    let setting = starting_team::Setting {
        network: &named.network,
        founder: number,
        key: &key.founder,
        model: &model,
        nodes: &nodes,
        introduction: pack::INTRODUCTION
            .map(|(network, origin)| starting_team::Introduced { network, origin }),
    };
    let caption = format!("Setting up {}", team::names().join(", "));
    let team = stages.run(caption, team::set_up(port, &setting)).await?;
    if folder {
        stages
            .run(
                "Making each agent a folder on this node",
                folder::give(port, &genesis.halo, &team),
            )
            .await
            .map_err(Stop::Recover)?;
    }
    let Some(chief) = team.members.first() else {
        return Err(Stop::Failed(
            "The pack's onboarding names no team.".to_owned(),
        ));
    };
    stages.complete();
    let welcome = team::greet(port, number, chief, &action);
    stages
        .run(
            format!("{} is writing in #{}", team::lead(), team::room()),
            welcome,
        )
        .await
        .map_err(Stop::Recover)?;
    stages.complete();
    Ok(())
}
