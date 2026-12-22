//! The pack declares the three stages it shows: what each makes, and each operation it has started.

mod call;
mod catalog;
mod folder;
mod models;
mod network;
mod pack;
mod setup;
mod team;
#[cfg(test)]
mod tests;

use std::future::Future;

use abi::founding::{Created, LEVEL, Opened, Part, Progress, Step};
use model_contract::PROGRAM as MODEL;

use crate::drive::{Driven, Stop};
use crate::port::{Port, Refused};

const CROSSPOND: &str = crosspond_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const PROGRAMS: &str = "programs";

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

async fn runs(port: &impl Port, program: &str) -> Result<bool, Refused> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = call::asked(port, PROGRAMS, asked).await?;
    Ok(entry.is_some())
}

pub(crate) async fn founding(port: &impl Port, opened: Opened) -> Result<(), Stop> {
    let Opened { named, created } = opened;
    if named.level != LEVEL {
        return Err(Stop::Failed(
            "Update the app or node: the founding details do not match this pack.".into(),
        ));
    }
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
    let voted = network::vote(port, &key.founder, number, &genesis.node);
    stages
        .run("Giving your account the validator vote", voted)
        .await?;
    if stages
        .run("Checking model support", runs(port, MODEL))
        .await?
    {
        stages
            .run(
                "Starting the model pool",
                network::place(port, &genesis.halo, MODEL),
            )
            .await?;
    }
    let crosspond = stages
        .run("Checking network links", runs(port, CROSSPOND))
        .await?;
    if crosspond {
        stages
            .run(
                "Setting up outgoing network links",
                network::linked(port, &genesis.halo),
            )
            .await?;
    }
    if !stages
        .run("Checking team support", runs(port, HARNESS))
        .await?
    {
        stages.steps.truncate(1);
        stages.complete();
        return Ok(());
    }
    let catalog = stages
        .run(
            "Connecting the team's app catalog",
            catalog::connect(port, &genesis.halo),
        )
        .await?;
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
    let caption = format!("Creating {}", team::names().join(", "));
    let members = stages.run(caption, team::accounts(port, number)).await?;
    if folder {
        stages
            .run(
                "Making each agent a folder on this node",
                folder::give(port, &genesis.halo, &members),
            )
            .await
            .map_err(Stop::Recover)?;
    }
    let at = team::Where {
        network: &named.network,
        node: &genesis.halo,
        read: &genesis.read,
        folder,
    };
    let mut wanted = team::files(&members, &model, &at);
    wanted.extend(catalog);
    let configured = team::configure(port, number, &members, &wanted);
    stages
        .run("Setting up prompts and tools", configured)
        .await?;
    stages.run(team::rooms(), team::open_rooms(port)).await?;
    let Some(chief) = members.first() else {
        return Err(Stop::Failed(
            "The pack's onboarding names no team.".to_owned(),
        ));
    };
    if let Some(to) = pack::INTRODUCTION.filter(|_| crosspond) {
        let proposal = network::introduce(port, to, chief.account, number);
        stages
            .run(
                "Preparing the owner's optional network introduction",
                proposal,
            )
            .await?;
    }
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
