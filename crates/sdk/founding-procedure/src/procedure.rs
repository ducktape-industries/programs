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
mod updates;

use std::future::Future;
use std::ops::Range;

use abi::BlobId;
use abi::founding::{Created, Named, Opened, Part, Progress, Step};
use model_contract::PROGRAM as MODEL;
use programs_contract::Entry;

use crate::drive::{Driven, Stop};
use crate::port::{Port, Refused};
use crate::words::Tongue;
use pack::Recommended;

const CHAT: &str = chat_contract::PROGRAM;
const CROSSPOND: &str = crosspond_contract::PROGRAM;
const EGRESS: &str = egress_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const OWNERSHIP: &str = ownership_contract::PROGRAM;
const PROGRAMS: &str = "programs";
const RELEASE: &str = release_contract::PROGRAM;
const SECRETS: &str = "ducktape-industries/secrets";
const SUBSCRIPTIONS: &str = "ducktape-industries/subscriptions";

const NETWORK: Range<usize> = 0..1;
const FOUNDER: Range<usize> = 1..2;
const MADE: Range<usize> = 2..2;

struct Doing {
    now: String,
    unmade: String,
}

fn doing(now: String, unmade: String) -> Doing {
    Doing { now, unmade }
}

struct Stages<'a, P> {
    port: &'a P,
    steps: Vec<Step>,
    current: usize,
}

fn stage(title: String, about: String, makes: Vec<String>) -> Step {
    let part = |title: String| Part {
        title,
        progress: Progress::Waiting,
    };
    Step {
        title,
        caption: String::new(),
        progress: Progress::Waiting,
        about,
        parts: makes.into_iter().map(part).collect(),
    }
}

impl<'a, P: Port> Stages<'a, P> {
    fn new(port: &'a P, named: &Named, recommended: Option<Recommended>) -> Self {
        let tongue = port.tongue();
        let lead = team::lead(tongue);
        let agents = team::names().into_iter().map(str::to_owned);
        let greeting = tongue.say(format!("{lead}'s first message"), format!("{lead}의 인사"));
        let steps = vec![
            stage(
                tongue.say("Making your network", "네트워크를 만들고 있습니다"),
                updating(tongue, recommended),
                vec![named.network.clone(), named.name.clone()],
            ),
            stage(
                tongue.say("Making your team", "팀을 만들고 있습니다"),
                tongue.say(
                    format!("The network opens once {lead} writes the first message."),
                    format!("{lead}의 인사가 오면 들어갑니다."),
                ),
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

    fn says_whose_updates_come(&mut self, recommended: Option<Recommended>) {
        self.steps[0].about = updating(self.port.tongue(), recommended);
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

    async fn open_rooms(&mut self, about: String) -> Result<(), Refused> {
        let port = self.port;
        let tongue = port.tongue();
        let rooms = team::rooms();
        self.steps.truncate(self.current);
        self.steps.push(stage(
            tongue.say("Opening your network", "네트워크를 열고 있습니다"),
            about,
            rooms.clone(),
        ));
        let named = rooms.join(", ");
        let opening = doing(
            tongue.say(format!("Opening {named}"), format!("{named} 방을 여는 중")),
            tongue.say(
                format!("{named} aren't open yet"),
                format!("{named} 방이 아직 열리지 않았습니다"),
            ),
        );
        let opened = team::open_rooms(port);
        self.run(0..rooms.len(), opening, opened).await?;
        self.complete();
        Ok(())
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
    let founds = |program: &&str| pack::FOUNDED.contains(program);
    let takes_updates = [CROSSPOND, EGRESS, RELEASE].iter().all(founds);
    founding(&port, opened, pack::RECOMMENDED.filter(|_| takes_updates)).await
}

fn updating(tongue: Tongue, recommended: Option<Recommended>) -> String {
    let Some(Recommended { name: from, .. }) = recommended else {
        return String::new();
    };
    tongue.say(
        format!(
            "Updates come from {from} and install by themselves. You can turn that off in Network settings."
        ),
        format!(
            "업데이트는 {from}에서 저절로 받아 설치됩니다. 네트워크 설정에서 끌 수 있습니다."
        ),
    )
}

struct Runs {
    model: bool,
    crosspond: bool,
    secrets: bool,
    ownership: bool,
    rooms: bool,
    team: bool,
    releases: bool,
    egress: Option<BlobId>,
}

impl Runs {
    /// Not so on a network an earlier pack founded, whose founding this one goes on with.
    fn takes_updates(&self) -> bool {
        self.crosspond & self.egress.is_some() & self.releases
    }
}

async fn entry(port: &impl Port, program: &str) -> Result<Option<Entry>, Refused> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = call::asked(port, PROGRAMS, asked).await?;
    Ok(entry)
}

async fn runs(port: &impl Port) -> Result<Runs, Refused> {
    let rooms = match entry(port, CHAT).await? {
        Some(_) => entry(port, SUBSCRIPTIONS).await?.is_some(),
        None => false,
    };
    Ok(Runs {
        model: entry(port, MODEL).await?.is_some(),
        crosspond: entry(port, CROSSPOND).await?.is_some(),
        secrets: entry(port, SECRETS).await?.is_some(),
        ownership: entry(port, OWNERSHIP).await?.is_some(),
        rooms,
        team: entry(port, HARNESS).await?.is_some(),
        releases: entry(port, RELEASE).await?.is_some(),
        egress: entry(port, EGRESS).await?.map(|entry| entry.code),
    })
}

pub(crate) async fn founding(
    port: &impl Port,
    opened: Opened,
    recommended: Option<Recommended>,
) -> Result<(), Stop> {
    let Opened { named, created } = opened;
    let tongue = port.tongue();
    let mut stages = Stages::new(port, &named, recommended);
    let Created {
        key,
        genesis,
        action,
    } = match created {
        Some(created) => *created,
        None => {
            let creation = setup::create(port, &named);
            let making = doing(
                tongue.say("Creating the network", "네트워크를 만드는 중"),
                tongue.say(
                    "The network isn't made yet",
                    "네트워크가 아직 만들어지지 않았습니다",
                ),
            );
            stages.run(NETWORK, making, creation).await?
        }
    };
    let account = network::account(port, &key.founder);
    let finding = doing(
        tongue.say("Finding your account", "내 계정을 찾는 중"),
        tongue.say("Your account isn't there yet", "내 계정이 아직 없습니다"),
    );
    let number = stages.run(FOUNDER, finding, account).await?;
    let voter = network::voter(port, &key.founder, number, &genesis.node);
    let giving = doing(
        tongue.say(
            "Giving your account the validator vote",
            "내 계정에 투표권을 주는 중",
        ),
        tongue.say(
            "Your account can't vote yet",
            "내 계정에 아직 투표권이 없습니다",
        ),
    );
    let voter = stages.run(MADE, giving, voter).await?;
    let checking = doing(
        tongue.say(
            "Checking what the network runs",
            "네트워크에서 돌 프로그램을 확인하는 중",
        ),
        tongue.say(
            "What the network runs isn't known yet",
            "네트워크에서 무엇이 도는지 아직 모릅니다",
        ),
    );
    let runs = stages.run(MADE, checking, runs(port)).await?;
    let recommended = recommended.filter(|_| runs.takes_updates());
    stages.says_whose_updates_come(recommended);
    let started = network::start(port, &genesis.halo, number, voter, &runs, recommended);
    let starting = doing(
        tongue.say(
            "Starting what the network runs on",
            "네트워크가 쓸 프로그램을 켜는 중",
        ),
        tongue.say(
            "The network isn't running yet",
            "네트워크가 아직 돌고 있지 않습니다",
        ),
    );
    stages.run(MADE, starting, started).await?;
    if !runs.team {
        stages.steps.truncate(1);
        stages.complete();
        if runs.rooms {
            stages.open_rooms(String::new()).await?;
        }
        return Ok(());
    }
    let works = folder::works(port, &genesis.halo);
    let placing = doing(
        tongue.say(
            "Finding your agents a place to work",
            "에이전트가 일할 자리를 찾는 중",
        ),
        tongue.say(
            "Your agents have no place to work yet",
            "에이전트가 일할 자리가 아직 없습니다",
        ),
    );
    let works = stages.run(MADE, placing, works).await?;
    let holder = models::Holder {
        node: &genesis.halo,
        founder: number,
    };
    let selected = models::team_model(port, holder, works, &action);
    let works_here = works == folder::Works::Here;
    let checking = doing(
        tongue.say(
            "Checking the team's model account",
            "팀이 쓸 AI 계정을 확인하는 중",
        ),
        tongue.say("Your team has no AI yet", "팀이 쓸 AI가 아직 없습니다"),
    );
    let model = stages
        .run(MADE, checking, selected)
        .await
        .map_err(Stop::Recover)?;
    if works_here {
        let letting_in = doing(
            tongue.say(
                "Letting your agents work on this node",
                "에이전트가 이 노드에서 일하게 하는 중",
            ),
            tongue.say(
                "Your agents can't work on this node yet",
                "에이전트가 아직 이 노드에서 일할 수 없습니다",
            ),
        );
        let opening = folder::open(port, &genesis.halo);
        stages
            .run(MADE, letting_in, opening)
            .await
            .map_err(Stop::Recover)?;
    }
    stages.complete();
    let Some(model) = model else {
        stages.open_rooms(models::without(tongue)).await?;
        return Ok(());
    };
    let greeting = team::names().len() + team::rooms().len();
    let nodes = [starting_team::Node {
        key: genesis.halo.clone(),
        reads: Some(genesis.read.clone()),
        workspace: works_here,
    }];
    let model = starting_team::Model {
        provider: model.provider,
        id: model.id,
        thinking: None,
    };
    let setting = starting_team::Setting {
        network: &named.network,
        model: &model,
        nodes: &nodes,
    };
    let names = team::names().join(", ");
    let setting_up = doing(
        tongue.say(
            format!("Setting up {names}"),
            format!("{names} 에이전트를 만드는 중"),
        ),
        tongue.say(
            format!("{names} aren't set up yet"),
            format!("{names} 에이전트가 아직 만들어지지 않았습니다"),
        ),
    );
    let set_up = team::set_up(port, number, &setting);
    let team = stages.run(0..greeting, setting_up, set_up).await?;
    if works_here {
        let made = folder::give(port, &genesis.halo, &team);
        let making = doing(
            tongue.say(
                "Making each agent a folder on this node",
                "에이전트마다 이 노드에 폴더를 만드는 중",
            ),
            tongue.say(
                "Your agents have no folders on this node yet",
                "에이전트의 폴더가 아직 없습니다",
            ),
        );
        stages
            .run(greeting..greeting, making, made)
            .await
            .map_err(Stop::Recover)?;
    }
    let Some(chief) = team.members.first() else {
        return Err(Stop::Failed(tongue.say(
            "The pack's onboarding names no team.",
            "이 팩에는 만들 팀이 적혀 있지 않습니다.",
        )));
    };
    let (lead, room) = (team::lead(tongue), team::room());
    let writing = doing(
        tongue.say(
            format!("{lead} is writing in #{room}"),
            format!("#{room}에서 {lead}의 인사를 기다리는 중"),
        ),
        tongue.say(
            format!("{lead} hasn't greeted you yet"),
            format!("{lead}의 인사가 아직 오지 않았습니다"),
        ),
    );
    let welcome = team::greet(port, number, chief, &action);
    stages
        .run(greeting..greeting + 1, writing, welcome)
        .await
        .map_err(Stop::Recover)?;
    stages.complete();
    Ok(())
}
