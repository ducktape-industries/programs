//! The pack declares the two stages it shows, each with the things it makes listed before any is made.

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
use std::ops::Range;

use abi::BlobId;
use abi::founding::{Created, Named, Opened, Part, Progress, Step};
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

const NETWORK: Range<usize> = 0..1;
const FOUNDER: Range<usize> = 1..2;
const MADE: Range<usize> = 2..2;

struct Doing {
    now: String,
    unmade: String,
}

fn doing(now: impl Into<String>, unmade: impl Into<String>) -> Doing {
    Doing {
        now: now.into(),
        unmade: unmade.into(),
    }
}

struct Stages<'a, P> {
    port: &'a P,
    steps: Vec<Step>,
    current: usize,
}

fn stage(title: &str, about: String, makes: Vec<String>) -> Step {
    let part = |title: String| Part {
        title,
        progress: Progress::Waiting,
    };
    Step {
        title: title.to_owned(),
        caption: String::new(),
        progress: Progress::Waiting,
        about,
        parts: makes.into_iter().map(part).collect(),
    }
}

impl<'a, P: Port> Stages<'a, P> {
    fn new(port: &'a P, named: &Named) -> Self {
        let lead = team::lead();
        let agents = team::names().into_iter().map(str::to_owned);
        let greeting = format!("{lead}'s first message");
        let steps = vec![
            stage(
                "Making your network",
                String::new(),
                vec![named.network.clone(), named.name.clone()],
            ),
            stage(
                "Making your team",
                format!("The network opens once {lead} writes the first message."),
                agents.chain(team::rooms()).chain([greeting]).collect(),
            ),
        ];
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
        for part in &mut step.parts {
            part.progress = Progress::Done;
        }
        self.current += 1;
        self.show();
    }

    fn teamless(&mut self) {
        self.steps.truncate(self.current);
        self.steps.push(stage(
            "Opening your network",
            models::WITHOUT.to_owned(),
            team::rooms(),
        ));
    }

    async fn run<T>(
        &mut self,
        makes: Range<usize>,
        doing: Doing,
        work: impl Future<Output = Result<T, Refused>>,
    ) -> Result<T, Refused> {
        let step = &mut self.steps[self.current];
        step.caption = doing.now;
        step.progress = Progress::Running;
        for (nth, shown) in step.parts.iter_mut().enumerate() {
            shown.progress = match nth {
                nth if nth < makes.start => Progress::Done,
                nth if nth < makes.end => Progress::Running,
                _ => Progress::Waiting,
            };
        }
        self.show();
        let result = work.await;
        if result.is_err() {
            let step = &mut self.steps[self.current];
            step.caption = doing.unmade;
            step.progress = Progress::Failed;
            for part in &mut step.parts[makes] {
                part.progress = Progress::Failed;
            }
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
    let mut stages = Stages::new(port, &named);
    let Created {
        key,
        genesis,
        action,
    } = match created {
        Some(created) => *created,
        None => {
            let creation = setup::create(port, &named);
            let making = doing("Creating the network", "The network isn't made yet");
            stages.run(NETWORK, making, creation).await?
        }
    };
    let account = network::account(port, &key.founder);
    let finding = doing("Finding your account", "Your account isn't there yet");
    let number = stages.run(FOUNDER, finding, account).await?;
    let voter = network::voter(port, &key.founder, number, &genesis.node);
    let giving = doing(
        "Giving your account the validator vote",
        "Your account can't vote yet",
    );
    let voter = stages.run(MADE, giving, voter).await?;
    let checking = doing(
        "Checking what the network runs",
        "What the network runs isn't known yet",
    );
    let runs = stages.run(MADE, checking, runs(port)).await?;
    let started = network::start(port, &genesis.halo, number, voter, &runs);
    let starting = doing(
        "Starting what the network runs on",
        "The network isn't running yet",
    );
    stages.run(MADE, starting, started).await?;
    if !runs.team {
        stages.steps.truncate(1);
        stages.complete();
        return Ok(());
    }
    let given = folder::given(port, &genesis.halo);
    let placing = doing(
        "Finding your agents a place to work",
        "Your agents have no place to work yet",
    );
    let folder = stages.run(MADE, placing, given).await?;
    let selected = models::team_model(port, &genesis.halo, folder, &action);
    let checking = doing(
        "Checking the team's model account",
        "Your team has no AI yet",
    );
    let model = stages
        .run(MADE, checking, selected)
        .await
        .map_err(Stop::Recover)?;
    stages.complete();
    let rooms = team::rooms();
    let Some(model) = model else {
        stages.teamless();
        let rooms = rooms.join(", ");
        let opening = doing(
            format!("Opening {rooms}"),
            format!("{rooms} aren't open yet"),
        );
        let opened = team::open_rooms(port);
        stages.run(0..team::rooms().len(), opening, opened).await?;
        stages.complete();
        return Ok(());
    };
    let greeting = team::names().len() + rooms.len();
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
    let names = team::names().join(", ");
    let setting_up = doing(
        format!("Setting up {names}"),
        format!("{names} aren't set up yet"),
    );
    let set_up = team::set_up(port, &setting);
    let team = stages.run(0..greeting, setting_up, set_up).await?;
    if folder {
        let made = folder::give(port, &genesis.halo, &team);
        let making = doing(
            "Making each agent a folder on this node",
            "Your agents have no folders on this node yet",
        );
        stages
            .run(greeting..greeting, making, made)
            .await
            .map_err(Stop::Recover)?;
    }
    let Some(chief) = team.members.first() else {
        return Err(Stop::Failed(
            "The pack's onboarding names no team.".to_owned(),
        ));
    };
    let lead = team::lead();
    let writing = doing(
        format!("{lead} is writing in #{}", team::room()),
        format!("{lead} hasn't greeted you yet"),
    );
    let welcome = team::greet(port, number, chief, &action);
    stages
        .run(greeting..greeting + 1, writing, welcome)
        .await
        .map_err(Stop::Recover)?;
    stages.complete();
    Ok(())
}
