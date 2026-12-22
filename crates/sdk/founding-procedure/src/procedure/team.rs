//! The team a new network starts with: its agents, each one's configuration and tools, the policy
//! its chief writes them under, the rooms it opens and the room the chief greets the founder in.

use std::collections::BTreeMap;

use abi::founding::{Action, Blob};
use conversations_contract::message::Status;
use conversations_contract::{Address, Notice, Resource};
use harness_contract::config::{Config, Pin};
use identity_contract::{self as identity, PageRequest};
use ownership_contract::{self as ownership, Policy, Writers};

use super::call;
use super::models::Selected;
use super::network::{self, IDENTITY};
use super::pack::{ONBOARDING, Seeded};
use crate::port::{Port, Refused};

const OWNERSHIP: &str = ownership::PROGRAM;
const FILES: &str = files_contract::PROGRAM;
const CHAT: &str = chat_contract::PROGRAM;
const ROOM: &str = "room";
const CONVERSATIONS: &str = "ducktape-industries/conversations";
const HARNESS: &str = harness_contract::PROGRAM;
const TEAM_POLICY: &str = "Team";
const WHERE: &str = "/shared/network/where.md";
const PAGE: u64 = 100;

/// One agent of the team: its name, its account and the account that manages it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    pub account: u64,
    pub manager: u64,
}

/// Where the network runs, as the team's where.md says it.
pub struct Where<'a> {
    pub network: &'a str,
    pub node: &'a [u8],
    pub read: &'a [String],
    pub folder: bool,
}

pub fn names() -> Vec<&'static str> {
    ONBOARDING
        .members
        .iter()
        .map(|member| member.name)
        .collect()
}

pub fn room() -> &'static str {
    ONBOARDING.room
}

fn first_rooms() -> impl Iterator<Item = &'static str> {
    std::iter::once(ONBOARDING.room).chain(ONBOARDING.rooms.iter().copied())
}

pub fn rooms() -> String {
    let rooms: Vec<String> = first_rooms().map(|room| format!("#{room}")).collect();
    rooms.join(", ")
}

pub fn lead() -> &'static str {
    names().first().copied().unwrap_or("Your team")
}

pub async fn accounts(port: &impl Port, founder: u64) -> Result<Vec<Member>, Refused> {
    let names = names();
    let Some((root, rest)) = names.split_first() else {
        return Ok(Vec::new());
    };
    let held = network::managed(port, founder).await?;
    let (root_account, root_manager) = match network::named(&held, root) {
        Some(account) => (account, founder),
        None => match self_rooted(port, founder, root).await? {
            Some(account) => (account, account),
            None => (network::created(port, root).await?, founder),
        },
    };
    let rooted = network::managed(port, root_account).await?;
    let mut team = vec![Member {
        name: (*root).to_owned(),
        account: root_account,
        manager: root_manager,
    }];
    for name in rest {
        let (account, manager) = match (network::named(&held, name), network::named(&rooted, name))
        {
            (Some(account), _) => (account, founder),
            (None, Some(account)) => (account, root_account),
            (None, None) => (network::created(port, name).await?, founder),
        };
        team.push(Member {
            name: (*name).to_owned(),
            account,
            manager,
        });
    }
    Ok(team)
}

async fn self_rooted(port: &impl Port, founder: u64, root: &str) -> Result<Option<u64>, Refused> {
    let policies = policies_of(port, founder).await?;
    for account in listed_roots(&policies) {
        let rooted = network::managed(port, account).await?;
        if network::named(&rooted, root) == Some(account) {
            return Ok(Some(account));
        }
    }
    Ok(None)
}

pub fn files(members: &[Member], model: &Selected, at: &Where<'_>) -> Vec<(String, Vec<u8>)> {
    let mut wanted = Vec::new();
    for Member { name, .. } in members {
        let seeded = (ONBOARDING.members.iter()).find(|seeded| seeded.name == name);
        let Some(seeded) = seeded else {
            continue;
        };
        let configuration = configuration(seeded, model);
        wanted.push((configuration_path(name), configuration.into_bytes()));
    }
    for (tool, text) in ONBOARDING.tools {
        wanted.push((template_path(tool), text.as_bytes().to_vec()));
    }
    if at.folder {
        wanted.extend(super::folder::tools(members));
    }
    wanted.push((WHERE.to_owned(), where_things_run(at).into_bytes()));
    wanted
}

fn where_things_run(at: &Where<'_>) -> String {
    let read = match at.read {
        [] => "none".to_owned(),
        read => read.join(", "),
    };
    let (runs, missing) = match at.folder {
        true => (
            "the founder halo, model and the agents' workspace, which takes the calls of the founding team alone",
            "compute",
        ),
        false => (
            "the founder halo and model",
            "compute or the agents' workspace",
        ),
    };
    format!(
        "# Where things run on {}\n\n- Node {}: {runs}. Folders it reads: {read}.\n\nNo node runs {missing} yet.\n",
        at.network,
        abi::hex(at.node),
    )
}

fn configuration(seeded: &Seeded, model: &Selected) -> String {
    let config = Config {
        model: model.id.to_owned(),
        max_tokens: ONBOARDING.max_tokens,
        wait: None,
        thinking: None,
        server_tools: Vec::new(),
        listen: seeded
            .listen
            .iter()
            .map(|room| (*room).to_owned())
            .collect(),
        compact_at: None,
        system: seeded.prompt.trim().to_owned(),
        single_conversation: seeded.single_conversation,
    };
    let pin = Pin {
        provider: Some(model.provider.to_owned()),
        ..Pin::default()
    };
    config.write(&pin)
}

fn configuration_path(name: &str) -> String {
    format!("/shared/agents/{name}/agent.md")
}

fn template_path(tool: &str) -> String {
    format!("/shared/agents/workspace-tools/{tool}.toml")
}

fn live(policies: &[Policy]) -> impl Iterator<Item = &Policy> + '_ {
    let live = |policy: &&Policy| !policy.retired & policy.switched_to.is_none();
    policies.iter().filter(live)
}

fn listing(policies: &[Policy], root: u64) -> Option<u64> {
    let write = Writers::Listed(vec![ownership::Party::Account(root)]);
    live(policies)
        .find(|policy| policy.write == write)
        .map(|policy| policy.id)
}

fn listed_roots(policies: &[Policy]) -> Vec<u64> {
    let alone = |policy: &Policy| match &policy.write {
        Writers::Listed(listed) => match listed.as_slice() {
            [ownership::Party::Account(account)] => Some(*account),
            _ => None,
        },
        _ => None,
    };
    (live(policies))
        .filter(|policy| policy.name == TEAM_POLICY)
        .filter_map(alone)
        .collect()
}

pub async fn configure(
    port: &impl Port,
    founder: u64,
    members: &[Member],
    wanted: &[(String, Vec<u8>)],
) -> Result<(), Refused> {
    let Some(root) = members.first().map(|member| member.account) else {
        return Ok(());
    };
    write_files(port, wanted).await?;
    let policy = team_policy(port, founder, root).await?;
    let mut guarded: Vec<String> = (members.iter())
        .map(|member| configuration_path(&member.name))
        .collect();
    for (path, _) in wanted {
        if !guarded.contains(path) {
            guarded.push(path.clone());
        }
    }
    for path in guarded {
        let asked = files_contract::ask::Guarded { path: path.clone() };
        if call::asked(port, FILES, asked).await?.as_deref() != Some(path.as_str()) {
            let guard = files_contract::Op::Guard { path: path.clone() };
            call::send(port, FILES, &guard).await?;
        }
        let relink = ownership::Op::Relink {
            program: FILES.to_owned(),
            key: files_contract::guard_key(&path),
            policy,
        };
        call::send(port, OWNERSHIP, &relink).await?;
    }
    for member in members.iter().filter(|member| member.manager == founder) {
        let script = identity::Op::SetScript {
            account: member.account,
            script: Some(identity::Script {
                calls: HARNESS.to_owned(),
                config: configuration_path(&member.name),
            }),
        };
        call::send(port, IDENTITY, &script).await?;
    }
    for handed in handed_over(members, founder) {
        call::send(port, IDENTITY, &handed).await?;
    }
    Ok(())
}

fn handed_over(members: &[Member], founder: u64) -> Vec<identity::Op> {
    let Some(root) = members.first() else {
        return Vec::new();
    };
    (members.iter().rev())
        .filter(|member| member.manager == founder)
        .map(|member| identity::Op::SetManager {
            account: member.account,
            manager: root.account,
        })
        .collect()
}

async fn write_files(port: &impl Port, wanted: &[(String, Vec<u8>)]) -> Result<(), Refused> {
    let (mut first, mut base, mut writes) = (None, None, Vec::new());
    for (path, bytes) in wanted {
        let stat = files_contract::ask::Stat {
            path: path.clone(),
            at: None,
        };
        let (snapshot, entry) = call::asked(port, FILES, stat).await?;
        first = first.or(snapshot);
        if entry.is_none() {
            writes.push((path, bytes));
            continue;
        }
        let read = files_contract::ask::Read {
            path: path.clone(),
            at: None,
            offset: 0,
            len: bytes.len() as u64 + 1,
        };
        if call::asked(port, FILES, read).await?.bytes != *bytes {
            base = first;
            writes.push((path, bytes));
        }
    }
    if writes.is_empty() {
        return Ok(());
    }
    let (mut blobs, mut spans) = (Vec::new(), Vec::new());
    for (_, bytes) in &writes {
        let start = blobs.len();
        let chunks = bytes.chunks(files_contract::CHUNK_SIZE as usize);
        blobs.extend(chunks.map(|chunk| Blob::Bytes(chunk.to_vec())));
        spans.push(start..blobs.len());
    }
    let ids = call::put(port, files_contract::CHUNK, blobs).await?;
    let mut changes = Vec::new();
    for ((path, bytes), span) in writes.iter().zip(spans) {
        let chunks = (ids.get(span)).ok_or("the node put fewer blobs than it was given")?;
        changes.push(files_contract::Change::Put {
            path: (*path).clone(),
            exec: false,
            meta: BTreeMap::new(),
            content: files_contract::Content::Chunks {
                size: bytes.len() as u64,
                chunks: chunks.to_vec(),
            },
        });
    }
    let commit = files_contract::Op::Commit {
        base,
        message: "Set up the team".to_owned(),
        changes,
    };
    call::send(port, FILES, &commit).await.map(drop)
}

async fn policies_of(port: &impl Port, owner: u64) -> Result<Vec<Policy>, Refused> {
    let mut policies = Vec::new();
    let mut after = None;
    loop {
        let page = PageRequest {
            after,
            limit: Some(PAGE),
        };
        let asked = ownership::ask::Policies {
            owner: ownership::Party::Account(owner),
            page,
        };
        let held = call::asked(port, OWNERSHIP, asked).await?;
        policies.extend(held.items);
        match held.next {
            Some(next) => after = Some(next),
            None => return Ok(policies),
        }
    }
}

async fn team_policy(port: &impl Port, founder: u64, root: u64) -> Result<u64, Refused> {
    if let Some(policy) = listing(&policies_of(port, founder).await?, root) {
        return Ok(policy);
    }
    let create = ownership::Op::Create {
        name: TEAM_POLICY.to_owned(),
        write: Writers::Listed(vec![ownership::Party::Account(root)]),
    };
    call::made(port, OWNERSHIP, &create).await
}

async fn open_room(port: &impl Port, room: &str) -> Result<(), Refused> {
    let open = chat_contract::Op::CreateChannel {
        channel_id: room.to_owned(),
        name: room.to_owned(),
        post_policy: chat_contract::PostPolicy::Open,
    };
    once(call::sent(port, CHAT, &open).await)
}

pub async fn open_rooms(port: &impl Port) -> Result<(), Refused> {
    for room in first_rooms() {
        open_room(port, room).await?;
    }
    Ok(())
}

fn once(sent: Result<Vec<u8>, abi::Refusal>) -> Result<(), Refused> {
    match sent {
        Err(refusal) if refusal.reason != abi::reason::ALREADY_EXISTS => Err(refusal.sentence),
        _ => Ok(()),
    }
}

pub async fn greet(
    port: &impl Port,
    founder: u64,
    chief: &Member,
    action: &Action,
) -> Result<(), Refused> {
    let agent = chief.account;
    let current = greeting(port, agent).await?;
    let previous = match (&current, action) {
        (Greeting::New { .. }, _) => {
            notify(port, agent, format!("founded-{founder}")).await?;
            None
        }
        (Greeting::Failed { thread, .. }, Action::Retry | Action::AddModel(_)) => {
            call::send(
                port,
                HARNESS,
                &harness_contract::Op::Retry { thread: *thread },
            )
            .await?;
            None
        }
        (Greeting::Silent { thread, turn, .. }, Action::Retry | Action::AddModel(_)) => {
            notify(port, agent, format!("founded-{founder}-{thread}-{turn}")).await?;
            Some((*thread, *turn))
        }
        _ => return finish(port, agent, current, None).await,
    };
    finish(port, agent, greeting(port, agent).await?, previous).await
}

async fn notify(port: &impl Port, agent: u64, message_id: String) -> Result<(), Refused> {
    let notify = conversations_contract::Op::Notify {
        at: Address {
            resource: Resource::new(CHAT, ROOM, ONBOARDING.room),
            anchor: Vec::new(),
        },
        message_id,
        notice: Notice {
            kind: "network".to_owned(),
            group: "founded".to_owned(),
            subject: "This network was just founded".to_owned(),
            link: None,
            status: Status::Note,
            detail: "Nobody has asked for anything yet.".to_owned(),
            concerns: vec![agent],
        },
        by: None,
        text: Some(format!("<@{agent}>")),
    };
    once(call::sent(port, CONVERSATIONS, &notify).await)
}

enum Greeting {
    New { after: u64 },
    Working { after: u64 },
    Posted,
    Failed { thread: u64, why: String },
    Silent { thread: u64, turn: u64, after: u64 },
}

async fn finish(
    port: &impl Port,
    agent: u64,
    mut status: Greeting,
    previous: Option<(u64, u64)>,
) -> Result<(), Refused> {
    loop {
        let after = match status {
            Greeting::New { after } | Greeting::Working { after } => after,
            Greeting::Posted => return Ok(()),
            Greeting::Failed { why, .. } => return Err(why),
            Greeting::Silent {
                thread,
                turn,
                after,
            } if previous == Some((thread, turn)) => after,
            Greeting::Silent { .. } => {
                return Err(format!("The team did not post a welcome in #{}.", room()));
            }
        };
        call::written(port, HARNESS, after).await?;
        status = greeting(port, agent).await?;
    }
}

async fn greeting(port: &impl Port, agent: u64) -> Result<Greeting, Refused> {
    let place = harness_contract::Place::Channel {
        channel: room().to_owned(),
    }
    .key();
    let page = PageRequest {
        after: None,
        limit: None,
    };
    let errors = call::asked(
        port,
        HARNESS,
        harness_contract::ask::FinalErrors { agent, page },
    )
    .await?;
    let after = errors.height;
    let reached = harness_contract::ask::ThreadAt { agent, place };
    let Some(row) = call::asked(port, HARNESS, reached).await? else {
        return Ok(Greeting::New { after });
    };
    let thread = row.id;
    let turn = call::asked(port, HARNESS, harness_contract::ask::LastTurn { thread }).await?;
    let wakes = call::asked(port, HARNESS, harness_contract::ask::Wakes { thread }).await?;
    if welcomed(port, agent).await? {
        return Ok(Greeting::Posted);
    }
    if row.closed {
        return Err(format!("The team's conversation in #{} closed.", room()));
    }
    if row.last_height > after {
        return Ok(Greeting::Working { after });
    }
    if turn.is_some_and(|height| height > after) {
        return Ok(Greeting::Working { after });
    }
    if !wakes.is_empty() {
        return Ok(Greeting::Working { after });
    }
    let failure = errors
        .items
        .into_iter()
        .find(|error| error.thread == thread);
    if let Some(error) = failure {
        return Ok(Greeting::Failed {
            thread,
            why: error.text,
        });
    }
    match turn {
        Some(turn) => Ok(Greeting::Silent {
            thread,
            turn,
            after,
        }),
        _ => Ok(Greeting::Working { after }),
    }
}

async fn welcomed(port: &impl Port, account: u64) -> Result<bool, Refused> {
    let resource = Resource::new(CHAT, ROOM, room());
    let asked = conversations_contract::ask::HasPosted { account, resource };
    call::asked(port, CONVERSATIONS, asked).await
}
