//! The pack declares the two stages it shows, each with the things it makes listed before any is made.

mod by_link;
mod call;
mod first_day;
mod folder;
mod models;
mod network;
mod older;
mod owners;
mod pack;
mod placing;
mod setup;
mod team;
#[cfg(test)]
mod tests;
mod updates;

use std::future::Future;
use std::ops::Range;

use abi::founding::{Created, Named, Opened, Part, Progress, Step};
use halo_contract::Coordinator;
use model_contract::PROGRAM as MODEL;
use programs_contract::Entry;

use crate::drive::{Driven, Stop};
use crate::port::{Port, Refused};
use first_day::Day;
use folder::{WORKSPACE, Works};
use pack::{PublicLinks, Recommended};
use placing::Placing;

const CHAT: &str = chat_contract::PROGRAM;
const CROSSPOND: &str = crosspond_contract::PROGRAM;
const EGRESS: &str = egress_contract::PROGRAM;
const HARNESS: &str = harness_contract::PROGRAM;
const METRICS: &str = metrics_contract::PROGRAM;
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
    /// Where the second stage lists what the first day leaves, between the rooms and the greeting.
    first_day: Range<usize>,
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
        let mut makes: Vec<Part> = agents.chain(rooms()).collect();
        let before = makes.len();
        makes.extend(first_day::parts(&named.network));
        let first_day = before..makes.len();
        makes.push(part("message", say!(first_message_of, lead)));
        let steps = vec![
            stage(
                say!(making_your_network),
                "",
                vec![part("network", &named.network), part("person", &named.name)],
            ),
            stage(
                say!(making_your_team),
                say!(opens_once_greeted, lead),
                makes,
            ),
        ];
        Self {
            port,
            steps,
            current: 0,
            first_day,
        }
    }

    fn show(&self) {
        self.port.show(self.steps.clone());
    }

    fn says_what_is_on(&mut self, updates_from: Option<&str>, found_through: &[Coordinator]) {
        let mut on = Vec::new();
        on.extend(updates_from.map(|from| say!(updates_install_by_themselves, from)));
        if !found_through.is_empty() {
            let servers: Vec<&str> = found_through.iter().map(|it| it.at.as_str()).collect();
            on.push(say!(opens_from_anywhere, servers = servers.join(", ")));
        }
        if on.is_empty() {
            return;
        }
        on.push(say!(turned_off_in_network_settings, count = on.len()));
        self.steps[0].about = on.join(" ");
    }

    /// Not so on a network an earlier pack founded, whose founding this one goes on with.
    fn leaves_nothing_to_begin_with(&mut self) {
        let listed = self.first_day.clone();
        self.first_day.end = listed.start;
        self.steps[1].parts.drain(listed);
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

    async fn open_rooms(&mut self, about: &str, day: Option<Day<'_>>) -> Result<(), Stop> {
        let port = self.port;
        let named = team::rooms().join(", ");
        let mut makes: Vec<Part> = rooms().collect();
        let opens = 0..makes.len();
        makes.extend(day.iter().flat_map(|day| first_day::parts(day.network)));
        let first_day = opens.end..makes.len();
        self.steps.truncate(self.current);
        self.steps
            .push(stage(say!(opening_your_network), about, makes));
        let opening = doing(
            say!(opening_rooms, rooms = named),
            say!(rooms_not_open_yet, rooms = named),
        );
        let opened = team::open_rooms(port);
        self.run(opens, opening, opened).await?;
        if let Some(day) = day {
            self.leave(first_day, day).await?;
        }
        self.complete();
        Ok(())
    }

    async fn leave(&mut self, makes: Range<usize>, day: Day<'_>) -> Result<String, Stop> {
        let writing = doing(
            say!(writing_your_first_pages),
            say!(first_pages_not_there_yet),
        );
        let left = first_day::leave(self.port, day);
        let left = self.run(makes, writing, left).await;
        left.map_err(Stop::Recover)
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
    let recommended = pack::RECOMMENDED.filter(|_| takes_updates);
    founding(&port, opened, recommended, pack::PUBLIC_LINKS).await
}

struct Runs {
    model: bool,
    crosspond: bool,
    metrics: bool,
    ownership: bool,
    rooms: bool,
    first_day: bool,
    accounts_in_agents: bool,
    push: bool,
    updates: bool,
    team: bool,
    releases: bool,
    egress: bool,
    found_through: Vec<Coordinator>,
}

impl Runs {
    /// Not so on a network an earlier pack founded, whose founding this one goes on with.
    fn takes_updates(&self) -> bool {
        self.crosspond & self.egress & self.releases
    }

    /// The programs of the network that run code on the founder's computer for all of it.
    fn on_the_node(&self) -> Vec<&'static str> {
        let runs = [
            (self.model, MODEL),
            (self.egress, EGRESS),
            (self.crosspond, CROSSPOND),
            (self.metrics, METRICS),
        ];
        let runs = runs.into_iter().filter(|(runs, _)| *runs);
        runs.map(|(_, program)| program).collect()
    }

    fn but_those_kept_off(self, placing: &Placing) -> Self {
        let runs = |program: &str| !placing.keeps_off(program);
        Self {
            model: self.model && runs(MODEL),
            crosspond: self.crosspond && runs(CROSSPOND),
            metrics: self.metrics && runs(METRICS),
            egress: self.egress && runs(EGRESS),
            ..self
        }
    }
}

async fn entry(port: &impl Port, program: &str) -> Result<Option<Entry>, Refused> {
    let asked = programs_contract::ask::Program(program.to_owned());
    let (_, entry) = call::asked(port, PROGRAMS, asked).await?;
    Ok(entry)
}

async fn runs(port: &impl Port, started_before: bool) -> Result<Runs, Refused> {
    let rooms = match entry(port, CHAT).await? {
        Some(_) => entry(port, SUBSCRIPTIONS).await?.is_some(),
        None => false,
    };
    let mut first_day = rooms;
    for program in first_day::TAKES {
        first_day &= entry(port, program).await?.is_some();
    }
    let accounts_in_agents = match first_day {
        true => first_day::accounts_in_agents(port).await?,
        false => false,
    };
    Ok(Runs {
        accounts_in_agents,
        model: entry(port, MODEL).await?.is_some(),
        crosspond: entry(port, CROSSPOND).await?.is_some(),
        metrics: entry(port, METRICS).await?.is_some(),
        ownership: entry(port, OWNERSHIP).await?.is_some(),
        rooms,
        first_day,
        push: entry(port, first_day::PUSH).await?.is_some(),
        updates: entry(port, first_day::UPDATES).await?.is_some(),
        team: entry(port, HARNESS).await?.is_some(),
        releases: entry(port, RELEASE).await?.is_some(),
        egress: entry(port, EGRESS).await?.is_some(),
        found_through: by_link::through(port, started_before).await?,
    })
}

fn languages() -> Vec<String> {
    vec![design::sentence::spoken().language().to_owned()]
}

pub(crate) async fn founding(
    port: &impl Port,
    opened: Opened,
    recommended: Option<Recommended>,
    public_links: Option<PublicLinks>,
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
    let started_before = voter.is_none();
    let checking = doing(
        say!(checking_what_the_network_runs),
        say!(what_the_network_runs_is_not_known),
    );
    let runs = stages
        .run(MADE, checking, runs(port, started_before))
        .await?;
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
    let mut work_there = runs.on_the_node();
    if works == Works::Here {
        work_there.push(WORKSPACE);
    }
    let placing = placing::placing(port, &genesis.halo, &work_there, started_before);
    let reading = doing(
        say!(checking_what_your_computer_can_do),
        say!(what_your_computer_can_do_is_not_known),
    );
    let placing = stages.run(MADE, reading, placing).await?;
    let recommended = recommended.filter(|_| runs.takes_updates());
    let day = runs.first_day.then_some(Day {
        network: &named.network,
        founder: number,
        name: &named.name,
        node: &genesis.halo,
        linked: recommended,
        runs_push: runs.push,
        runs_updates: runs.updates,
        accounts_in_agents: runs.accounts_in_agents,
    });
    if day.is_none() {
        stages.leaves_nothing_to_begin_with();
    }
    let runs = runs.but_those_kept_off(&placing);
    let works = match works {
        Works::Here if placing.keeps_off(WORKSPACE) => Works::Later,
        works => works,
    };
    let updates_from = recommended.filter(|_| runs.egress);
    let updates_from = updates_from.map(|linked| linked.name);
    stages.says_what_is_on(updates_from, &runs.found_through);
    let runs_there = (&runs, &placing);
    let started = network::start(
        port,
        &genesis.halo,
        number,
        voter,
        runs_there,
        recommended,
        public_links,
    );
    let starting = doing(
        say!(starting_what_the_network_runs_on),
        say!(network_not_running_yet),
    );
    stages.run(MADE, starting, started).await?;
    if !runs.team {
        stages.steps.truncate(1);
        stages.complete();
        if runs.rooms {
            stages.open_rooms("", day).await?;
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
    stages.complete();
    let Some(model) = model else {
        stages.open_rooms(models::without(), day).await?;
        return Ok(());
    };
    let first_day = stages.first_day.clone();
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
    let team = stages.run(0..first_day.start, setting_up, set_up).await?;
    if works_here {
        let made = folder::give(port, &genesis.halo, &team);
        let making = doing(
            say!(making_each_agent_a_folder),
            say!(agents_have_no_folders_yet),
        );
        stages
            .run(first_day.start..first_day.start, making, made)
            .await
            .map_err(Stop::Recover)?;
    }
    let list = match day {
        Some(day) => Some(stages.leave(first_day.clone(), day).await?),
        None => None,
    };
    let Some(chief) = team.members.first() else {
        return Err(Stop::Failed(say!(pack_names_no_team).to_owned()));
    };
    let (lead, room) = (team::lead(), team::room());
    let writing = doing(
        say!(lead_is_writing, lead, room),
        say!(lead_has_not_greeted_yet, lead),
    );
    let welcome = team::greet(port, number, chief, list, &action);
    stages
        .run(first_day.end..first_day.end + 1, writing, welcome)
        .await
        .map_err(Stop::Recover)?;
    stages.complete();
    Ok(())
}
