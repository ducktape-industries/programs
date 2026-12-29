//! The pack declares the two stages it shows, each with the things it makes listed before any is made.

mod allows;
mod call;
mod catalog;
mod folder;
mod found_by_link;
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
use allows::Answered;
use folder::{WORKSPACE, Works};
use pack::Recommended;

const CHAT: &str = chat_contract::PROGRAM;
const CROSSPOND: &str = crosspond_contract::PROGRAM;
const EGRESS: &str = egress_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const OWNERSHIP: &str = ownership_contract::PROGRAM;
const PROGRAMS: &str = "programs";
const RELEASE: &str = release_contract::PROGRAM;
const SUBSCRIPTIONS: &str = "ducktape-industries/subscriptions";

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

fn part(kind: &str, title: impl Into<String>) -> Part {
    Part {
        title: title.into(),
        progress: Progress::Waiting,
        kind: kind.to_owned(),
    }
}

fn rooms() -> impl Iterator<Item = Part> {
    team::rooms().into_iter().map(|room| part("room", room))
}

fn stage(title: impl Into<String>, about: impl Into<String>, parts: Vec<Part>) -> Step {
    Step {
        title: title.into(),
        caption: String::new(),
        progress: Progress::Waiting,
        about: about.into(),
        parts,
    }
}

impl<'a, P: Port> Stages<'a, P> {
    fn new(port: &'a P, named: &Named) -> Self {
        let lead = team::lead();
        let agents = team::names().into_iter().map(|name| part("agent", name));
        let greeting = part("message", say!(first_message_of, lead));
        let steps = vec![
            stage(
                say!(making_your_network),
                "",
                vec![part("network", &named.network), part("person", &named.name)],
            ),
            stage(
                say!(making_your_team),
                say!(opens_once_greeted, lead),
                agents.chain(rooms()).chain([greeting]).collect(),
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

    fn says_whose_updates_come(&mut self, recommended: Option<Recommended>, reaches_out: bool) {
        self.steps[0].about = updating(recommended, reaches_out);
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

    async fn open_rooms(&mut self, about: &str) -> Result<(), Refused> {
        let port = self.port;
        let named = team::rooms().join(", ");
        let opens: Vec<Part> = rooms().collect();
        let makes = 0..opens.len();
        self.steps.truncate(self.current);
        self.steps
            .push(stage(say!(opening_your_network), about, opens));
        let opening = doing(
            say!(opening_rooms, rooms = named),
            say!(rooms_not_open_yet, rooms = named),
        );
        let opened = team::open_rooms(port);
        self.run(makes, opening, opened).await?;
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

/// `reaches_out` is whether the founder let Egress use the internet, over which the two networks link.
fn updating(recommended: Option<Recommended>, reaches_out: bool) -> String {
    let Some(Recommended { name: from, .. }) = recommended else {
        return String::new();
    };
    match reaches_out {
        true => say!(updates_install_by_themselves, from),
        false => say!(updates_wait_for_egress, from),
    }
}

struct Runs {
    model: bool,
    crosspond: bool,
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

    /// The programs of the network that run code on the founder's computer for all of it.
    fn on_the_node(&self) -> Vec<&'static str> {
        let runs = [
            (self.model, MODEL),
            (self.egress.is_some(), EGRESS),
            (self.crosspond, CROSSPOND),
        ];
        let runs = runs.into_iter().filter(|(runs, _)| *runs);
        runs.map(|(_, program)| program).collect()
    }

    fn let_in(self, answered: &Answered) -> Self {
        let runs = |program: &str| !answered.keeps_off(program);
        Self {
            model: self.model && runs(MODEL),
            crosspond: self.crosspond && runs(CROSSPOND),
            egress: self.egress.filter(|_| runs(EGRESS)),
            ..self
        }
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
        ownership: entry(port, OWNERSHIP).await?.is_some(),
        rooms,
        team: entry(port, HARNESS).await?.is_some(),
        releases: entry(port, RELEASE).await?.is_some(),
        egress: entry(port, EGRESS).await?.map(|entry| entry.code),
    })
}

fn languages() -> Vec<String> {
    vec![design::sentence::spoken().language().to_owned()]
}

pub(crate) async fn founding(
    port: &impl Port,
    opened: Opened,
    recommended: Option<Recommended>,
) -> Result<(), Stop> {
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
            let making = doing(say!(creating_the_network), say!(network_not_made_yet));
            stages.run(NETWORK, making, creation).await?
        }
    };
    let account = network::account(port, &key.founder);
    let finding = doing(say!(finding_your_account), say!(account_not_there_yet));
    let number = stages.run(FOUNDER, finding, account).await?;
    let voter = network::voter(port, &key.founder, number, &genesis.node);
    let giving = doing(
        say!(giving_your_account_a_vote),
        say!(account_cannot_vote_yet),
    );
    let voter = stages.run(MADE, giving, voter).await?;
    let answered_before = voter.is_none();
    let checking = doing(
        say!(checking_what_the_network_runs),
        say!(what_the_network_runs_is_not_known),
    );
    let runs = stages.run(MADE, checking, runs(port)).await?;
    let claiming = network::claim(port, &genesis.halo);
    let taking = doing(
        say!(making_the_computer_yours),
        say!(computer_not_yours_yet),
    );
    stages.run(MADE, taking, claiming).await?;
    let works = match runs.team {
        true => {
            let works = folder::works(port, &genesis.halo);
            let placing = doing(say!(finding_agents_a_place), say!(agents_have_no_place_yet));
            stages.run(MADE, placing, works).await?
        }
        false => Works::Nowhere,
    };
    let mut asks = runs.on_the_node();
    if works == Works::Here {
        asks.insert(asks.len().min(1), WORKSPACE);
    }
    let recommended = recommended.filter(|_| runs.takes_updates());
    let updates_from = recommended.map(|recommended| recommended.name);
    let asked = allows::ask(port, &genesis.halo, &asks, answered_before, updates_from);
    let asking = doing(say!(asking_what_apps_may_do), say!(no_app_may_run_yet));
    let answered = stages.run(MADE, asking, asked).await?;
    let asked = found_by_link::ask(port, &named.network, answered_before);
    let asking = doing(
        say!(asking_about_the_short_link),
        say!(short_link_is_not_chosen_yet),
    );
    let through = stages.run(MADE, asking, asked).await?;
    let runs = runs.let_in(&answered);
    let works = match works {
        Works::Here if answered.keeps_off(WORKSPACE) => Works::Later,
        works => works,
    };
    stages.says_whose_updates_come(recommended, runs.egress.is_some());
    let let_in = (&runs, &answered, through);
    let started = network::start(port, &genesis.halo, number, voter, let_in, recommended);
    let starting = doing(
        say!(starting_what_the_network_runs_on),
        say!(network_not_running_yet),
    );
    stages.run(MADE, starting, started).await?;
    if !runs.team {
        stages.steps.truncate(1);
        stages.complete();
        if runs.rooms {
            stages.open_rooms("").await?;
        }
        return Ok(());
    }
    let works_here = works == Works::Here;
    let model = match runs.model {
        true => {
            let selected = models::team_model(port, &genesis.halo, number, works, &action);
            let checking = doing(say!(checking_the_model_account), say!(team_has_no_ai_yet));
            let selected = stages.run(MADE, checking, selected).await;
            selected.map_err(Stop::Recover)?
        }
        false => None,
    };
    if works_here {
        let letting_in = doing(
            say!(letting_agents_work_on_this_node),
            say!(agents_cannot_work_on_this_node_yet),
        );
        let opening = folder::open(port, &genesis.halo);
        stages
            .run(MADE, letting_in, opening)
            .await
            .map_err(Stop::Recover)?;
    }
    stages.complete();
    let Some(model) = model else {
        stages.open_rooms(models::without()).await?;
        return Ok(());
    };
    let greeting = team::names().len() + team::rooms().len();
    let model = starting_team::Model {
        provider: model.provider,
        id: model.id,
        thinking: None,
    };
    let names = team::names().join(", ");
    let setting_up = doing(
        say!(setting_up_agents, names),
        say!(agents_not_set_up_yet, names),
    );
    let set_up = team::set_up(port, number, &model);
    let team = stages.run(0..greeting, setting_up, set_up).await?;
    if works_here {
        let made = folder::give(port, &genesis.halo, &team);
        let making = doing(
            say!(making_each_agent_a_folder),
            say!(agents_have_no_folders_yet),
        );
        stages
            .run(greeting..greeting, making, made)
            .await
            .map_err(Stop::Recover)?;
    }
    let Some(chief) = team.members.first() else {
        return Err(Stop::Failed(say!(pack_names_no_team).to_owned()));
    };
    let (lead, room) = (team::lead(), team::room());
    let writing = doing(
        say!(lead_is_writing, lead, room),
        say!(lead_has_not_greeted_yet, lead),
    );
    let welcome = team::greet(port, number, chief, &action);
    stages
        .run(greeting..greeting + 1, writing, welcome)
        .await
        .map_err(Stop::Recover)?;
    stages.complete();
    Ok(())
}
