//! What the dashboard counts and draws: each release that went live, its #release post, the tokens
//! of the job that shipped it, and the days and figures made of them. Pure, so tests read it whole.
use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const DAY_MS: u64 = 86_400_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    #[default]
    Program,
    App,
    CommandLine,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Program, Kind::App, Kind::CommandLine];

    pub fn word(self) -> &'static str {
        match self {
            Kind::Program => "Program",
            Kind::App => "App",
            Kind::CommandLine => "Command line",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Kind::Program => "Programs",
            Kind::App => "App",
            Kind::CommandLine => "Command line",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Kind::Program => "program",
            Kind::App => "app",
            Kind::CommandLine => "cli",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub label: String,
    pub at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Post {
    pub seq: u64,
    pub message_id: String,
    pub time: u64,
    pub title: String,
    pub words: String,
    pub numbers: BTreeSet<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub key: String,
    pub kind: Kind,
    pub time: u64,
    pub name: String,
    pub live: String,
    pub rolled_back: bool,
    pub program: Option<String>,
    pub code: Option<String>,
    pub before: Option<String>,
    pub height: Option<u64>,
    pub numbers: BTreeSet<u64>,
    pub steps: Vec<Step>,
    pub facts: Vec<(String, String)>,
    pub post: Option<Post>,
    pub job: Option<String>,
}

impl Release {
    pub fn title(&self) -> &str {
        self.post.as_ref().map_or(&self.name, |post| &post.title)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Took {
    pub new: u64,
    pub cache: u64,
    pub conversations: u64,
    pub agents: Vec<(u64, u64)>,
}

impl Took {
    pub fn total(&self) -> u64 {
        self.new + self.cache
    }

    pub fn add(&mut self, agent: u64, usage: &harness::Usage) {
        let new = usage.input + usage.output + usage.cache_write;
        self.new += new;
        self.cache += usage.cache_read;
        self.conversations += 1;
        let spent = new + usage.cache_read;
        match self.agents.iter_mut().find(|(who, _)| *who == agent) {
            Some((_, tokens)) => *tokens += spent,
            None => self.agents.push((agent, spent)),
        }
        self.agents
            .sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    }
}

pub fn millis(time: u64) -> u64 {
    match time > 100_000_000_000 {
        true => time,
        false => time * 1000,
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn code_hex(code: &abi::BlobId) -> String {
    hex(code.digest())
}

fn short(full: &str) -> &str {
    full.get(..8).unwrap_or(full)
}

pub fn landed(landed: &programs::Landed) -> Release {
    let program = landed.program.clone();
    let code = landed.change.code().as_ref().map(code_hex);
    let before = landed.before.as_ref().map(code_hex);
    let height = view::design::grouped(landed.height);
    let name = match &landed.change {
        programs::Change::Set(_) | programs::Change::Publish { .. } => {
            format!("{program} updated")
        }
        programs::Change::SetView(_) => format!("The {program} view updated"),
        programs::Change::Remove(_) | programs::Change::RemoveView(_) => {
            format!("{program} removed")
        }
        programs::Change::Rename { from, to } => format!("{from} renamed to {to}"),
        programs::Change::SetHook(_) | programs::Change::RemoveHook(_) => {
            format!("{program}: {}", landed.change.verb())
        }
    };
    let mut steps = Vec::new();
    let source = match &landed.source {
        Some(programs::Provenance::Commit(source)) => {
            steps.push(Step {
                label: "Built".into(),
                at: format!("{} {}", source.repo, short(&source.commit)),
            });
            Some(format!("{} {}", source.repo, short(&source.commit)))
        }
        Some(programs::Provenance::Unstamped) => Some("unstamped".into()),
        Some(programs::Provenance::Unread(why)) => Some(format!("unread: {why}")),
        None => None,
    };
    if let Some(asked) = landed.asked {
        steps.push(Step {
            label: "Scheduled".into(),
            at: format!(
                "{} · block {}",
                view::design::clock(millis(asked.time)),
                view::design::grouped(asked.height)
            ),
        });
    }
    steps.push(Step {
        label: "Live".into(),
        at: format!(
            "{} · block {height}",
            view::design::clock(millis(landed.time))
        ),
    });
    let by = match landed.by {
        Some(account) => format!("account {account}"),
        None => "the validators' vote".into(),
    };
    let mut facts = vec![
        ("Program".to_owned(), program.clone()),
        ("Change".to_owned(), landed.change.verb().to_owned()),
        ("Scheduled by".to_owned(), by),
    ];
    facts.extend(source.map(|source| ("Built from".to_owned(), source)));
    facts.extend(
        code.as_ref()
            .map(|code| ("Code".to_owned(), short(code).to_owned())),
    );
    facts.extend(before.as_ref().map(|before| {
        (
            "Rollback".to_owned(),
            format!("{program} {}", short(before)),
        )
    }));
    Release {
        key: format!("program-{}-{program}", landed.height),
        kind: Kind::Program,
        time: millis(landed.time),
        name,
        live: format!("{program} · {height}"),
        rolled_back: false,
        program: Some(program),
        code,
        before,
        height: Some(landed.height),
        numbers: BTreeSet::from([landed.height]),
        steps,
        facts,
        post: None,
        job: None,
    }
}

pub fn tagged(name: &str, target: &str) -> Option<Release> {
    let rest = name.strip_prefix("refs/tags/release/")?;
    let (channel, sequence) = rest.split_once('/')?;
    let sequence: u64 = sequence.parse().ok()?;
    let time = millis(sequence);
    Some(Release {
        key: format!("app-{channel}-{sequence}"),
        kind: Kind::App,
        time,
        name: format!("App {channel} {sequence}"),
        live: format!("{channel} · {sequence}"),
        rolled_back: false,
        program: None,
        code: None,
        before: None,
        height: None,
        numbers: BTreeSet::from([sequence]),
        steps: vec![Step {
            label: "Tagged".into(),
            at: view::design::date(time),
        }],
        facts: vec![
            ("Channel".into(), channel.into()),
            ("Release".into(), format!("release/{channel}/{sequence}")),
            ("Tag".into(), short(target).into()),
        ],
        post: None,
        job: None,
    })
}

pub fn commandline(commit: &str, run: u64, mirrored: u64, time: u64) -> Release {
    let height = view::design::grouped(mirrored);
    Release {
        key: format!("cli-{commit}"),
        kind: Kind::CommandLine,
        time: millis(time),
        name: format!("ducktape command line from core {}", short(commit)),
        live: format!("core {} · {height}", short(commit)),
        rolled_back: false,
        program: None,
        code: None,
        before: None,
        height: Some(mirrored),
        numbers: BTreeSet::from([mirrored]),
        steps: vec![Step {
            label: "Mirrored".into(),
            at: format!("{} · block {height}", view::design::clock(millis(time))),
        }],
        facts: vec![
            ("Built from".into(), format!("core {}", short(commit))),
            ("Run".into(), run.to_string()),
        ],
        post: None,
        job: None,
    }
}

pub fn numbers_in(text: &str) -> BTreeSet<u64> {
    let mut found = BTreeSet::new();
    let mut digits = String::new();
    let mut chars = text.chars().peekable();
    while let Some(char) = chars.next() {
        if char.is_ascii_digit() {
            digits.push(char);
            continue;
        }
        let grouping = char == ',' && !digits.is_empty();
        let next_is_digit = chars.peek().is_some_and(char::is_ascii_digit);
        if grouping && next_is_digit {
            continue;
        }
        if let Ok(number) = digits.parse() {
            found.insert(number);
        }
        digits.clear();
    }
    if let Ok(number) = digits.parse() {
        found.insert(number);
    }
    found
}

pub fn post(seq: u64, message_id: &str, time: u64, text: &str) -> Post {
    let text = text.trim();
    let end = [". ", "! ", "? ", ".\n"]
        .iter()
        .filter_map(|stop| text.find(stop))
        .min();
    let (title, words) = match end {
        Some(end) => (&text[..end], text[end + 1..].trim()),
        None => (text.trim_end_matches('.'), ""),
    };
    Post {
        seq,
        message_id: message_id.into(),
        time: millis(time),
        title: title.trim().into(),
        words: words.into(),
        numbers: numbers_in(text),
    }
}

pub fn match_posts(releases: &mut [Release], posts: &[Post]) {
    for release in releases.iter_mut() {
        release.post = posts
            .iter()
            .filter(|post| post.time + DAY_MS >= release.time)
            .find(|post| !post.numbers.is_disjoint(&release.numbers))
            .cloned();
    }
}

pub fn mark_rollbacks(releases: &mut [Release]) {
    let mut order: Vec<usize> = (0..releases.len())
        .filter(|at| releases[*at].kind == Kind::Program)
        .collect();
    order.sort_by_key(|at| releases[*at].height);
    let mut last: BTreeMap<String, usize> = BTreeMap::new();
    for at in order {
        let Some(program) = releases[at].program.clone() else {
            continue;
        };
        if let Some(&before) = last.get(&program) {
            let restores =
                releases[before].before.is_some() && releases[before].before == releases[at].code;
            if restores {
                releases[before].rolled_back = true;
            }
        }
        last.insert(program, at);
    }
}

pub fn day_of(time: u64) -> u64 {
    view::design::local(time) / DAY_MS
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Day {
    pub day: u64,
    pub kinds: [u64; 3],
    pub rolled_back: u64,
    pub new: u64,
    pub cache: u64,
}

impl Day {
    pub fn count(&self) -> u64 {
        self.kinds.iter().sum()
    }

    pub fn tokens(&self) -> u64 {
        self.new + self.cache
    }
}

fn kind_at(kind: Kind) -> usize {
    Kind::ALL.iter().position(|it| *it == kind).unwrap_or(0)
}

pub fn days(
    releases: &[Release],
    took: &BTreeMap<String, Took>,
    first: u64,
    last: u64,
) -> Vec<Day> {
    let mut days: Vec<Day> = (first..=last)
        .map(|day| Day {
            day,
            ..Day::default()
        })
        .collect();
    let mut counted: BTreeSet<(u64, String)> = BTreeSet::new();
    for release in releases {
        let day = day_of(release.time);
        let Some(slot) = day
            .checked_sub(first)
            .and_then(|at| days.get_mut(at as usize))
        else {
            continue;
        };
        slot.kinds[kind_at(release.kind)] += 1;
        if release.rolled_back {
            slot.rolled_back += 1;
        }
        let Some(job) = &release.job else {
            continue;
        };
        if counted.insert((day, job.clone())) {
            let spent = took.get(job).cloned().unwrap_or_default();
            slot.new += spent.new;
            slot.cache += spent.cache;
        }
    }
    days
}

pub fn shared_with(releases: &[Release], release: &Release) -> u64 {
    let Some(job) = &release.job else {
        return 0;
    };
    releases
        .iter()
        .filter(|other| other.key != release.key && other.job.as_ref() == Some(job))
        .count() as u64
}

pub fn tokens(amount: u64) -> String {
    match amount {
        0..1_000 => amount.to_string(),
        1_000..1_000_000 => format!("{:.1}K", amount as f64 / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1}M", amount as f64 / 1e6),
        _ => format!("{:.1}B", amount as f64 / 1e9),
    }
}
