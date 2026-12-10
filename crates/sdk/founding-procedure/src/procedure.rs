//! The founding, top to bottom: the network named and founded, then each thing set up on it.

mod call;
mod models;
mod network;
mod pack;
mod setup;
mod team;
#[cfg(test)]
mod tests;

use std::future::Future;

use abi::founding::{Founded, Progress, Start, Step};

use crate::drive::Driven;
use crate::port::{Port, Refused};

const MODEL: &str = "model";
const CROSSPOND: &str = "crosspond";
const HARNESS: &str = "harness";
const PROGRAMS: &str = "programs";

/// The steps a person sees, in order, each with where it stands.
#[derive(Default)]
pub(crate) struct Steps {
    steps: Vec<Step>,
}

impl Steps {
    fn add(&mut self, title: &str, caption: impl Into<String>) -> usize {
        self.steps.push(Step {
            title: title.to_owned(),
            caption: caption.into(),
            progress: Progress::Waiting,
        });
        self.steps.len() - 1
    }

    fn mark(&mut self, port: &impl Port, nth: usize, progress: Progress) {
        if let Some(step) = self.steps.get_mut(nth) {
            step.progress = progress;
        }
        port.show(self.steps.clone());
    }

    async fn run<T>(
        &mut self,
        port: &impl Port,
        nth: usize,
        work: impl Future<Output = Result<T, Refused>>,
    ) -> Result<T, Refused> {
        self.mark(port, nth, Progress::Running);
        let done = work.await;
        let progress = match done {
            Ok(_) => Progress::Done,
            Err(_) => Progress::Failed,
        };
        self.mark(port, nth, progress);
        done
    }
}

pub async fn found(port: Driven, start: Start) -> Result<(), Refused> {
    founding(&port, start).await
}

async fn runs(port: &impl Port, program: &str) -> Result<bool, Refused> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = call::asked(port, PROGRAMS, asked).await?;
    Ok(entry.is_some())
}

pub(crate) async fn founding(port: &impl Port, start: Start) -> Result<(), Refused> {
    let Founded { found, genesis } = match start.founded {
        Some(founded) => founded,
        None => setup::found(port, &start).await?,
    };
    let model_runs = runs(port, MODEL).await?;
    let link_runs = runs(port, CROSSPOND).await?;
    let team_runs = runs(port, HARNESS).await?;
    let mut steps = Steps::default();
    let founded = steps.add("Network founded", format!("Reached at {}", found.halo));
    let account = steps.add("Your account", "Creating it for the key this device holds");
    let vote = steps.add(
        "Your validator vote",
        "Giving your account this node's vote",
    );
    let codes = steps.add(
        "Program code",
        "Holding the code of each program a node of this network can run",
    );
    let model = model_runs.then(|| {
        steps.add(
            "Models",
            "Placing them on this node, which holds the model accounts you add",
        )
    });
    let link = link_runs.then(|| {
        steps.add(
            "Links to other networks",
            "Placing them on this node, which carries the links you approve",
        )
    });
    steps.mark(port, founded, Progress::Done);
    let number = (steps.run(port, account, network::account(port, &found.founder))).await?;
    let voted = network::vote(port, &found.founder, number, &genesis.node);
    steps.run(port, vote, voted).await?;
    steps.run(port, codes, network::hold_codes(port)).await?;
    if let Some(model) = model {
        steps
            .run(port, model, network::place(port, &genesis.halo, MODEL))
            .await?;
    }
    if let Some(link) = link {
        steps
            .run(port, link, network::place(port, &genesis.halo, CROSSPOND))
            .await?;
    }
    if !team_runs {
        return Ok(());
    }
    let names = team::names();
    let picking = steps.add(
        "Your team's model",
        "The model your team's agents think with",
    );
    let accounts = steps.add(
        "Team accounts",
        format!("Creating {}, managed by your account", names.join(", ")),
    );
    let files = steps.add(
        "Prompts and tools",
        "Writing each member's prompt and where it listens to files",
    );
    let rooms = steps.add("Rooms", team::rooms());
    let hello = steps.add(&team::hello(), format!("In #{}", team::room()));
    let picked = models::team_model(port, &genesis.halo);
    let picked = steps.run(port, picking, picked).await?;
    let members = steps
        .run(port, accounts, team::accounts(port, number))
        .await?;
    let at = team::Where {
        network: &found.network,
        node: &genesis.halo,
        reached: &found.halo,
        read: &genesis.read,
    };
    let wanted = team::files(&members, &picked, &at);
    let configured = team::configure(port, number, &members, &wanted);
    steps.run(port, files, configured).await?;
    steps.run(port, rooms, team::open_rooms(port)).await?;
    let Some(chief) = members.first() else {
        return Err("The pack's onboarding names no team.".to_owned());
    };
    steps
        .run(port, hello, team::greet(port, number, chief))
        .await
}
